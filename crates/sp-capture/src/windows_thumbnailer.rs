//! Takes one picture of a window or screen with Windows Graphics Capture (CAP-1).
//!
//! No `unsafe` here: the capture library wraps the Windows calls. The picture is shrunk
//! on the capture thread, so only a small buffer crosses to the caller.

use std::ffi::c_void;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::Duration;

use sp_core::UserError;
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

use crate::source::SourceId;
use crate::thumbnail::{fit, make_thumbnail, no_picture, shrink_bgra, Thumbnail, Thumbnailer};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// How long to wait for the first picture. A window that is not drawing gives none.
const WAIT: Duration = Duration::from_millis(1500);

/// One small shrunk frame: width, height, BGRA bytes.
type Shot = (u32, u32, Vec<u8>);

/// Where a screen's Windows handle comes from. The app passes in the display crate's
/// lookup so this crate does not depend on it.
type ScreenHandle = Box<dyn Fn(&str) -> Option<isize> + Send + Sync>;

struct OneShot {
    tx: SyncSender<Shot>,
    max: (u32, u32),
}

impl GraphicsCaptureApiHandler for OneShot {
    type Flags = (SyncSender<Shot>, (u32, u32));
    type Error = BoxError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let (tx, max) = ctx.flags;
        Ok(Self { tx, max })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let buffer = frame.buffer()?;
        let (width, height) = (buffer.width(), buffer.height());
        let mut packed = Vec::new();
        let bytes = buffer.as_nopadding_buffer(&mut packed);
        let (tw, th) = fit(width, height, self.max.0, self.max.1);
        if let Some(small) = shrink_bgra(bytes, width, height, tw, th) {
            let _ = self.tx.try_send((tw, th, small));
        }
        control.stop();
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Takes real pictures of windows and screens.
pub struct WindowsThumbnailer {
    screen_handle: ScreenHandle,
}

impl WindowsThumbnailer {
    /// A thumbnailer that finds a screen's handle with `screen_handle(device_path)`.
    pub fn new(screen_handle: impl Fn(&str) -> Option<isize> + Send + Sync + 'static) -> Self {
        Self {
            screen_handle: Box::new(screen_handle),
        }
    }
}

fn first_frame(
    item: impl TryInto<windows_capture::settings::GraphicsCaptureItemType> + Send + 'static,
    max: (u32, u32),
) -> Result<Shot, UserError> {
    let (tx, rx) = sync_channel::<Shot>(1);
    let settings = Settings::new(
        item,
        CursorCaptureSettings::Default,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        (tx, max),
    );
    let control = OneShot::start_free_threaded(settings).map_err(|_| no_picture())?;
    let shot = rx.recv_timeout(WAIT);
    let _ = control.stop();
    shot.map_err(|_| no_picture())
}

impl Thumbnailer for WindowsThumbnailer {
    fn thumbnail(
        &self,
        id: &SourceId,
        max_width: u32,
        max_height: u32,
    ) -> Result<Thumbnail, UserError> {
        let max = (max_width, max_height);
        let (width, height, small) = match id {
            SourceId::Window(raw) => {
                let raw = isize::try_from(*raw).map_err(|_| no_picture())?;
                let window = Window::from_raw_hwnd(raw as *mut c_void);
                if !window.is_valid() {
                    return Err(no_picture());
                }
                first_frame(window, max)?
            }
            SourceId::Screen(path) => {
                let raw = (self.screen_handle)(path).ok_or_else(no_picture)?;
                first_frame(Monitor::from_raw_hmonitor(raw as *mut c_void), max)?
            }
        };
        // Already small, so this only encodes: the size fits inside the box as it is.
        make_thumbnail(&small, width, height, max_width, max_height)
    }
}

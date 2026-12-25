//! A continuous stream of pictures of one window or screen (PRD CAP-2).
//!
//! Frames come from Windows Graphics Capture. Each is copied to memory as tightly packed
//! BGRA and handed to the caller's function, which must keep only the newest and drop the
//! rest. Dropping the [`StreamHandle`] stops the capture.

use std::ffi::c_void;
use std::sync::Arc;

use sp_core::UserError;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    GraphicsCaptureItemType, MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

use crate::source::SourceId;
use crate::thumbnail::no_picture;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Receives each picture: width, height, BGRA bytes.
pub type OnFrame = Arc<dyn Fn(u32, u32, Vec<u8>) + Send + Sync>;

struct Grabber {
    on_frame: OnFrame,
}

impl GraphicsCaptureApiHandler for Grabber {
    type Flags = OnFrame;
    type Error = BoxError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            on_frame: ctx.flags,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let buffer = frame.buffer()?;
        let (width, height) = (buffer.width(), buffer.height());
        let mut packed = Vec::new();
        let bytes = buffer.as_nopadding_buffer(&mut packed).to_vec();
        (self.on_frame)(width, height, bytes);
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// A running capture. Dropping it stops the capture.
pub struct StreamHandle {
    control: Option<CaptureControl<Grabber, BoxError>>,
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        if let Some(control) = self.control.take() {
            let _ = control.stop();
        }
    }
}

fn begin(
    item: impl TryInto<GraphicsCaptureItemType> + Send + Clone + 'static,
    on_frame: &OnFrame,
) -> Result<CaptureControl<Grabber, BoxError>, UserError> {
    // No coloured border round the captured window when Windows allows it; the
    // presenter should see their own window as it is. Fall back if it is refused.
    for border in [
        DrawBorderSettings::WithoutBorder,
        DrawBorderSettings::Default,
    ] {
        let settings = Settings::new(
            item.clone(),
            CursorCaptureSettings::Default,
            border,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            on_frame.clone(),
        );
        if let Ok(control) = Grabber::start_free_threaded(settings) {
            return Ok(control);
        }
    }
    Err(no_picture())
}

/// Start streaming pictures of `id`. `screen_handle` finds a screen's Windows handle
/// from its device path.
///
/// # Errors
/// Returns a plain-language [`UserError`] if the window or screen cannot be captured.
pub fn start_stream(
    id: &SourceId,
    screen_handle: &dyn Fn(&str) -> Option<isize>,
    on_frame: OnFrame,
) -> Result<StreamHandle, UserError> {
    let control = match id {
        SourceId::Window(raw) => {
            let raw = isize::try_from(*raw).map_err(|_| no_picture())?;
            let window = Window::from_raw_hwnd(raw as *mut c_void);
            if !window.is_valid() {
                return Err(no_picture());
            }
            begin(window, &on_frame)?
        }
        SourceId::Screen(path) => {
            let raw = screen_handle(path).ok_or_else(no_picture)?;
            begin(Monitor::from_raw_hmonitor(raw as *mut c_void), &on_frame)?
        }
    };
    Ok(StreamHandle {
        control: Some(control),
    })
}

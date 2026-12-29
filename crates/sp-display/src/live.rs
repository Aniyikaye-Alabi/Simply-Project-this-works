//! Putting a live window or screen on the output (PRD CAP-2, ADR 0004).
//!
//! Pictures and the standby screen are drawn by the app's output window. A live window
//! is drawn by a second, native surface that sits on top of it. [`LiveOutputRenderer`]
//! joins the two behind [`OutputRenderer`], so [`crate::OutputSession`] does not know
//! the difference. Every rule here is tested with fakes; no window is needed.
//!
//! The order of operations is what keeps the audience from seeing a flash:
//! - going live: the surface stays hidden until the first picture of the window arrives,
//!   so the old content stays up until then;
//! - leaving live: the new content is put on the lower window first, then the surface is
//!   hidden, so there is never a gap.

use std::sync::Arc;

use sp_core::UserError;

use crate::display::Display;
use crate::session::{Frame, OutputRenderer};

/// One picture of a window or screen: tightly packed BGRA, 4 bytes a pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveFrame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub bgra: Vec<u8>,
}

/// Where a stream sends its pictures. Cheap to call from any thread; the surface keeps
/// only the newest picture and drops the rest (AGENTS.md section 9).
pub type FrameSink = Arc<dyn Fn(LiveFrame) + Send + Sync>;

/// A running stream of pictures. Dropping it stops the stream.
pub trait LiveStream: Send {}

/// Starts streams of pictures for a window or screen.
pub trait LiveSource {
    /// Start sending pictures of `source` (the app's opaque id) to `sink`.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the window or screen cannot be captured.
    fn start(&self, source: &str, sink: FrameSink) -> Result<Box<dyn LiveStream>, UserError>;
}

/// The native surface that shows live pictures on top of the output window.
pub trait LiveSurface {
    /// Create the surface on this display. It stays hidden.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the surface cannot be created.
    fn open(&mut self, display: &Display) -> Result<(), UserError>;

    /// Get ready for a new stream: hide whatever is showing, forget its last picture,
    /// and show the surface only when the first picture of the new stream arrives.
    /// Pictures from any earlier stream are ignored.
    fn begin(&mut self) -> FrameSink;

    /// Hide the surface. Hiding a hidden surface does nothing.
    fn hide(&mut self);

    /// Remove the surface. Closing a closed surface does nothing.
    fn close(&mut self);
}

/// An [`OutputRenderer`] that draws pictures and standby with `inner`, and live windows
/// with `surface`, fed by `source`.
pub struct LiveOutputRenderer<I, S, L> {
    inner: I,
    source: S,
    surface: L,
    /// The window or screen being streamed now, and its stream.
    current: Option<(String, Box<dyn LiveStream>)>,
    /// False if the surface could not be created: live frames then fall back to standby.
    surface_ready: bool,
    /// True from the moment a stream begins until the surface is hidden again.
    covering: bool,
}

impl<I: OutputRenderer, S: LiveSource, L: LiveSurface> LiveOutputRenderer<I, S, L> {
    /// Combine the pieces.
    pub fn new(inner: I, source: S, surface: L) -> Self {
        Self {
            inner,
            source,
            surface,
            current: None,
            surface_ready: false,
            covering: false,
        }
    }

    fn uncover(&mut self) {
        if self.covering {
            self.surface.hide();
            self.covering = false;
        }
    }

    fn stop_stream(&mut self) {
        // Dropping the stream stops it.
        self.current = None;
    }

    /// A live window that cannot be shown is never an error screen: the audience gets
    /// standby, and the row will be flagged by the list (PRD section 4).
    fn fall_back_to_standby(&mut self) -> Result<(), UserError> {
        self.stop_stream();
        self.inner.show(&Frame::Standby)?;
        self.uncover();
        Ok(())
    }
}

impl<I: OutputRenderer, S: LiveSource, L: LiveSurface> OutputRenderer
    for LiveOutputRenderer<I, S, L>
{
    fn open(&mut self, display: &Display) -> Result<(), UserError> {
        self.inner.open(display)?;
        // The surface is a bonus: if it fails, pictures and standby still work.
        let opened = self.surface.open(display);
        self.surface_ready = opened.is_ok();
        Ok(())
    }

    fn show(&mut self, frame: &Frame) -> Result<(), UserError> {
        let Frame::Live(source) = frame else {
            // Lower window first, then uncover it, so there is no gap.
            self.stop_stream();
            self.inner.show(frame)?;
            self.uncover();
            return Ok(());
        };
        if self.current.as_ref().is_some_and(|(id, _)| id == source) {
            return Ok(());
        }
        if !self.surface_ready {
            return self.fall_back_to_standby();
        }
        self.stop_stream();
        let sink = self.surface.begin();
        self.covering = true;
        match self.source.start(source, sink) {
            Ok(stream) => {
                self.current = Some((source.clone(), stream));
                Ok(())
            }
            Err(_) => self.fall_back_to_standby(),
        }
    }

    fn close(&mut self) {
        self.stop_stream();
        self.surface.close();
        self.inner.close();
    }
}

/// Fit a picture inside a box without stretching: the factors to scale a full-screen
/// quad by, as `(x, y)`, each between 0 and 1.
#[must_use]
pub fn letterbox(source: (u32, u32), target: (u32, u32)) -> (f32, f32) {
    let (sw, sh) = (source.0 as f32, source.1 as f32);
    let (tw, th) = (target.0 as f32, target.1 as f32);
    if sw <= 0.0 || sh <= 0.0 || tw <= 0.0 || th <= 0.0 {
        return (0.0, 0.0);
    }
    let (source_ratio, target_ratio) = (sw / sh, tw / th);
    if source_ratio > target_ratio {
        (1.0, target_ratio / source_ratio)
    } else {
        (source_ratio / target_ratio, 1.0)
    }
}

/// Fakes that record what happened, in order.
pub mod fake {
    use std::sync::{Arc, Mutex, PoisonError};

    use sp_core::UserError;

    use super::{FrameSink, LiveSource, LiveStream, LiveSurface};
    use crate::display::Display;

    /// A shared, ordered record of what the fakes were asked to do.
    #[derive(Debug, Clone, Default)]
    pub struct Log(Arc<Mutex<Vec<String>>>);

    impl Log {
        /// A new, empty log.
        #[must_use]
        pub fn new() -> Self {
            Self::default()
        }

        /// Add one entry.
        pub fn add(&self, entry: impl Into<String>) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(entry.into());
        }

        /// Everything so far, oldest first.
        #[must_use]
        pub fn entries(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    /// A [`LiveSurface`] that only writes to the log.
    #[derive(Debug)]
    pub struct FakeLiveSurface {
        log: Log,
        fail_open: bool,
    }

    impl FakeLiveSurface {
        /// A surface that logs to `log`.
        #[must_use]
        pub fn new(log: Log) -> Self {
            Self {
                log,
                fail_open: false,
            }
        }

        /// Make `open` fail, to test the fallback.
        #[must_use]
        pub fn failing(mut self) -> Self {
            self.fail_open = true;
            self
        }
    }

    impl LiveSurface for FakeLiveSurface {
        fn open(&mut self, _display: &Display) -> Result<(), UserError> {
            if self.fail_open {
                return Err(UserError::new("x", "x", "x"));
            }
            self.log.add("surface.open");
            Ok(())
        }

        fn begin(&mut self) -> FrameSink {
            self.log.add("surface.begin");
            Arc::new(|_| {})
        }

        fn hide(&mut self) {
            self.log.add("surface.hide");
        }

        fn close(&mut self) {
            self.log.add("surface.close");
        }
    }

    struct FakeStream {
        log: Log,
        source: String,
    }

    impl LiveStream for FakeStream {}

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.log.add(format!("stream.stop {}", self.source));
        }
    }

    /// A [`LiveSource`] that logs starts and stops, and can refuse chosen sources.
    #[derive(Debug)]
    pub struct FakeLiveSource {
        log: Log,
        refuse: Vec<String>,
    }

    impl FakeLiveSource {
        /// A source that logs to `log` and starts anything.
        #[must_use]
        pub fn new(log: Log) -> Self {
            Self {
                log,
                refuse: Vec::new(),
            }
        }

        /// Refuse to start this source.
        #[must_use]
        pub fn refusing(mut self, source: &str) -> Self {
            self.refuse.push(source.to_owned());
            self
        }
    }

    impl LiveSource for FakeLiveSource {
        fn start(&self, source: &str, _sink: FrameSink) -> Result<Box<dyn LiveStream>, UserError> {
            if self.refuse.iter().any(|s| s == source) {
                return Err(UserError::new("x", "x", "x"));
            }
            self.log.add(format!("stream.start {source}"));
            Ok(Box::new(FakeStream {
                log: self.log.clone(),
                source: source.to_owned(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::fake::{FakeLiveSource, FakeLiveSurface, Log};
    use super::*;
    use crate::display::test_support::display;
    use crate::fake::FakeOutputRenderer;

    type Renderer = LiveOutputRenderer<FakeOutputRenderer, FakeLiveSource, FakeLiveSurface>;

    fn renderer(log: &Log) -> Renderer {
        LiveOutputRenderer::new(
            FakeOutputRenderer::new(),
            FakeLiveSource::new(log.clone()),
            FakeLiveSurface::new(log.clone()),
        )
    }

    fn open(renderer: &mut Renderer) {
        assert!(renderer.open(&display("P", 0, false)).is_ok());
    }

    fn live(id: &str) -> Frame {
        Frame::Live(id.to_owned())
    }

    #[test]
    fn cap_2_going_live_starts_the_stream_and_leaves_the_old_picture_up() {
        let log = Log::new();
        let mut r = renderer(&log);
        open(&mut r);
        let picture = Frame::Image(PathBuf::from("a.png"));
        assert!(r.show(&picture).is_ok());
        assert!(r.show(&live("window:1")).is_ok());
        // The picture below is untouched until the surface shows its first frame.
        assert_eq!(r.inner.on_screen_now(), Some(&picture));
        assert_eq!(
            log.entries(),
            ["surface.open", "surface.begin", "stream.start window:1"]
        );
    }

    #[test]
    fn cap_2_leaving_live_puts_the_new_content_down_before_uncovering_it() {
        let log = Log::new();
        let mut r = renderer(&log);
        open(&mut r);
        assert!(r.show(&live("window:1")).is_ok());
        let picture = Frame::Image(PathBuf::from("b.png"));
        assert!(r.show(&picture).is_ok());
        assert_eq!(r.inner.on_screen_now(), Some(&picture));
        let entries = log.entries();
        let stop = entries.iter().position(|e| e == "stream.stop window:1");
        let hide = entries.iter().rposition(|e| e == "surface.hide");
        assert!(
            stop.is_some() && hide.is_some() && stop < hide,
            "{entries:?}"
        );
    }

    #[test]
    fn cap_2_the_same_window_twice_keeps_one_stream() {
        let log = Log::new();
        let mut r = renderer(&log);
        open(&mut r);
        assert!(r.show(&live("window:1")).is_ok());
        assert!(r.show(&live("window:1")).is_ok());
        let starts = log
            .entries()
            .iter()
            .filter(|e| e.starts_with("stream.start"))
            .count();
        assert_eq!(starts, 1);
    }

    #[test]
    fn cap_2_switching_windows_stops_the_old_stream_before_the_new_one_begins() {
        let log = Log::new();
        let mut r = renderer(&log);
        open(&mut r);
        assert!(r.show(&live("window:1")).is_ok());
        assert!(r.show(&live("window:2")).is_ok());
        let entries = log.entries();
        let stop = entries.iter().position(|e| e == "stream.stop window:1");
        let start = entries.iter().position(|e| e == "stream.start window:2");
        assert!(
            stop.is_some() && start.is_some() && stop < start,
            "{entries:?}"
        );
    }

    #[test]
    fn cap_2_a_window_that_cannot_be_captured_falls_back_to_standby_not_an_error() {
        let log = Log::new();
        let mut r = LiveOutputRenderer::new(
            FakeOutputRenderer::new(),
            FakeLiveSource::new(log.clone()).refusing("window:9"),
            FakeLiveSurface::new(log.clone()),
        );
        open(&mut r);
        assert!(r.show(&live("window:9")).is_ok());
        assert_eq!(r.inner.on_screen_now(), Some(&Frame::Standby));
    }

    #[test]
    fn cap_2_if_the_surface_cannot_open_live_windows_show_standby_and_pictures_still_work() {
        let log = Log::new();
        let mut r = LiveOutputRenderer::new(
            FakeOutputRenderer::new(),
            FakeLiveSource::new(log.clone()),
            FakeLiveSurface::new(log.clone()).failing(),
        );
        open(&mut r);
        assert!(r.show(&live("window:1")).is_ok());
        assert_eq!(r.inner.on_screen_now(), Some(&Frame::Standby));
        assert!(!log.entries().iter().any(|e| e.starts_with("stream.start")));
        let picture = Frame::Image(PathBuf::from("a.png"));
        assert!(r.show(&picture).is_ok());
        assert_eq!(r.inner.on_screen_now(), Some(&picture));
    }

    #[test]
    fn cap_2_closing_stops_the_stream_and_removes_both_windows() {
        let log = Log::new();
        let mut r = renderer(&log);
        open(&mut r);
        assert!(r.show(&live("window:1")).is_ok());
        r.close();
        assert_eq!(r.inner.open_on(), None);
        let entries = log.entries();
        assert!(entries.contains(&"stream.stop window:1".to_owned()));
        assert!(entries.contains(&"surface.close".to_owned()));
        r.close(); // closing twice is harmless
    }

    #[test]
    fn cap_2_a_picture_is_letterboxed_never_stretched() {
        assert_eq!(letterbox((1920, 1080), (1920, 1080)), (1.0, 1.0));
        // Wider source on a taller screen: full width, shorter height.
        let (x, y) = letterbox((1920, 1080), (1000, 1000));
        assert!((x - 1.0).abs() < 1e-6 && (y - 0.5625).abs() < 1e-4);
        // Taller source on a wider screen: full height, narrower width.
        let (x, y) = letterbox((1000, 1000), (1920, 1080));
        assert!((y - 1.0).abs() < 1e-6 && (x - 0.5625).abs() < 1e-4);
        assert_eq!(letterbox((0, 10), (10, 10)), (0.0, 0.0));
    }
}

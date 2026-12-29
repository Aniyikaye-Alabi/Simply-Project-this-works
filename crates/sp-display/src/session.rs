//! When the output window may be open, and what it shows (PRD OUT-4, OUT-5, OUT-6).
//!
//! [`OutputSession`] makes the decisions and an [`OutputRenderer`] carries them out,
//! so every rule is tested without a window or a second screen.

use std::path::PathBuf;

use sp_core::UserError;

use crate::display::{Display, DisplayId};
use crate::target::{check_live, LiveCheck, OutputTarget};

/// How a video plays while it is on screen (PRD SL-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoPlayback {
    /// Held on its current picture.
    pub paused: bool,
    /// Starts again from the beginning when it ends.
    pub looped: bool,
    /// Silent.
    pub muted: bool,
    /// Loudness, 0 to 100.
    pub volume: u8,
}

impl Default for VideoPlayback {
    fn default() -> Self {
        Self {
            paused: false,
            looped: false,
            muted: false,
            volume: 100,
        }
    }
}

/// What the audience should see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// The standby screen: no item is on (PRD section 4).
    Standby,
    /// A picture.
    Image(PathBuf),
    /// A video file, played by the output page, and how it should play (PRD SL-8).
    Video {
        /// The file.
        path: PathBuf,
        /// Paused, looping, muted and its volume.
        playback: VideoPlayback,
    },
    /// A live window or screen, by the app's opaque id (PRD CAP-2).
    Live(String),
}

/// The thing that draws the output. The app implements it with a window.
pub trait OutputRenderer {
    /// Open the output, fullscreen on this display, showing nothing but black.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the window cannot be opened.
    fn open(&mut self, display: &Display) -> Result<(), UserError>;

    /// Show a frame on the open output.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the frame cannot be delivered.
    fn show(&mut self, frame: &Frame) -> Result<(), UserError>;

    /// Close the output. Closing a closed output does nothing.
    fn close(&mut self);
}

/// Where things stand, for the status bar (CTL-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    /// The user has not started showing.
    Off,
    /// The output is on the chosen screen.
    Live,
    /// The user started showing, but it is not safe right now.
    Paused(LiveCheck),
}

/// The user's wish to show, and what is actually open.
#[derive(Debug, Default)]
pub struct OutputSession {
    target: OutputTarget,
    wanted: bool,
    /// The display the output is open on, as it was when opened.
    open_on: Option<Display>,
    blocked: Option<LiveCheck>,
}

impl OutputSession {
    /// Not showing anything.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Start showing on `id`.
    ///
    /// # Errors
    /// Refused if the screen is missing or is the control window's screen (OUT-6), or
    /// if the output cannot be opened. Nothing is left open after an error.
    pub fn start(
        &mut self,
        id: &DisplayId,
        control: Option<&DisplayId>,
        displays: &[Display],
        frame: &Frame,
        renderer: &mut impl OutputRenderer,
    ) -> Result<(), UserError> {
        if let Some(error) = check_live(Some(id), control, displays).to_user_error() {
            return Err(error);
        }
        self.target.choose(id, displays);
        self.wanted = true;
        let result = self.sync(control, displays, frame, renderer);
        if result.is_err() {
            self.stop(renderer);
        }
        result
    }

    /// Stop showing and close the output.
    pub fn stop(&mut self, renderer: &mut impl OutputRenderer) {
        self.wanted = false;
        self.blocked = None;
        self.open_on = None;
        renderer.close();
    }

    /// Bring the output in line with the current screens and frame. Call it after
    /// every change and on a timer: it pauses when the screen goes away and resumes
    /// on the same screen when it returns (OUT-5).
    ///
    /// # Errors
    /// Returns the renderer's error. The next call tries again.
    pub fn sync(
        &mut self,
        control: Option<&DisplayId>,
        displays: &[Display],
        frame: &Frame,
        renderer: &mut impl OutputRenderer,
    ) -> Result<(), UserError> {
        if !self.wanted {
            return Ok(());
        }
        self.target.update(displays);
        let check = check_live(self.target.chosen(), control, displays);
        let display = displays
            .iter()
            .find(|d| Some(&d.id) == self.target.chosen());
        let Some(display) = display.filter(|_| check.is_ready()) else {
            self.blocked = Some(check);
            self.open_on = None;
            renderer.close();
            return Ok(());
        };
        self.blocked = None;
        if self.open_on.as_ref() != Some(display) {
            renderer.close();
            self.open_on = None;
            renderer.open(display)?;
            self.open_on = Some(display.clone());
        }
        renderer.show(frame)
    }

    /// Off, live or paused.
    #[must_use]
    pub fn status(&self) -> SessionStatus {
        match (self.wanted, self.blocked) {
            (false, _) => SessionStatus::Off,
            (true, Some(reason)) => SessionStatus::Paused(reason),
            (true, None) => SessionStatus::Live,
        }
    }

    /// The screen chosen last.
    #[must_use]
    pub fn chosen(&self) -> Option<&DisplayId> {
        self.target.chosen()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::test_support::display;

    #[derive(Default)]
    struct FakeRenderer {
        open: Option<DisplayId>,
        shown: Vec<Frame>,
        opens: u32,
        failing: bool,
    }

    impl OutputRenderer for FakeRenderer {
        fn open(&mut self, display: &Display) -> Result<(), UserError> {
            if self.failing {
                return Err(UserError::new("x", "No window.", "Try again."));
            }
            self.opens += 1;
            self.open = Some(display.id.clone());
            Ok(())
        }
        fn show(&mut self, frame: &Frame) -> Result<(), UserError> {
            self.shown.push(frame.clone());
            Ok(())
        }
        fn close(&mut self) {
            self.open = None;
        }
    }

    fn id(path: &str) -> DisplayId {
        DisplayId(path.to_owned())
    }

    fn two() -> Vec<Display> {
        vec![display("LAPTOP", 0, true), display("PROJ", 1920, false)]
    }

    fn live() -> (OutputSession, FakeRenderer) {
        let (mut session, mut renderer) = (OutputSession::new(), FakeRenderer::default());
        let started = session.start(
            &id("PROJ"),
            Some(&id("LAPTOP")),
            &two(),
            &Frame::Standby,
            &mut renderer,
        );
        assert!(started.is_ok());
        (session, renderer)
    }

    #[test]
    fn out_4_start_opens_on_the_chosen_screen_and_shows_the_frame() {
        let (session, renderer) = live();
        assert_eq!(renderer.open, Some(id("PROJ")));
        assert_eq!(renderer.shown, vec![Frame::Standby]);
        assert_eq!(session.status(), SessionStatus::Live);
    }

    #[test]
    fn out_6_never_opens_on_the_control_screen() {
        let (mut session, mut renderer) = (OutputSession::new(), FakeRenderer::default());
        let result = session.start(
            &id("LAPTOP"),
            Some(&id("LAPTOP")),
            &two(),
            &Frame::Standby,
            &mut renderer,
        );
        assert_eq!(result.map_err(|e| e.code), Err("display_is_control_screen"));
        assert_eq!(renderer.opens, 0);
        assert_eq!(session.status(), SessionStatus::Off);
    }

    #[test]
    fn out_6_moving_the_control_window_onto_the_output_screen_pauses() {
        let (mut session, mut renderer) = live();
        let synced = session.sync(Some(&id("PROJ")), &two(), &Frame::Standby, &mut renderer);
        assert!(synced.is_ok());
        assert_eq!(renderer.open, None);
        assert_eq!(
            session.status(),
            SessionStatus::Paused(LiveCheck::SameAsControlWindow)
        );
    }

    #[test]
    fn out_5_unplug_closes_and_replug_resumes_the_same_screen() {
        let (mut session, mut renderer) = live();
        let one = vec![display("LAPTOP", 0, true)];
        let control = id("LAPTOP");
        let gone = session.sync(Some(&control), &one, &Frame::Standby, &mut renderer);
        assert!(gone.is_ok());
        assert_eq!(renderer.open, None);
        assert_eq!(
            session.status(),
            SessionStatus::Paused(LiveCheck::Disconnected)
        );
        let back = session.sync(Some(&control), &two(), &Frame::Standby, &mut renderer);
        assert!(back.is_ok());
        assert_eq!(renderer.open, Some(id("PROJ")));
        assert_eq!(session.status(), SessionStatus::Live);
    }

    #[test]
    fn out_4_does_not_reopen_when_nothing_changed() {
        let (mut session, mut renderer) = live();
        let picture = Frame::Image(PathBuf::from("a.png"));
        let synced = session.sync(Some(&id("LAPTOP")), &two(), &picture, &mut renderer);
        assert!(synced.is_ok());
        assert_eq!(renderer.opens, 1);
        assert_eq!(renderer.shown.last(), Some(&picture));
    }

    #[test]
    fn out_4_a_failed_open_leaves_the_session_off() {
        let (mut session, mut renderer) = (OutputSession::new(), FakeRenderer::default());
        renderer.failing = true;
        let result = session.start(&id("PROJ"), None, &two(), &Frame::Standby, &mut renderer);
        assert!(result.is_err());
        assert_eq!(session.status(), SessionStatus::Off);
    }

    #[test]
    fn out_4_stop_closes_and_stays_closed() {
        let (mut session, mut renderer) = live();
        session.stop(&mut renderer);
        let synced = session.sync(None, &two(), &Frame::Standby, &mut renderer);
        assert!(synced.is_ok());
        assert_eq!(renderer.open, None);
        assert_eq!(session.status(), SessionStatus::Off);
    }
}

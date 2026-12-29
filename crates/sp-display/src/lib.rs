//! Monitors, extend mode, hot-plug and the output window (PRD OUT-1 to OUT-6).
//!
//! OS access sits behind the [`DisplayProvider`] trait, with a fake for tests
//! ([`fake::FakeDisplayProvider`]). Everything else in this crate is pure logic that
//! works on plain [`Display`] values, so it is tested without hardware.
//!
//! Displays are identified by their device path, never by index (AGENTS.md section 10).

mod arrange;
mod convert;
mod display;
mod events;
pub mod fake;
pub mod live;
mod provider;
mod session;
mod target;
#[cfg(windows)]
mod wgpu_live;
#[cfg(windows)]
mod windows_provider;

pub use arrange::DisplayArranger;
pub use display::{identify_numbers, Display, DisplayId};
pub use events::{diff, DisplayEvent};
pub use live::{
    letterbox, FrameSink, LiveFrame, LiveOutputRenderer, LiveSource, LiveStream, LiveSurface,
};
pub use provider::DisplayProvider;
pub use session::{Frame, OutputRenderer, OutputSession, SessionStatus, VideoPlayback};
pub use target::{
    check_live, preselect, selected_screen, LiveCheck, OutputTarget, Preselection, TargetChange,
};
#[cfg(windows)]
pub use wgpu_live::WgpuSurface;
#[cfg(windows)]
pub use windows_provider::{
    hide_from_window_switcher, monitor_handle, protect_output_window, WindowsDisplayProvider,
};

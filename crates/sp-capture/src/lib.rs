//! Window and screen capture (PRD CAP-1 to CAP-7).
//!
//! The Windows Graphics Capture implementation sits behind the [`CaptureProvider`]
//! trait, with a fake for tests ([`fake::FakeCaptureProvider`]). The rules here are
//! pure: what the picker lists, what may never be picked, and how a source's status
//! changes its row.

mod convert;
pub mod fake;
mod provider;
mod source;
mod thumbnail;
#[cfg(windows)]
mod windows_provider;
#[cfg(windows)]
mod windows_stream;
#[cfg(windows)]
mod windows_thumbnailer;

pub use provider::CaptureProvider;
pub use source::{
    check_pickable, group, row_effect, Candidate, Excluded, PickerGroups, RowEffect, SourceId,
    SourceStatus,
};
pub use thumbnail::{no_picture, Thumbnail, Thumbnailer};
#[cfg(windows)]
pub use windows_provider::WindowsCaptureProvider;
#[cfg(windows)]
pub use windows_stream::{start_stream, OnFrame, StreamHandle};
#[cfg(windows)]
pub use windows_thumbnailer::WindowsThumbnailer;

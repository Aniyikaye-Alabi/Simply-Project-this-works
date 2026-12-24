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
#[cfg(windows)]
mod windows_provider;

pub use provider::CaptureProvider;
pub use source::{
    check_pickable, group, row_effect, Candidate, Excluded, PickerGroups, RowEffect, SourceId,
    SourceStatus,
};
#[cfg(windows)]
pub use windows_provider::WindowsCaptureProvider;

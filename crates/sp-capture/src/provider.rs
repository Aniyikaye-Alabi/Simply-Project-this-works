//! The seam between this crate's logic and the operating system.

use sp_core::UserError;

use crate::source::{Candidate, SourceId, SourceStatus};

/// Asks the operating system what can be captured. The Windows Graphics Capture
/// implementation comes later; tests use [`crate::fake::FakeCaptureProvider`].
pub trait CaptureProvider {
    /// Every screen and open window right now (CAP-1).
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the system cannot be asked.
    fn candidates(&self) -> Result<Vec<Candidate>, UserError>;

    /// How a source we are capturing looks right now (CAP-4).
    fn status(&self, id: &SourceId) -> SourceStatus;
}

//! A fake capture provider for tests: no windows, fully scriptable.

use std::collections::HashMap;

use sp_core::UserError;

use crate::provider::CaptureProvider;
use crate::source::{Candidate, SourceId, SourceStatus};

/// A [`CaptureProvider`] whose windows and screens the test controls.
#[derive(Debug, Clone, Default)]
pub struct FakeCaptureProvider {
    candidates: Vec<Candidate>,
    statuses: HashMap<SourceId, SourceStatus>,
    failing: bool,
}

impl FakeCaptureProvider {
    /// A provider with these screens and windows, all live.
    #[must_use]
    pub fn new(candidates: Vec<Candidate>) -> Self {
        Self {
            candidates,
            ..Self::default()
        }
    }

    /// Set what a source looks like (minimise, close, restore).
    pub fn set_status(&mut self, id: SourceId, status: SourceStatus) {
        self.statuses.insert(id, status);
    }

    /// Make `candidates()` fail, to test the error path.
    pub fn set_failing(&mut self, failing: bool) {
        self.failing = failing;
    }
}

impl CaptureProvider for FakeCaptureProvider {
    fn candidates(&self) -> Result<Vec<Candidate>, UserError> {
        if self.failing {
            return Err(UserError::new(
                "capture_unreadable",
                "SimplyProject could not list your windows.",
                "Try again in a moment.",
            ));
        }
        Ok(self.candidates.clone())
    }

    fn status(&self, id: &SourceId) -> SourceStatus {
        match self.statuses.get(id) {
            Some(status) => *status,
            // A source we know nothing about is gone, never assumed live.
            None if self.candidates.iter().any(|c| &c.id == id) => SourceStatus::Live,
            None => SourceStatus::Gone,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(handle: u64) -> Candidate {
        Candidate {
            id: SourceId::Window(handle),
            title: "Talk".to_owned(),
            app: None,
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn cap_4_status_follows_the_script_and_unknown_means_gone() {
        let mut fake = FakeCaptureProvider::new(vec![window(1)]);
        assert_eq!(fake.status(&SourceId::Window(1)), SourceStatus::Live);
        fake.set_status(SourceId::Window(1), SourceStatus::Minimised);
        assert_eq!(fake.status(&SourceId::Window(1)), SourceStatus::Minimised);
        assert_eq!(fake.status(&SourceId::Window(2)), SourceStatus::Gone);
    }

    #[test]
    fn cap_1_failure_is_a_plain_language_error() {
        let mut fake = FakeCaptureProvider::new(vec![]);
        fake.set_failing(true);
        let error = fake.candidates().map_err(|e| e.code);
        assert_eq!(error, Err("capture_unreadable"));
    }
}

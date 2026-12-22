//! Changing how Windows lays out the screens (PRD OUT-3).

use sp_core::UserError;

/// Asks the operating system to change the screen layout.
pub trait DisplayArranger {
    /// Switch to "Extend", so the projector becomes a screen of its own.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the system refuses.
    fn extend_screens(&self) -> Result<(), UserError>;

    /// Open the system's own display settings, the fallback when extending fails.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if they cannot be opened.
    fn open_display_settings(&self) -> Result<(), UserError>;
}

/// Turn the result code of the Windows call into our answer. 0 is success.
#[cfg(any(windows, test))]
pub(crate) fn extend_result(code: i32) -> Result<(), UserError> {
    if code == 0 {
        return Ok(());
    }
    Err(UserError::new(
        "extend_failed",
        "Windows could not extend your screens.",
        "Check the projector cable, or press Open Display settings and choose Extend.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_3_only_code_zero_counts_as_extended() {
        assert!(extend_result(0).is_ok());
        for code in [5, 31, 87, 1610, -1] {
            assert_eq!(
                extend_result(code).map_err(|e| e.code),
                Err("extend_failed")
            );
        }
    }
}

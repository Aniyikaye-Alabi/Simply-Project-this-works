//! Small pure rules for turning raw Windows facts into picker entries.
//!
//! Kept apart from the Windows calls so they are tested without any open windows.

/// What Windows says about one top-level window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WindowFacts {
    /// `IsWindowVisible`.
    pub visible: bool,
    /// Hidden on purpose by the shell, for example on another virtual desktop's shell
    /// surface or a suspended app (`DWMWA_CLOAKED`).
    pub cloaked: bool,
    /// Owned by another window, so it is a dialog or pop-up, not a main window.
    pub has_owner: bool,
    /// `WS_EX_TOOLWINDOW`: floating tool bars and similar.
    pub tool_window: bool,
    /// `WS_EX_APPWINDOW`: asks to be shown like a normal app window.
    pub app_window: bool,
}

/// True when a window belongs in the "Windows" group of the picker (CAP-1). This keeps
/// what a person would call "an open window" and drops helper surfaces.
#[must_use]
pub(crate) fn is_pickable_window(facts: &WindowFacts) -> bool {
    facts.visible && !facts.cloaked && !facts.has_owner && (!facts.tool_window || facts.app_window)
}

/// Pixel size from a rectangle's edges. A broken rectangle (right before left) gives 0.
#[must_use]
pub(crate) fn size_from_edges(low: i32, high: i32) -> u32 {
    u32::try_from(i64::from(high) - i64::from(low)).unwrap_or(0)
}

/// Turn a zero-terminated UTF-16 buffer from Windows into a String.
#[must_use]
pub(crate) fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(buffer.get(..end).unwrap_or(&[]))
}

/// A short program name for a window, from its executable path: `C:\Apps\Zoom.exe`
/// becomes `Zoom`. Returns `None` for an empty or odd path.
#[must_use]
pub(crate) fn app_name_from_path(path: &str) -> Option<String> {
    let file = path.rsplit(['\\', '/']).next()?.trim();
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file);
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal() -> WindowFacts {
        WindowFacts {
            visible: true,
            ..WindowFacts::default()
        }
    }

    #[test]
    fn cap_1_a_normal_visible_window_is_listed() {
        assert!(is_pickable_window(&normal()));
    }

    #[test]
    fn cap_1_hidden_cloaked_and_owned_windows_are_not_listed() {
        assert!(!is_pickable_window(&WindowFacts::default()));
        assert!(!is_pickable_window(&WindowFacts {
            cloaked: true,
            ..normal()
        }));
        assert!(!is_pickable_window(&WindowFacts {
            has_owner: true,
            ..normal()
        }));
    }

    #[test]
    fn cap_1_tool_windows_are_listed_only_if_they_ask_to_be_app_windows() {
        let tool = WindowFacts {
            tool_window: true,
            ..normal()
        };
        assert!(!is_pickable_window(&tool));
        assert!(is_pickable_window(&WindowFacts {
            app_window: true,
            ..tool
        }));
    }

    #[test]
    fn cap_1_app_name_comes_from_the_file_name() {
        assert_eq!(
            app_name_from_path(r"C:\Program Files\Zoom\bin\Zoom.exe").as_deref(),
            Some("Zoom")
        );
        assert_eq!(app_name_from_path("C:/x/notes").as_deref(), Some("notes"));
        assert_eq!(app_name_from_path(""), None);
        assert_eq!(app_name_from_path(r"C:\dir\"), None);
    }

    #[test]
    fn cap_1_sizes_and_text_from_windows_are_safe() {
        assert_eq!(size_from_edges(10, 110), 100);
        assert_eq!(size_from_edges(110, 10), 0);
        assert_eq!(from_wide(&[72, 105, 0, 99]), "Hi");
        assert_eq!(from_wide(&[]), "");
    }
}

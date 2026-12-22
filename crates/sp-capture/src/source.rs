//! What can be captured, and the rules about picking it (PRD CAP-1, CAP-3, CAP-4).

use sp_core::{ItemState, UserError};

/// Which screen or window. Screens use the display's device path (the same text as
/// `sp_display::DisplayId`), windows use their handle. Never an index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SourceId {
    /// A whole screen, by device path.
    Screen(String),
    /// One window, by its handle.
    Window(u64),
}

/// One thing in the "Add window or screen" picker (CAP-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// What it is.
    pub id: SourceId,
    /// Window title or screen name.
    pub title: String,
    /// The program a window belongs to, when known. Helps tell windows apart.
    pub app: Option<String>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// The picker's two groups, each in a stable order (CAP-1).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PickerGroups {
    /// Every screen, in the order given.
    pub screens: Vec<Candidate>,
    /// Open windows, by program then title.
    pub windows: Vec<Candidate>,
}

/// Split candidates into "Screens" and "Windows". Windows with no title or no size
/// cannot be told apart or captured, so they are left out.
#[must_use]
pub fn group(candidates: &[Candidate]) -> PickerGroups {
    let mut groups = PickerGroups::default();
    for candidate in candidates {
        match candidate.id {
            SourceId::Screen(_) => groups.screens.push(candidate.clone()),
            SourceId::Window(_) => {
                if !candidate.title.trim().is_empty() && candidate.width > 0 && candidate.height > 0
                {
                    groups.windows.push(candidate.clone());
                }
            }
        }
    }
    groups
        .windows
        .sort_by(|a, b| (&a.app, &a.title, &a.id).cmp(&(&b.app, &b.title, &b.id)));
    groups
}

/// Things that must never be captured: the screen the audience sees and this app's own
/// windows. Capturing them would show the output inside itself (CAP-3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Excluded {
    sources: Vec<SourceId>,
}

impl Excluded {
    /// Nothing excluded yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Exclude a screen or window.
    pub fn add(&mut self, id: SourceId) {
        if !self.sources.contains(&id) {
            self.sources.push(id);
        }
    }

    /// True if this must not be captured.
    #[must_use]
    pub fn contains(&self, id: &SourceId) -> bool {
        self.sources.contains(id)
    }
}

/// Decide whether the user may pick this one. An excluded source is refused with a
/// reason in plain words (CAP-3).
///
/// # Errors
/// Returns a [`UserError`] explaining why the pick is blocked.
pub fn check_pickable(id: &SourceId, excluded: &Excluded) -> Result<(), UserError> {
    if !excluded.contains(id) {
        return Ok(());
    }
    Err(match id {
        SourceId::Screen(_) => UserError::new(
            "capture_output_screen",
            "That screen is the one your audience sees. Showing it would repeat the picture inside itself.",
            "Pick a different screen or a window.",
        ),
        SourceId::Window(_) => UserError::new(
            "capture_own_window",
            "That is a SimplyProject window. Showing it would repeat the picture inside itself.",
            "Pick a different window.",
        ),
    })
}

/// What the system says about a captured source right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceStatus {
    /// Visible and sending pictures.
    Live,
    /// Minimised: the last picture is kept (CAP-4).
    Minimised,
    /// Closed, or the screen is gone.
    Gone,
}

/// How a captured source shows up on its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowEffect {
    /// Whether the resolver may show it.
    pub state: ItemState,
    /// The "Window is minimised" badge (CAP-4).
    pub minimised_badge: bool,
}

/// Map a source's status to the row. A closed source is `Unavailable` so the resolver
/// skips it and the next item takes over (A4). A minimised one stays `Ready` and holds
/// its last picture, with a badge (CAP-4).
#[must_use]
pub fn row_effect(status: SourceStatus) -> RowEffect {
    match status {
        SourceStatus::Live => RowEffect {
            state: ItemState::Ready,
            minimised_badge: false,
        },
        SourceStatus::Minimised => RowEffect {
            state: ItemState::Ready,
            minimised_badge: true,
        },
        SourceStatus::Gone => RowEffect {
            state: ItemState::Unavailable,
            minimised_badge: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(handle: u64, app: &str, title: &str) -> Candidate {
        Candidate {
            id: SourceId::Window(handle),
            title: title.to_owned(),
            app: Some(app.to_owned()),
            width: 800,
            height: 600,
        }
    }

    fn screen(path: &str) -> Candidate {
        Candidate {
            id: SourceId::Screen(path.to_owned()),
            title: path.to_owned(),
            app: None,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn cap_1_groups_screens_and_windows_in_a_stable_order() {
        let groups = group(&[
            window(3, "Zoom", "Meeting"),
            screen("A"),
            window(2, "PowerPoint", "Talk"),
            screen("B"),
            window(1, "PowerPoint", "Agenda"),
        ]);
        assert_eq!(groups.screens.len(), 2);
        let order: Vec<u64> = groups
            .windows
            .iter()
            .filter_map(|c| match c.id {
                SourceId::Window(h) => Some(h),
                SourceId::Screen(_) => None,
            })
            .collect();
        assert_eq!(order, vec![1, 2, 3]);
    }

    #[test]
    fn cap_1_untitled_or_zero_size_windows_are_left_out() {
        let mut empty = window(9, "Tool", "  ");
        let mut flat = window(8, "Tool", "Thin");
        flat.height = 0;
        empty.width = 100;
        assert!(group(&[empty, flat]).windows.is_empty());
    }

    #[test]
    fn cap_3_the_output_screen_and_our_own_windows_cannot_be_picked() {
        let mut excluded = Excluded::new();
        excluded.add(SourceId::Screen("PROJECTOR".to_owned()));
        excluded.add(SourceId::Window(7));
        excluded.add(SourceId::Window(7));
        let screen_error = check_pickable(&SourceId::Screen("PROJECTOR".to_owned()), &excluded);
        assert_eq!(
            screen_error.map_err(|e| e.code),
            Err("capture_output_screen")
        );
        let window_error = check_pickable(&SourceId::Window(7), &excluded);
        assert_eq!(window_error.map_err(|e| e.code), Err("capture_own_window"));
        assert!(check_pickable(&SourceId::Screen("LAPTOP".to_owned()), &excluded).is_ok());
        assert!(check_pickable(&SourceId::Window(8), &excluded).is_ok());
    }

    #[test]
    fn cap_4_a_closed_window_is_unavailable_so_the_resolver_skips_it() {
        let effect = row_effect(SourceStatus::Gone);
        assert_eq!(effect.state, ItemState::Unavailable);
        assert!(!effect.state.is_ready());
    }

    #[test]
    fn cap_4_a_minimised_window_stays_ready_with_a_badge() {
        let effect = row_effect(SourceStatus::Minimised);
        assert!(effect.state.is_ready() && effect.minimised_badge);
        assert!(!row_effect(SourceStatus::Live).minimised_badge);
    }
}

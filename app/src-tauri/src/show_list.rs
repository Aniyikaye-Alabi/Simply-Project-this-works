//! The show list the control window edits (PRD SL-1, SL-3 to SL-6).
//!
//! All decisions come from `sp-core`. This file only keeps the list, remembers each
//! file's path, checks files with `sp-media`, and shapes the result for the UI. It
//! has no Tauri types, so it is tested without a window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sp_core::{
    badges, resolve, Badge, Controls, CueStack, Item, ItemId, ItemState, Program, UserError,
};
use sp_media::validate_image;

/// Most items one show list holds. Keeps memory and the UI bounded.
pub const MAX_ITEMS: usize = 500;

/// Most files accepted in one add. Stops a huge drop from tying up the app.
pub const MAX_PATHS_PER_ADD: usize = 1000;

/// The list plus what the app needs to remember about each file.
#[derive(Debug, Default)]
pub struct ShowList {
    stack: CueStack,
    paths: HashMap<ItemId, PathBuf>,
    next_id: u64,
}

/// One row, as the UI sees it.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RowView {
    /// Stable id.
    pub id: u64,
    /// File name.
    pub name: String,
    /// The eye.
    pub visible: bool,
    /// `ready`, `loading`, `missing`, `unavailable` or `reconnecting`.
    pub state: &'static str,
    /// `none`, `onScreen`, `nextInLine` or `notAvailable`.
    pub badge: &'static str,
    /// Where the file is, so the control window can draw a thumbnail and the preview.
    /// For display only. It is never logged.
    pub path: String,
}

/// The whole list, as the UI sees it.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShowListView {
    /// Rows, highest priority first.
    pub rows: Vec<RowView>,
    /// Id of the row on screen now, if any. `None` means standby.
    pub on_screen: Option<u64>,
}

/// A plain-language error for the UI. Never contains a stack trace or a full path.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ErrorView {
    /// Stable code.
    pub code: &'static str,
    /// What happened.
    pub message: String,
    /// What to do next.
    pub suggested_fix: String,
}

impl From<UserError> for ErrorView {
    fn from(e: UserError) -> Self {
        Self {
            code: e.code,
            message: e.message,
            suggested_fix: e.suggested_fix,
        }
    }
}

/// What happened when files were added: the new list, plus a reason for each file
/// that was refused. Good files are still added when others are refused.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    /// The list after adding.
    pub view: ShowListView,
    /// One entry per refused file.
    pub errors: Vec<ErrorView>,
}

fn state_name(state: ItemState) -> &'static str {
    match state {
        ItemState::Ready => "ready",
        ItemState::Loading => "loading",
        ItemState::Missing => "missing",
        ItemState::Unavailable => "unavailable",
        ItemState::Reconnecting => "reconnecting",
    }
}

fn badge_name(badge: Badge) -> &'static str {
    match badge {
        Badge::None => "none",
        Badge::OnScreen => "onScreen",
        Badge::NextInLine => "nextInLine",
        Badge::NotAvailable => "notAvailable",
    }
}

fn unknown_item() -> UserError {
    UserError::new(
        "item_not_found",
        "That item is no longer in the list.",
        "Refresh the list and try again.",
    )
}

impl ShowList {
    /// Add picture files at the bottom of the list, with the eye off so nothing
    /// reaches the audience by accident (SL-1). Files that fail the checks are
    /// reported and skipped; the rest are still added.
    pub fn add_images(&mut self, paths: &[PathBuf]) -> AddResult {
        let mut errors: Vec<ErrorView> = Vec::new();
        if paths.len() > MAX_PATHS_PER_ADD {
            errors.push(
                UserError::new(
                    "too_many_files",
                    "That is too many files at once.",
                    "Add them in smaller batches.",
                )
                .into(),
            );
        }
        for path in paths.iter().take(MAX_PATHS_PER_ADD) {
            if self.stack.len() >= MAX_ITEMS {
                errors.push(
                    UserError::new(
                        "list_full",
                        "The show list is full.",
                        "Remove some items, then add the rest.",
                    )
                    .into(),
                );
                break;
            }
            match validate_image(path) {
                Ok(info) => {
                    let id = ItemId(self.next_id);
                    self.next_id = self.next_id.saturating_add(1);
                    self.stack.push(Item {
                        id,
                        name: info.name,
                        visible: false,
                        state: ItemState::Ready,
                    });
                    self.paths.insert(id, info.path);
                }
                Err(error) => errors.push(error.into()),
            }
        }
        AddResult {
            view: self.view(),
            errors,
        }
    }

    /// Turn an item's eye on or off (SL-5).
    ///
    /// # Errors
    /// The item is not in the list.
    pub fn set_visible(&mut self, id: u64, visible: bool) -> Result<(), UserError> {
        if self.stack.set_visible(ItemId(id), visible) {
            Ok(())
        } else {
            Err(unknown_item())
        }
    }

    /// Move a row to a new position. Called once, when a drag is dropped (SL-4).
    ///
    /// # Errors
    /// Either position is outside the list.
    pub fn move_item(&mut self, from: usize, to: usize) -> Result<(), UserError> {
        if self.stack.move_item(from, to) {
            Ok(())
        } else {
            Err(UserError::new(
                "position_out_of_range",
                "That spot isn't in the list any more.",
                "Refresh the list and try again.",
            ))
        }
    }

    /// Remove an item.
    ///
    /// # Errors
    /// The item is not in the list.
    pub fn remove(&mut self, id: u64) -> Result<(), UserError> {
        let id = ItemId(id);
        self.stack.remove(id).ok_or_else(unknown_item)?;
        self.paths.remove(&id);
        Ok(())
    }

    /// Re-check that each file is still there. A file that disappears becomes
    /// `Missing` and is skipped on screen; if it comes back it is `Ready` again
    /// (PRD section 9: "top item is on but its file is deleted").
    pub fn refresh_files(&mut self) {
        let checks: Vec<(ItemId, bool)> = self
            .paths
            .iter()
            .map(|(id, path)| (*id, Path::new(path).is_file()))
            .collect();
        for (id, present) in checks {
            let state = if present {
                ItemState::Ready
            } else {
                ItemState::Missing
            };
            self.stack.set_state(id, state);
        }
    }

    /// The list as the UI should draw it. Badges and the on-screen row come from
    /// `sp-core`, so the UI never re-implements the rules.
    #[must_use]
    pub fn view(&self) -> ShowListView {
        let rows = self
            .stack
            .items()
            .iter()
            .zip(badges(&self.stack))
            .map(|(item, badge)| RowView {
                id: item.id.0,
                name: item.name.clone(),
                visible: item.visible,
                state: state_name(item.state),
                badge: badge_name(badge),
                path: self
                    .paths
                    .get(&item.id)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            })
            .collect();
        let on_screen = match resolve::<()>(&self.stack, Controls::default(), None) {
            Program::Item(item) => Some(item.id.0),
            _ => None,
        };
        ShowListView { rows, on_screen }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    pub(crate) fn png(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, PNG).expect("write png");
        path
    }

    fn names(view: &ShowListView) -> Vec<&str> {
        view.rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn sl_1_added_images_start_with_the_eye_off_and_nothing_on_screen() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let result = list.add_images(&[png(dir.path(), "a.png"), png(dir.path(), "b.png")]);
        assert!(result.errors.is_empty());
        assert_eq!(names(&result.view), vec!["a.png", "b.png"]);
        assert!(result
            .view
            .rows
            .iter()
            .all(|r| !r.visible && r.badge == "none"));
        assert_eq!(result.view.on_screen, None);
    }

    #[test]
    fn sl_1_good_files_are_added_even_when_others_are_refused() {
        let dir = tempfile::tempdir().expect("dir");
        let bad = dir.path().join("notes.txt");
        fs::write(&bad, "hi").expect("write");
        let mut list = ShowList::default();
        let result = list.add_images(&[bad, png(dir.path(), "ok.png")]);
        assert_eq!(names(&result.view), vec!["ok.png"]);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(
            result.errors.first().map(|e| e.code),
            Some("image_unsupported")
        );
    }

    #[test]
    fn a2_eyes_on_two_and_three_shows_two_and_dragging_three_up_shows_three() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let view = list
            .add_images(&[
                png(dir.path(), "1.png"),
                png(dir.path(), "2.png"),
                png(dir.path(), "3.png"),
            ])
            .view;
        let ids: Vec<u64> = view.rows.iter().map(|r| r.id).collect();
        list.set_visible(ids[1], true).expect("eye 2");
        list.set_visible(ids[2], true).expect("eye 3");
        let view = list.view();
        assert_eq!(view.on_screen, Some(ids[1]));
        assert_eq!(view.rows[1].badge, "onScreen");
        assert_eq!(view.rows[2].badge, "nextInLine");

        list.move_item(2, 1).expect("drop 3 above 2");
        let view = list.view();
        assert_eq!(view.on_screen, Some(ids[2]));
        assert_eq!(names(&view), vec!["1.png", "3.png", "2.png"]);
    }

    #[test]
    fn a3_all_eyes_off_is_standby() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_images(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.set_visible(id, true).expect("on");
        assert_eq!(list.view().on_screen, Some(id));
        list.set_visible(id, false).expect("off");
        assert_eq!(list.view().on_screen, None);
    }

    #[test]
    fn sl_6_deleted_file_is_flagged_skipped_and_recovers_when_it_returns() {
        let dir = tempfile::tempdir().expect("dir");
        let top = png(dir.path(), "top.png");
        let mut list = ShowList::default();
        let view = list
            .add_images(&[top.clone(), png(dir.path(), "next.png")])
            .view;
        let (top_id, next_id) = (view.rows[0].id, view.rows[1].id);
        list.set_visible(top_id, true).expect("on");
        list.set_visible(next_id, true).expect("on");
        assert_eq!(list.view().on_screen, Some(top_id));

        fs::remove_file(&top).expect("delete");
        list.refresh_files();
        let view = list.view();
        assert_eq!(view.on_screen, Some(next_id));
        assert_eq!(view.rows[0].state, "missing");
        assert_eq!(view.rows[0].badge, "notAvailable");

        fs::write(&top, PNG).expect("restore");
        list.refresh_files();
        assert_eq!(list.view().on_screen, Some(top_id));
    }

    #[test]
    fn sl_4_remove_drops_the_row() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_images(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.remove(id).expect("remove");
        assert!(list.view().rows.is_empty());
    }

    #[test]
    fn sl_4_unknown_ids_and_positions_are_plain_errors_not_panics() {
        let mut list = ShowList::default();
        assert_eq!(
            list.set_visible(99, true).expect_err("unknown").code,
            "item_not_found"
        );
        assert_eq!(list.remove(99).expect_err("unknown").code, "item_not_found");
        assert_eq!(
            list.move_item(0, 1).expect_err("range").code,
            "position_out_of_range"
        );
    }

    #[test]
    fn sl_1_ids_are_never_reused_after_a_remove() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let first = list.add_images(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.remove(first).expect("remove");
        let second = list.add_images(&[png(dir.path(), "b.png")]).view.rows[0].id;
        assert_ne!(first, second);
    }

    #[test]
    fn sl_1_the_list_is_capped() {
        let dir = tempfile::tempdir().expect("dir");
        let file = png(dir.path(), "a.png");
        let mut list = ShowList::default();
        let many = vec![file; MAX_ITEMS + 3];
        let result = list.add_images(&many);
        assert_eq!(result.view.rows.len(), MAX_ITEMS);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors.first().map(|e| e.code), Some("list_full"));
    }

    #[test]
    fn ipc_view_serialises_with_camel_case_keys() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_images(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.set_visible(id, true).expect("on");
        let json = serde_json::to_string(&list.view()).expect("json");
        assert!(json.contains("\"onScreen\":"), "{json}");
        assert!(json.contains("\"badge\":\"onScreen\""), "{json}");
    }
}

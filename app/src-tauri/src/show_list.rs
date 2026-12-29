//! The show list the control window edits (PRD SL-1, SL-3 to SL-6).
//!
//! All decisions come from `sp-core`. This file only keeps the list, remembers each
//! file's path, checks files with `sp-media`, and shapes the result for the UI. It
//! has no Tauri types, so it is tested without a window.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sp_capture::{row_effect, CaptureProvider, SourceId};
use sp_core::{
    badges, resolve, Badge, Controls, CueStack, Item, ItemId, ItemState, Program, UserError,
};
use sp_display::VideoPlayback;
use sp_media::{validate_image, validate_video, VIDEO_EXTENSIONS};

/// Most items one show list holds. Keeps memory and the UI bounded.
pub const MAX_ITEMS: usize = 500;

/// Most files accepted in one add. Stops a huge drop from tying up the app.
pub const MAX_PATHS_PER_ADD: usize = 1000;

/// The list plus what the app needs to remember about each file.
#[derive(Debug, Default)]
pub struct ShowList {
    stack: CueStack,
    paths: HashMap<ItemId, PathBuf>,
    /// Items that are a window or screen, by what they capture (CAP-1).
    captures: HashMap<ItemId, SourceId>,
    /// Items that are videos, and how each one plays (SL-8).
    playback: HashMap<ItemId, VideoPlayback>,
    /// Captured windows that are minimised right now (CAP-4).
    minimised: HashSet<ItemId>,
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
    /// `image`, `video` or `capture`.
    pub kind: &'static str,
    /// For a capture: the opaque screen or window id the picker uses. Empty for pictures.
    pub source: String,
    /// A captured window that is minimised: it keeps its last picture (CAP-4).
    pub minimised: bool,
    /// For a video: how it plays. `None` for everything else.
    pub playback: Option<PlaybackView>,
}

/// How a video plays, as the UI and the output page see it (SL-8).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackView {
    /// Held on its current picture.
    pub paused: bool,
    /// Starts again when it ends.
    pub looped: bool,
    /// Silent.
    pub muted: bool,
    /// Loudness, 0 to 100.
    pub volume: u8,
}

impl From<VideoPlayback> for PlaybackView {
    fn from(p: VideoPlayback) -> Self {
        Self {
            paused: p.paused,
            looped: p.looped,
            muted: p.muted,
            volume: p.volume,
        }
    }
}

impl From<PlaybackView> for VideoPlayback {
    fn from(p: PlaybackView) -> Self {
        Self {
            paused: p.paused,
            looped: p.looped,
            muted: p.muted,
            volume: p.volume,
        }
    }
}

/// What to change about how a video plays. Anything left out stays as it is.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackPatch {
    /// Pause or play.
    pub paused: Option<bool>,
    /// Loop or not.
    pub looped: Option<bool>,
    /// Mute or not.
    pub muted: Option<bool>,
    /// New loudness; anything above 100 counts as 100.
    pub volume: Option<u8>,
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

/// True when the file name ends in a video extension (SL-2).
fn is_video_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn unknown_item() -> UserError {
    UserError::new(
        "item_not_found",
        "That item is no longer in the list.",
        "Refresh the list and try again.",
    )
}

impl ShowList {
    /// Add picture and video files at the bottom of the list, with the eye off so nothing
    /// reaches the audience by accident (SL-1). Files that fail the checks are
    /// reported and skipped; the rest are still added.
    pub fn add_files(&mut self, paths: &[PathBuf]) -> AddResult {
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
            let checked = if is_video_file(path) {
                validate_video(path).map(|info| (info.name, info.path, true))
            } else {
                validate_image(path).map(|info| (info.name, info.path, false))
            };
            match checked {
                Ok((name, resolved, video)) => {
                    let id = ItemId(self.next_id);
                    self.next_id = self.next_id.saturating_add(1);
                    self.stack.push(Item {
                        id,
                        name,
                        visible: false,
                        state: ItemState::Ready,
                    });
                    self.paths.insert(id, resolved);
                    if video {
                        self.playback.insert(id, VideoPlayback::default());
                    }
                }
                Err(error) => errors.push(error.into()),
            }
        }
        AddResult {
            view: self.view(),
            errors,
        }
    }

    /// Change how a video plays (SL-8).
    ///
    /// # Errors
    /// The item is not in the list, or is not a video.
    pub fn set_playback(&mut self, id: u64, patch: &PlaybackPatch) -> Result<(), UserError> {
        let playback = self
            .playback
            .get_mut(&ItemId(id))
            .ok_or_else(unknown_item)?;
        if let Some(paused) = patch.paused {
            playback.paused = paused;
        }
        if let Some(looped) = patch.looped {
            playback.looped = looped;
        }
        if let Some(muted) = patch.muted {
            playback.muted = muted;
        }
        if let Some(volume) = patch.volume {
            playback.volume = volume.min(100);
        }
        Ok(())
    }

    /// True when `id` is a video that is on screen right now.
    #[must_use]
    pub fn video_on_screen(&self, id: u64) -> bool {
        self.playback.contains_key(&ItemId(id)) && self.view().on_screen == Some(id)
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
        self.captures.remove(&id);
        self.playback.remove(&id);
        self.minimised.remove(&id);
        Ok(())
    }

    /// Add a window or screen at the bottom, with the eye off (CAP-1). The caller has
    /// already checked it is listed and may be picked (CAP-3).
    ///
    /// # Errors
    /// The list is full.
    pub fn add_capture(&mut self, source: SourceId, name: String) -> Result<(), UserError> {
        if self.stack.len() >= MAX_ITEMS {
            return Err(UserError::new(
                "list_full",
                "The show list is full.",
                "Remove some items, then add the rest.",
            ));
        }
        let id = ItemId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.stack.push(Item {
            id,
            name,
            visible: false,
            state: ItemState::Ready,
        });
        self.captures.insert(id, source);
        Ok(())
    }

    /// Re-check every captured window or screen. A closed one becomes `Unavailable` and
    /// is skipped on screen; a minimised one stays `Ready` with a badge (CAP-4, A4).
    pub fn refresh_captures(&mut self, provider: &dyn CaptureProvider) {
        let checks: Vec<(ItemId, SourceId)> = self
            .captures
            .iter()
            .map(|(id, source)| (*id, source.clone()))
            .collect();
        for (id, source) in checks {
            let effect = row_effect(provider.status(&source));
            self.stack.set_state(id, effect.state);
            if effect.minimised_badge {
                self.minimised.insert(id);
            } else {
                self.minimised.remove(&id);
            }
        }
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
                kind: if self.captures.contains_key(&item.id) {
                    "capture"
                } else if self.playback.contains_key(&item.id) {
                    "video"
                } else {
                    "image"
                },
                source: self
                    .captures
                    .get(&item.id)
                    .map(crate::capture::id_text)
                    .unwrap_or_default(),
                minimised: self.minimised.contains(&item.id),
                playback: self.playback.get(&item.id).copied().map(PlaybackView::from),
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

    fn mp4(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, b"\0\0\0\x20ftypisom\0\0\0\0").expect("write mp4");
        path
    }

    #[test]
    fn sl_8_videos_are_added_beside_pictures_with_the_eye_off() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let result = list.add_files(&[png(dir.path(), "a.png"), mp4(dir.path(), "talk.mp4")]);
        assert!(result.errors.is_empty());
        let kinds: Vec<_> = result.view.rows.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, vec!["image", "video"]);
        assert!(result.view.rows.iter().all(|r| !r.visible));
        assert_eq!(result.view.on_screen, None);
    }

    #[test]
    fn sl_8_a_fake_video_is_refused_and_the_rest_are_still_added() {
        let dir = tempfile::tempdir().expect("dir");
        let fake = dir.path().join("fake.mp4");
        fs::write(&fake, b"MZ\x90\x00 not a video").expect("write");
        let mut list = ShowList::default();
        let result = list.add_files(&[fake, mp4(dir.path(), "real.mp4")]);
        assert_eq!(names(&result.view), vec!["real.mp4"]);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].code, "file_not_a_video");
    }

    #[test]
    fn sl_8_a_new_video_plays_from_the_start_at_full_volume() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let view = list.add_files(&[mp4(dir.path(), "a.mp4")]).view;
        let play = view.rows[0].playback.expect("a video has playback");
        assert_eq!(
            (play.paused, play.looped, play.muted, play.volume),
            (false, false, false, 100)
        );
    }

    #[test]
    fn sl_8_playback_changes_apply_one_at_a_time_and_volume_stops_at_100() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_files(&[mp4(dir.path(), "a.mp4")]).view.rows[0].id;
        let patch = PlaybackPatch {
            looped: Some(true),
            volume: Some(250),
            ..PlaybackPatch::default()
        };
        list.set_playback(id, &patch).expect("change");
        let play = list.view().rows[0].playback.expect("playback");
        assert_eq!(
            (play.looped, play.paused, play.muted, play.volume),
            (true, false, false, 100)
        );
        let quiet = PlaybackPatch {
            muted: Some(true),
            volume: Some(30),
            ..PlaybackPatch::default()
        };
        list.set_playback(id, &quiet).expect("change");
        let play = list.view().rows[0].playback.expect("playback");
        assert_eq!((play.looped, play.muted, play.volume), (true, true, 30));
    }

    #[test]
    fn sl_8_pictures_have_no_playback_and_cannot_be_given_any() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_files(&[png(dir.path(), "a.png")]).view.rows[0].id;
        assert!(list.view().rows[0].playback.is_none());
        let error = list
            .set_playback(id, &PlaybackPatch::default())
            .expect_err("not a video");
        assert_eq!(error.code, "item_not_found");
        assert!(list.set_playback(999, &PlaybackPatch::default()).is_err());
    }

    #[test]
    fn sl_8_only_the_video_on_screen_can_be_skipped() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_files(&[mp4(dir.path(), "a.mp4")]).view.rows[0].id;
        assert!(!list.video_on_screen(id));
        list.set_visible(id, true).expect("eye on");
        assert!(list.video_on_screen(id));
    }
    #[test]
    fn sl_8_removing_a_video_forgets_it_was_a_video() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_files(&[mp4(dir.path(), "a.mp4")]).view.rows[0].id;
        list.remove(id).expect("remove");
        assert!(list.playback.is_empty());
    }
    #[test]
    fn sl_1_added_images_start_with_the_eye_off_and_nothing_on_screen() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let result = list.add_files(&[png(dir.path(), "a.png"), png(dir.path(), "b.png")]);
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
        let result = list.add_files(&[bad, png(dir.path(), "ok.png")]);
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
            .add_files(&[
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
        let id = list.add_files(&[png(dir.path(), "a.png")]).view.rows[0].id;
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
            .add_files(&[top.clone(), png(dir.path(), "next.png")])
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
        let id = list.add_files(&[png(dir.path(), "a.png")]).view.rows[0].id;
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
        let first = list.add_files(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.remove(first).expect("remove");
        let second = list.add_files(&[png(dir.path(), "b.png")]).view.rows[0].id;
        assert_ne!(first, second);
    }

    #[test]
    fn sl_1_the_list_is_capped() {
        let dir = tempfile::tempdir().expect("dir");
        let file = png(dir.path(), "a.png");
        let mut list = ShowList::default();
        let many = vec![file; MAX_ITEMS + 3];
        let result = list.add_files(&many);
        assert_eq!(result.view.rows.len(), MAX_ITEMS);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors.first().map(|e| e.code), Some("list_full"));
    }

    #[test]
    fn ipc_view_serialises_with_camel_case_keys() {
        let dir = tempfile::tempdir().expect("dir");
        let mut list = ShowList::default();
        let id = list.add_files(&[png(dir.path(), "a.png")]).view.rows[0].id;
        list.set_visible(id, true).expect("on");
        let json = serde_json::to_string(&list.view()).expect("json");
        assert!(json.contains("\"onScreen\":"), "{json}");
        assert!(json.contains("\"badge\":\"onScreen\""), "{json}");
    }

    mod captures {
        use sp_capture::fake::FakeCaptureProvider;
        use sp_capture::{Candidate, SourceStatus};

        use super::*;

        fn window(handle: u64) -> Candidate {
            Candidate {
                id: SourceId::Window(handle),
                title: "Call".to_owned(),
                app: None,
                width: 1280,
                height: 720,
            }
        }

        fn id_of(list: &ShowList, name: &str) -> u64 {
            list.view()
                .rows
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.id)
                .expect("row")
        }

        #[test]
        fn cap_1_a_captured_window_is_added_with_the_eye_off_and_its_source_kept() {
            let mut list = ShowList::default();
            assert!(list
                .add_capture(SourceId::Window(7), "Call".to_owned())
                .is_ok());
            let view = list.view();
            let row = view.rows.first().expect("row");
            assert_eq!(
                (row.kind, row.visible, row.state),
                ("capture", false, "ready")
            );
            assert_eq!(row.source, "window:7");
            assert_eq!(row.path, "");
            assert_eq!(view.on_screen, None);
        }

        #[test]
        fn a4_a_closed_window_becomes_unavailable_and_the_next_item_takes_over() {
            let dir = tempfile::tempdir().expect("dir");
            let mut list = ShowList::default();
            list.add_files(&[png(dir.path(), "a.png")]);
            list.add_capture(SourceId::Window(1), "Call".to_owned())
                .expect("add");
            let (picture, call) = (id_of(&list, "a.png"), id_of(&list, "Call"));
            list.move_item(1, 0).expect("move");
            list.set_visible(picture, true).expect("eye");
            list.set_visible(call, true).expect("eye");

            let mut fake = FakeCaptureProvider::new(vec![window(1)]);
            list.refresh_captures(&fake);
            assert_eq!(list.view().on_screen, Some(call));

            fake.set_status(SourceId::Window(1), SourceStatus::Gone);
            list.refresh_captures(&fake);
            let view = list.view();
            assert_eq!(view.on_screen, Some(picture));
            let row = view.rows.iter().find(|r| r.id == call).expect("row");
            assert_eq!((row.state, row.badge), ("unavailable", "notAvailable"));
        }

        #[test]
        fn cap_4_a_minimised_window_stays_ready_with_a_badge_and_clears_when_restored() {
            let mut list = ShowList::default();
            list.add_capture(SourceId::Window(1), "Call".to_owned())
                .expect("add");
            let call = id_of(&list, "Call");
            list.set_visible(call, true).expect("eye");
            let mut fake = FakeCaptureProvider::new(vec![window(1)]);

            fake.set_status(SourceId::Window(1), SourceStatus::Minimised);
            list.refresh_captures(&fake);
            let row = list.view().rows.remove(0);
            assert_eq!((row.state, row.minimised), ("ready", true));
            assert_eq!(list.view().on_screen, Some(call));

            fake.set_status(SourceId::Window(1), SourceStatus::Live);
            list.refresh_captures(&fake);
            assert!(!list.view().rows.remove(0).minimised);
        }

        #[test]
        fn cap_4_a_window_that_comes_back_is_ready_again() {
            let mut list = ShowList::default();
            list.add_capture(SourceId::Window(1), "Call".to_owned())
                .expect("add");
            let mut fake = FakeCaptureProvider::new(vec![window(1)]);
            fake.set_status(SourceId::Window(1), SourceStatus::Gone);
            list.refresh_captures(&fake);
            assert_eq!(
                list.view().rows.first().map(|r| r.state),
                Some("unavailable")
            );
            fake.set_status(SourceId::Window(1), SourceStatus::Live);
            list.refresh_captures(&fake);
            assert_eq!(list.view().rows.first().map(|r| r.state), Some("ready"));
        }

        #[test]
        fn cap_1_removing_a_capture_forgets_it() {
            let mut list = ShowList::default();
            list.add_capture(SourceId::Window(1), "Call".to_owned())
                .expect("add");
            let call = id_of(&list, "Call");
            list.remove(call).expect("remove");
            assert!(list.view().rows.is_empty());
            // Refreshing with nothing to check must not bring it back.
            list.refresh_captures(&FakeCaptureProvider::new(vec![window(1)]));
            assert!(list.view().rows.is_empty());
        }
    }
}

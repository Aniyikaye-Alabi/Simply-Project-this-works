//! SimplyProject desktop shell.
//!
//! This crate only wires windows and IPC to the `sp-*` crates. Logic belongs in those
//! crates, not here (AGENTS.md section 4.1).

mod capture;
mod output;
mod show_list;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use output::OutputState;

use show_list::{AddResult, ErrorView, PlaybackPatch, ShowList, ShowListView};
use sp_media::{IMAGE_EXTENSIONS, VIDEO_EXTENSIONS};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// The show list shared by every command.
#[derive(Default)]
struct AppState {
    show_list: Mutex<ShowList>,
}

impl AppState {
    /// A crash in one command must not lock the list for good, so a poisoned lock is
    /// recovered rather than propagated (AGENTS.md section 4.2).
    fn list(&self) -> MutexGuard<'_, ShowList> {
        self.show_list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Let the control window draw thumbnails and the preview for these files, and
/// nothing else. The file scope starts empty (ADR 0002); only files the user added
/// and that passed the checks are ever allowed.
fn allow_previews(app: &AppHandle, view: &ShowListView) {
    let scope = app.asset_protocol_scope();
    for row in &view.rows {
        // A file that cannot be allowed simply shows no thumbnail.
        let _ = scope.allow_file(&row.path);
    }
}

/// The current list. Also re-checks that each file is still there.
#[tauri::command]
async fn show_list_get(state: State<'_, AppState>) -> Result<ShowListView, ErrorView> {
    let mut list = state.list();
    list.refresh_files();
    list.refresh_captures(&capture::real_provider());
    Ok(list.view())
}

/// Every extension the Add button offers: pictures first, then videos.
fn all_extensions() -> Vec<&'static str> {
    IMAGE_EXTENSIONS
        .iter()
        .chain(VIDEO_EXTENSIONS.iter())
        .copied()
        .collect()
}

/// Add picture files that were dropped on the window. Paths come from the UI, so
/// every one is checked in Rust.
#[tauri::command]
async fn show_list_add(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<AddResult, ErrorView> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let result = state.list().add_files(&paths);
    allow_previews(&app, &result.view);
    output::refresh(&app);
    Ok(result)
}

/// Open the system file picker and add what the user chooses (the Add button).
/// The picker is opened from Rust so the window never gets general dialog access.
#[tauri::command]
async fn show_list_add_with_picker(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AddResult, ErrorView> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Pictures and videos", &all_extensions())
        .blocking_pick_files();
    let paths: Vec<PathBuf> = picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .collect();
    let result = state.list().add_files(&paths);
    allow_previews(&app, &result.view);
    output::refresh(&app);
    Ok(result)
}

/// Turn an item's eye on or off.
#[tauri::command]
async fn show_list_set_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    visible: bool,
) -> Result<ShowListView, ErrorView> {
    let view = {
        let mut list = state.list();
        list.set_visible(id, visible)?;
        list.view()
    };
    output::refresh(&app);
    Ok(view)
}

/// Move a row. The UI calls this once, when a drag is dropped.
#[tauri::command]
async fn show_list_move(
    app: AppHandle,
    state: State<'_, AppState>,
    from: usize,
    to: usize,
) -> Result<ShowListView, ErrorView> {
    let view = {
        let mut list = state.list();
        list.move_item(from, to)?;
        list.view()
    };
    output::refresh(&app);
    Ok(view)
}

/// Remove an item.
#[tauri::command]
async fn show_list_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
) -> Result<ShowListView, ErrorView> {
    let view = {
        let mut list = state.list();
        list.remove(id)?;
        list.view()
    };
    output::refresh(&app);
    Ok(view)
}

/// Change how a video plays: pause, loop, mute or volume (SL-8).
#[tauri::command]
async fn show_list_set_video(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    patch: PlaybackPatch,
) -> Result<ShowListView, ErrorView> {
    let view = {
        let mut list = state.list();
        list.set_playback(id, &patch)?;
        list.view()
    };
    output::refresh(&app);
    Ok(view)
}

/// Jump a video forward or back by a few seconds, if it is the one on screen (SL-8).
#[tauri::command]
async fn show_list_skip_video(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    seconds: i32,
) -> Result<(), ErrorView> {
    let on_screen = state.list().video_on_screen(id);
    if on_screen {
        output::skip_video(&app, seconds.clamp(-120, 120));
    }
    Ok(())
}

/// Starts the app. A start-up failure is reported and the process exits cleanly,
/// because panics must never reach the user (AGENTS.md section 4.2).
pub fn run() {
    // The output page starts videos by itself, with sound, with nobody clicking on it.
    // Windows would otherwise hold them back until someone touches that window (SL-8).
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--autoplay-policy=no-user-gesture-required",
        );
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .manage(OutputState::default())
        .setup(|app| {
            output::watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the control window must never leave the output behind.
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            show_list_get,
            show_list_add,
            show_list_add_with_picker,
            show_list_set_visible,
            show_list_move,
            show_list_remove,
            show_list_set_video,
            show_list_skip_video,
            capture::capture_sources,
            capture::capture_thumbnail,
            capture::capture_add,
            output::output_status,
            output::output_start,
            output::output_stop,
            output::output_frame,
            output::output_choose,
            output::output_identify,
            output::output_extend_screens,
            output::output_open_display_settings,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("SimplyProject could not start: {err}");
        std::process::exit(1);
    }
}

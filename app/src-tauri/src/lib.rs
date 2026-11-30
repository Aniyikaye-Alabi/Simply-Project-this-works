//! SimplyProject desktop shell.
//!
//! This crate only wires windows and IPC to the `sp-*` crates. Logic belongs in those
//! crates, not here (AGENTS.md section 4.1).

mod show_list;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use show_list::{AddResult, ErrorView, ShowList, ShowListView};
use tauri::State;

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

/// The current list. Also re-checks that each file is still there.
#[tauri::command]
async fn show_list_get(state: State<'_, AppState>) -> Result<ShowListView, ErrorView> {
    let mut list = state.list();
    list.refresh_files();
    Ok(list.view())
}

/// Add picture files. Paths come from the UI, so every one is checked in Rust.
#[tauri::command]
async fn show_list_add(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<AddResult, ErrorView> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    Ok(state.list().add_images(&paths))
}

/// Turn an item's eye on or off.
#[tauri::command]
async fn show_list_set_visible(
    state: State<'_, AppState>,
    id: u64,
    visible: bool,
) -> Result<ShowListView, ErrorView> {
    let mut list = state.list();
    list.set_visible(id, visible)?;
    Ok(list.view())
}

/// Move a row. The UI calls this once, when a drag is dropped.
#[tauri::command]
async fn show_list_move(
    state: State<'_, AppState>,
    from: usize,
    to: usize,
) -> Result<ShowListView, ErrorView> {
    let mut list = state.list();
    list.move_item(from, to)?;
    Ok(list.view())
}

/// Remove an item.
#[tauri::command]
async fn show_list_remove(state: State<'_, AppState>, id: u64) -> Result<ShowListView, ErrorView> {
    let mut list = state.list();
    list.remove(id)?;
    Ok(list.view())
}

/// Starts the app. A start-up failure is reported and the process exits cleanly,
/// because panics must never reach the user (AGENTS.md section 4.2).
pub fn run() {
    let result = tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            show_list_get,
            show_list_add,
            show_list_set_visible,
            show_list_move,
            show_list_remove,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("SimplyProject could not start: {err}");
        std::process::exit(1);
    }
}

//! The output window and the commands that start and stop it (PRD OUT-1, OUT-4 to
//! OUT-6). The rules are in `sp-display`; this file only draws and wires.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use sp_core::UserError;
use sp_display::{
    hide_from_window_switcher, preselect, Display, DisplayProvider, Frame, OutputRenderer,
    OutputSession, Preselection, SessionStatus, WindowsDisplayProvider,
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder,
};

use crate::show_list::ErrorView;
use crate::AppState;

/// Label of the output window. Its capability file uses the same name.
const LABEL: &str = "output";

/// How often screens and files are re-checked (OUT-5).
const WATCH_EVERY: Duration = Duration::from_millis(500);

/// What the output page is told to draw.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FrameView {
    kind: &'static str,
    path: Option<String>,
}

impl From<&Frame> for FrameView {
    fn from(frame: &Frame) -> Self {
        match frame {
            Frame::Standby => Self {
                kind: "standby",
                path: None,
            },
            Frame::Image(path) => Self {
                kind: "image",
                path: Some(path.to_string_lossy().into_owned()),
            },
        }
    }
}

/// What the status bar shows (CTL-4).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputStatusView {
    /// `off`, `live` or `paused`.
    state: &'static str,
    /// The screen in use, or the one that would be used. `None` means no projector.
    screen_name: Option<String>,
    /// Why it is paused.
    reason: Option<ErrorView>,
}

/// The session, shared by the commands and the watcher.
#[derive(Default)]
pub struct OutputState {
    session: Mutex<OutputSession>,
}

impl OutputState {
    fn session(&self) -> MutexGuard<'_, OutputSession> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn window_failed() -> UserError {
    UserError::new(
        "output_window_failed",
        "The picture could not be put on that screen.",
        "Unplug the projector, plug it back in, then try again.",
    )
}

/// Draws the output in its own window.
struct WindowRenderer<'a>(&'a AppHandle);

impl OutputRenderer for WindowRenderer<'_> {
    fn open(&mut self, display: &Display) -> Result<(), UserError> {
        let window =
            WebviewWindowBuilder::new(self.0, LABEL, WebviewUrl::App("output.html".into()))
                .title("SimplyProject output")
                .visible(false)
                .decorations(false)
                .resizable(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .focused(false)
                .focusable(false)
                .build()
                .map_err(|_| window_failed())?;
        // Move onto the screen first, so fullscreen picks that screen.
        window
            .set_position(PhysicalPosition::new(display.x, display.y))
            .and_then(|()| window.set_fullscreen(true))
            .and_then(|()| window.show())
            .map_err(|_| window_failed())?;
        if let Ok(handle) = window.hwnd() {
            hide_from_window_switcher(handle.0 as isize);
        }
        Ok(())
    }

    fn show(&mut self, frame: &Frame) -> Result<(), UserError> {
        self.0
            .emit_to(LABEL, "frame", FrameView::from(frame))
            .map_err(|_| window_failed())
    }

    fn close(&mut self) {
        if let Some(window) = self.0.get_webview_window(LABEL) {
            // `destroy` frees the label at once, so it can be reopened.
            let _ = window.destroy();
        }
    }
}

/// The resolver's answer, as a frame.
fn current_frame(app: &AppHandle) -> Frame {
    let view = app.state::<AppState>().list().view();
    view.rows
        .iter()
        .find(|row| Some(row.id) == view.on_screen)
        .map_or(Frame::Standby, |row| Frame::Image(row.path.clone().into()))
}

fn provider(app: &AppHandle) -> WindowsDisplayProvider {
    let control = app
        .get_webview_window("main")
        .and_then(|window| window.hwnd().ok());
    match control {
        Some(handle) => WindowsDisplayProvider::new().with_control_window(handle.0 as isize),
        None => WindowsDisplayProvider::new(),
    }
}

/// Apply the current screens and list to the output. Does nothing when off.
pub fn refresh(app: &AppHandle) {
    let state = app.state::<OutputState>();
    let mut session = state.session();
    if session.status() == SessionStatus::Off {
        return;
    }
    let provider = provider(app);
    let Ok(displays) = provider.displays() else {
        return;
    };
    // A failure is retried on the next tick.
    let _ = session.sync(
        provider.control_window_display().as_ref(),
        &displays,
        &current_frame(app),
        &mut WindowRenderer(app),
    );
}

/// Watch for unplugged screens and deleted files (OUT-5, SL-6).
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(WATCH_EVERY);
        app.state::<AppState>().list().refresh_files();
        refresh(&app);
    });
}

fn status_view(app: &AppHandle) -> Result<OutputStatusView, ErrorView> {
    let displays = provider(app).displays()?;
    let state = app.state::<OutputState>();
    let session = state.session();
    let (state_name, reason) = match session.status() {
        SessionStatus::Off => ("off", None),
        SessionStatus::Live => ("live", None),
        SessionStatus::Paused(check) => ("paused", check.to_user_error().map(ErrorView::from)),
    };
    let wanted = if session.status() == SessionStatus::Off {
        match preselect(&displays) {
            Preselection::Chosen(id) => Some(id),
            Preselection::NoProjector => None,
        }
    } else {
        session.chosen().cloned()
    };
    let screen_name = wanted.and_then(|id| {
        let found = displays.into_iter().find(|d| d.id == id)?;
        Some(format!("{} ({}×{})", found.name, found.width, found.height))
    });
    Ok(OutputStatusView {
        state: state_name,
        screen_name,
        reason,
    })
}

/// Whether the output is off, live or paused, and on which screen.
#[tauri::command]
pub async fn output_status(app: AppHandle) -> Result<OutputStatusView, ErrorView> {
    status_view(&app)
}

/// Start showing on the second screen (the user's one-click confirmation, OUT-1).
#[tauri::command]
pub async fn output_start(
    app: AppHandle,
    state: State<'_, OutputState>,
) -> Result<OutputStatusView, ErrorView> {
    {
        let provider = provider(&app);
        let displays = provider.displays()?;
        let Preselection::Chosen(id) = preselect(&displays) else {
            return Err(UserError::new(
                "no_projector",
                "No second screen was found.",
                "Connect your projector or TV, and set Windows to Extend.",
            )
            .into());
        };
        state.session().start(
            &id,
            provider.control_window_display().as_ref(),
            &displays,
            &current_frame(&app),
            &mut WindowRenderer(&app),
        )?;
    }
    status_view(&app)
}

/// Stop showing.
#[tauri::command]
pub async fn output_stop(
    app: AppHandle,
    state: State<'_, OutputState>,
) -> Result<OutputStatusView, ErrorView> {
    state.session().stop(&mut WindowRenderer(&app));
    status_view(&app)
}

/// The current frame, for the output page when it has just loaded.
#[tauri::command]
pub async fn output_frame(app: AppHandle) -> Result<FrameView, ErrorView> {
    Ok(FrameView::from(&current_frame(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_4_frames_reach_the_page_as_kind_and_path() {
        let standby = FrameView::from(&Frame::Standby);
        assert_eq!((standby.kind, standby.path), ("standby", None));
        let image = FrameView::from(&Frame::Image("a.png".into()));
        assert_eq!(
            (image.kind, image.path),
            ("image", Some("a.png".to_owned()))
        );
    }
}

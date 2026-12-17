//! The output window and the commands that start and stop it (PRD OUT-1, OUT-4 to
//! OUT-6). The rules are in `sp-display`; this file only draws and wires.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use sp_core::UserError;
use sp_display::{
    hide_from_window_switcher, identify_numbers, selected_screen, Display, DisplayArranger,
    DisplayId, DisplayProvider, Frame, OutputRenderer, OutputSession, SessionStatus,
    WindowsDisplayProvider,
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

/// How long each screen shows its number (OUT-2).
const IDENTIFY_FOR: Duration = Duration::from_secs(3);

/// One screen in the "Show on" list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenView {
    id: String,
    /// The number "Identify" flashes on it.
    number: u32,
    name: String,
    width: u32,
    height: u32,
    /// True if the app itself is on this screen.
    is_this_screen: bool,
}

/// What the status bar shows (CTL-4).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputStatusView {
    /// `off`, `live` or `paused`.
    state: &'static str,
    /// The screen in use, or the one that would be used. `None` means no projector.
    selected_id: Option<String>,
    /// Every connected screen, in number order.
    screens: Vec<ScreenView>,
    /// Why it is paused.
    reason: Option<ErrorView>,
}

/// The session, shared by the commands and the watcher.
#[derive(Default)]
pub struct OutputState {
    session: Mutex<OutputSession>,
    /// The screen the user picked, if any.
    picked: Mutex<Option<DisplayId>>,
}

impl OutputState {
    fn session(&self) -> MutexGuard<'_, OutputSession> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn picked(&self) -> MutexGuard<'_, Option<DisplayId>> {
        self.picked.lock().unwrap_or_else(PoisonError::into_inner)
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
    let provider = provider(app);
    let displays = provider.displays()?;
    let control = provider.control_window_display();
    let state = app.state::<OutputState>();
    let (status, showing_on) = {
        let session = state.session();
        (session.status(), session.chosen().cloned())
    };
    let (state_name, reason) = match status {
        SessionStatus::Off => ("off", None),
        SessionStatus::Live => ("live", None),
        SessionStatus::Paused(check) => ("paused", check.to_user_error().map(ErrorView::from)),
    };
    let selected = if status == SessionStatus::Off {
        selected_screen(state.picked().as_ref(), &displays)
    } else {
        showing_on
    };
    let screens = identify_numbers(&displays)
        .into_iter()
        .filter_map(|(id, number)| {
            let display = displays.iter().find(|d| d.id == id)?;
            Some(ScreenView {
                is_this_screen: control.as_ref() == Some(&id),
                id: id.0,
                number,
                name: display.name.clone(),
                width: display.width,
                height: display.height,
            })
        })
        .collect();
    Ok(OutputStatusView {
        state: state_name,
        selected_id: selected.map(|id| id.0),
        screens,
        reason,
    })
}

fn no_projector() -> UserError {
    UserError::new(
        "no_projector",
        "No second screen was found.",
        "Connect your projector or TV, and set Windows to Extend.",
    )
}

/// Pick a screen under "Show on" (OUT-2). While showing, the picture moves there.
#[tauri::command]
pub async fn output_choose(
    app: AppHandle,
    state: State<'_, OutputState>,
    id: String,
) -> Result<OutputStatusView, ErrorView> {
    {
        let provider = provider(&app);
        let displays = provider.displays()?;
        let id = DisplayId(id);
        // Only a screen Windows reports right now is accepted from the UI.
        if !displays.iter().any(|d| d.id == id) {
            return Err(UserError::new(
                "display_disconnected",
                "The screen you picked is not connected.",
                "Plug it back in, or pick another screen.",
            )
            .into());
        }
        let frame = current_frame(&app);
        let mut session = state.session();
        if session.status() != SessionStatus::Off {
            session.start(
                &id,
                provider.control_window_display().as_ref(),
                &displays,
                &frame,
                &mut WindowRenderer(&app),
            )?;
        }
        *state.picked() = Some(id);
    }
    status_view(&app)
}

/// The "Extend my screens" button (OUT-3).
#[tauri::command]
pub async fn output_extend_screens(app: AppHandle) -> Result<OutputStatusView, ErrorView> {
    WindowsDisplayProvider::new().extend_screens()?;
    status_view(&app)
}

/// The fallback link to Windows Display settings (OUT-3).
#[tauri::command]
pub async fn output_open_display_settings() -> Result<(), ErrorView> {
    Ok(WindowsDisplayProvider::new().open_display_settings()?)
}

/// Flash each screen's number on it (OUT-2). Not while showing, so the audience
/// never sees it.
#[tauri::command]
pub async fn output_identify(
    app: AppHandle,
    state: State<'_, OutputState>,
) -> Result<(), ErrorView> {
    if state.session().status() != SessionStatus::Off {
        return Err(UserError::new(
            "identify_while_showing",
            "Numbers would appear in front of your audience.",
            "Press Stop showing first.",
        )
        .into());
    }
    let displays = provider(&app).displays()?;
    let mut opened = Vec::new();
    for (id, number) in identify_numbers(&displays) {
        let Some(display) = displays.iter().find(|d| d.id == id) else {
            continue;
        };
        let label = format!("identify-{number}");
        if app.get_webview_window(&label).is_some() {
            continue;
        }
        let window =
            WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("identify.html".into()))
                .title("SimplyProject screen number")
                .initialization_script(format!("window.__SCREEN_NUMBER__ = {number};"))
                .inner_size(320.0, 320.0)
                .visible(false)
                .decorations(false)
                .resizable(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .focused(false)
                .focusable(false)
                .build()
                .map_err(|_| window_failed())?;
        // Sit in the middle of that screen. The window size is in logical pixels.
        let side = 320 * display.scale_percent / 100;
        let x = display
            .x
            .saturating_add_unsigned(display.width.saturating_sub(side) / 2);
        let y = display
            .y
            .saturating_add_unsigned(display.height.saturating_sub(side) / 2);
        window
            .set_position(PhysicalPosition::new(x, y))
            .and_then(|()| window.show())
            .map_err(|_| window_failed())?;
        opened.push(window);
    }
    std::thread::spawn(move || {
        std::thread::sleep(IDENTIFY_FOR);
        for window in opened {
            let _ = window.destroy();
        }
    });
    Ok(())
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
        let picked = state.picked().clone();
        let Some(id) = selected_screen(picked.as_ref(), &displays) else {
            return Err(no_projector().into());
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

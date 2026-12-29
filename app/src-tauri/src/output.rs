//! The output window and the commands that start and stop it (PRD OUT-1, OUT-4 to
//! OUT-6). The rules are in `sp-display`; this file only draws and wires.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use sp_core::UserError;
use sp_display::{
    identify_numbers, protect_output_window, selected_screen, Display, DisplayArranger, DisplayId,
    DisplayProvider, Frame, LiveOutputRenderer, OutputRenderer, OutputSession, SessionStatus,
    WgpuSurface, WindowsDisplayProvider,
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder,
};

use crate::capture::CaptureLiveSource;
use crate::show_list::{ErrorView, PlaybackView, ShowListView};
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
    /// For a video: how it plays.
    playback: Option<PlaybackView>,
}

impl From<&Frame> for FrameView {
    fn from(frame: &Frame) -> Self {
        match frame {
            Frame::Standby => Self {
                kind: "standby",
                path: None,
                playback: None,
            },
            Frame::Image(path) => Self {
                kind: "image",
                path: Some(path.to_string_lossy().into_owned()),
                playback: None,
            },
            Frame::Video { path, playback } => Self {
                kind: "video",
                path: Some(path.to_string_lossy().into_owned()),
                playback: Some((*playback).into()),
            },
            // Live windows are drawn by the native surface, never by this page. If one
            // ever reaches it, the page shows standby.
            Frame::Live(_) => Self {
                kind: "standby",
                path: None,
                playback: None,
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
    /// Draws the output. Made on first use, because it needs the app handle. Always
    /// locked after `session`.
    renderer: Mutex<Option<AppRenderer>>,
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

/// Draws the output: pictures and standby in a web window, live windows on a native
/// surface on top of it (ADR 0004).
type AppRenderer = LiveOutputRenderer<WindowRenderer, CaptureLiveSource, WgpuSurface>;

/// Run `work` with the session and the renderer, both locked, in that order.
fn with_output<R>(
    app: &AppHandle,
    work: impl FnOnce(&mut OutputSession, &mut AppRenderer) -> R,
) -> R {
    let state = app.state::<OutputState>();
    let mut session = state.session();
    let mut slot = state
        .renderer
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let renderer = slot.get_or_insert_with(|| {
        LiveOutputRenderer::new(
            WindowRenderer(app.clone()),
            CaptureLiveSource::new(app.clone()),
            WgpuSurface::new(),
        )
    });
    work(&mut session, renderer)
}

/// Draws pictures and standby in the output web window.
struct WindowRenderer(AppHandle);

impl OutputRenderer for WindowRenderer {
    fn open(&mut self, display: &Display) -> Result<(), UserError> {
        let window =
            WebviewWindowBuilder::new(&self.0, LABEL, WebviewUrl::App("output.html".into()))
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
        // Out of Alt+Tab, never focused, and invisible to screen capture (CAP-3, OUT-4).
        if let Ok(handle) = window.hwnd() {
            protect_output_window(handle.0 as isize);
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

/// The resolver's answer, as a frame. No item on means standby, never a desktop.
///
/// A captured window or screen is drawn live by the native surface (ADR 0004).
fn frame_for(view: &ShowListView) -> Frame {
    view.rows
        .iter()
        .find(|row| Some(row.id) == view.on_screen)
        .map_or(Frame::Standby, |row| {
            if row.kind == "capture" {
                Frame::Live(row.source.clone())
            } else if row.kind == "video" {
                Frame::Video {
                    path: row.path.clone().into(),
                    playback: row.playback.map(Into::into).unwrap_or_default(),
                }
            } else {
                Frame::Image(row.path.clone().into())
            }
        })
}

fn current_frame(app: &AppHandle) -> Frame {
    frame_for(&app.state::<AppState>().list().view())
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

/// The screen the output is on or would use, if any. The picker uses it to refuse
/// capturing that screen (CAP-3).
pub fn output_screen(app: &AppHandle) -> Option<DisplayId> {
    let displays = provider(app).displays().ok()?;
    let picked = app.state::<OutputState>().picked().clone();
    selected_screen(picked.as_ref(), &displays)
}

/// Tell the output page to jump the video it is playing (SL-8). A failure is ignored:
/// the video simply carries on.
pub fn skip_video(app: &AppHandle, seconds: i32) {
    let _ = app.emit_to(LABEL, "video_skip", seconds);
}

/// Apply the current screens and list to the output. Does nothing when off.
pub fn refresh(app: &AppHandle) {
    with_output(app, |session, renderer| {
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
            renderer,
        );
    });
}

/// Watch for unplugged screens and deleted files (OUT-5, SL-6).
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(WATCH_EVERY);
        {
            let state = app.state::<AppState>();
            let mut list = state.list();
            list.refresh_files();
            list.refresh_captures(&crate::capture::real_provider());
        }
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
        with_output(&app, |session, renderer| {
            if session.status() == SessionStatus::Off {
                return Ok(());
            }
            session.start(
                &id,
                provider.control_window_display().as_ref(),
                &displays,
                &frame,
                renderer,
            )
        })?;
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
        let frame = current_frame(&app);
        with_output(&app, |session, renderer| {
            session.start(
                &id,
                provider.control_window_display().as_ref(),
                &displays,
                &frame,
                renderer,
            )
        })?;
    }
    status_view(&app)
}

/// Stop showing.
#[tauri::command]
pub async fn output_stop(app: AppHandle) -> Result<OutputStatusView, ErrorView> {
    with_output(&app, |session, renderer| session.stop(renderer));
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
    use sp_display::VideoPlayback;

    /// M1 exit check (PRD section 10): drop 3 images, toggle eyes, drag the order. What
    /// the fake projector shows must equal the resolver's answer after every step.
    #[test]
    fn m1_exit_projector_output_matches_the_resolver_every_time() {
        use crate::show_list::tests::png;
        use crate::show_list::ShowList;
        use sp_display::fake::FakeOutputRenderer;
        use sp_display::{Display, DisplayId};

        let dir = tempfile::tempdir().expect("dir");
        let paths: Vec<_> = ["1.png", "2.png", "3.png"]
            .iter()
            .map(|name| png(dir.path(), name))
            .collect();
        // The list stores each file's full path, so compare against that form.
        let full: Vec<String> = paths
            .iter()
            .map(|p| {
                std::fs::canonicalize(p)
                    .expect("canonical")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let screen = |name: &str, x: i32, primary: bool| Display {
            id: DisplayId(name.to_owned()),
            name: name.to_owned(),
            width: 1920,
            height: 1080,
            scale_percent: 100,
            x,
            y: 0,
            is_primary: primary,
        };
        let displays = [screen("LAPTOP", 0, true), screen("PROJECTOR", 1920, false)];
        let laptop = DisplayId("LAPTOP".to_owned());
        let projector = DisplayId("PROJECTOR".to_owned());

        let mut list = ShowList::default();
        let mut renderer = FakeOutputRenderer::new();
        let mut session = OutputSession::new();
        let ids: Vec<u64> = list
            .add_files(&paths)
            .view
            .rows
            .iter()
            .map(|r| r.id)
            .collect();

        // After every step, the projector shows exactly the resolver's answer.
        let check = |list: &ShowList, renderer: &FakeOutputRenderer, expect: Option<usize>| {
            let view = list.view();
            assert_eq!(view.on_screen, expect.map(|i| ids[i]));
            let wanted = frame_for(&view);
            assert_eq!(renderer.on_screen_now(), Some(&wanted));
            match expect {
                Some(i) => assert_eq!(wanted, Frame::Image(full[i].clone().into())),
                None => assert_eq!(wanted, Frame::Standby),
            }
        };
        let sync =
            |list: &ShowList, renderer: &mut FakeOutputRenderer, session: &mut OutputSession| {
                session
                    .sync(Some(&laptop), &displays, &frame_for(&list.view()), renderer)
                    .expect("sync");
            };

        // Go live with nothing on: standby, never a desktop (A3).
        session
            .start(
                &projector,
                Some(&laptop),
                &displays,
                &frame_for(&list.view()),
                &mut renderer,
            )
            .expect("start");
        assert_eq!(renderer.open_on(), Some(&projector));
        check(&list, &renderer, None);

        // Eyes on 2 and 3: picture 2 shows (A2).
        for i in [1, 2] {
            list.set_visible(ids[i], true).expect("eye");
            sync(&list, &mut renderer, &mut session);
        }
        check(&list, &renderer, Some(1));

        // Drag 3 above 2: picture 3 shows.
        list.move_item(2, 1).expect("drag");
        sync(&list, &mut renderer, &mut session);
        check(&list, &renderer, Some(2));

        // Picture 3's file is deleted: it is skipped, 2 shows (SL-6).
        std::fs::remove_file(&paths[2]).expect("delete");
        list.refresh_files();
        sync(&list, &mut renderer, &mut session);
        check(&list, &renderer, Some(1));

        // Remove the one on screen: the next eligible takes over, then none.
        list.remove(ids[1]).expect("remove");
        sync(&list, &mut renderer, &mut session);
        check(&list, &renderer, None);
    }

    #[test]
    fn out_4_frames_reach_the_page_as_kind_and_path() {
        let standby = FrameView::from(&Frame::Standby);
        assert_eq!((standby.kind, standby.path), ("standby", None));
        let image = FrameView::from(&Frame::Image("a.png".into()));
        assert_eq!(
            (image.kind, image.path),
            ("image", Some("a.png".to_owned()))
        );
        let video = FrameView::from(&Frame::Video {
            path: "a.mp4".into(),
            playback: VideoPlayback::default(),
        });
        assert_eq!(
            (video.kind, video.path),
            ("video", Some("a.mp4".to_owned()))
        );
    }
}

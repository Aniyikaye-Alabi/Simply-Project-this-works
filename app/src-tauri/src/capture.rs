//! The "Add window or screen" picker's backend (PRD CAP-1, CAP-3).
//!
//! The rules (what is listed, what is blocked, what ids are accepted) are plain
//! functions over the `sp-capture` traits, so they are tested with fakes. The commands
//! at the bottom only supply the real Windows providers.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;
use sp_capture::{
    check_pickable, group, start_stream, Candidate, CaptureProvider, Excluded, SourceId,
    StreamHandle, Thumbnailer, WindowsCaptureProvider, WindowsThumbnailer,
};
use sp_core::UserError;
use sp_display::{
    monitor_handle, DisplayId, DisplayProvider, FrameSink, LiveFrame, LiveSource, LiveStream,
    WindowsDisplayProvider,
};
use tauri::{AppHandle, Manager, State};

use crate::output;
use crate::show_list::{AddResult, ErrorView};
use crate::AppState;

/// Largest preview we ever make, in pixels.
const THUMB_WIDTH: u32 = 320;
const THUMB_HEIGHT: u32 = 180;

/// One row in the picker.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceView {
    /// Opaque id the UI sends back: `screen:<device path>` or `window:<number>`.
    id: String,
    title: String,
    /// The program a window belongs to.
    app: Option<String>,
    width: u32,
    height: u32,
    /// Set when it cannot be picked, with the reason in plain words (CAP-3).
    blocked: Option<ErrorView>,
}

/// The picker's two groups.
#[derive(Debug, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourcesView {
    screens: Vec<SourceView>,
    windows: Vec<SourceView>,
}

/// A preview picture, as a data URL the page can show without file access.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailView {
    data_url: String,
    width: u32,
    height: u32,
}

/// The id text the UI uses for a source.
pub(crate) fn id_text(id: &SourceId) -> String {
    match id {
        SourceId::Screen(path) => format!("screen:{path}"),
        SourceId::Window(handle) => format!("window:{handle}"),
    }
}

/// Read an id from the UI. Anything that is not exactly one of our two shapes is refused.
fn parse_id(text: &str) -> Option<SourceId> {
    if let Some(path) = text.strip_prefix("screen:") {
        return (!path.is_empty()).then(|| SourceId::Screen(path.to_owned()));
    }
    let number = text.strip_prefix("window:")?;
    number.parse::<u64>().ok().map(SourceId::Window)
}

fn view_of(candidate: &Candidate, excluded: &Excluded) -> SourceView {
    SourceView {
        id: id_text(&candidate.id),
        title: candidate.title.clone(),
        app: candidate.app.clone(),
        width: candidate.width,
        height: candidate.height,
        blocked: check_pickable(&candidate.id, excluded)
            .err()
            .map(ErrorView::from),
    }
}

/// Everything the picker lists, grouped, with blocked ones marked (CAP-1, CAP-3).
fn sources_view(candidates: &[Candidate], excluded: &Excluded) -> SourcesView {
    let groups = group(candidates);
    SourcesView {
        screens: groups
            .screens
            .iter()
            .map(|c| view_of(c, excluded))
            .collect(),
        windows: groups
            .windows
            .iter()
            .map(|c| view_of(c, excluded))
            .collect(),
    }
}

/// The source and name for an item the user chose. The id must be one the system lists
/// right now and must not be blocked (CAP-1, CAP-3).
fn pick_capture(
    candidates: &[Candidate],
    excluded: &Excluded,
    id: &str,
) -> Result<(SourceId, String), UserError> {
    let source = parse_id(id).ok_or_else(gone)?;
    let found = candidates
        .iter()
        .find(|c| c.id == source)
        .ok_or_else(gone)?;
    check_pickable(&source, excluded)?;
    Ok((source, found.title.clone()))
}

fn gone() -> UserError {
    UserError::new(
        "capture_not_found",
        "That window or screen is not available any more.",
        "Open the picker again and choose another.",
    )
}

/// A preview for one listed source. The id must be one the system lists right now, and
/// a blocked source gets no preview, so nothing is captured on the UI's say-so alone.
fn thumbnail_view(
    thumbnailer: &dyn Thumbnailer,
    candidates: &[Candidate],
    excluded: &Excluded,
    id: &str,
) -> Result<ThumbnailView, UserError> {
    let id = parse_id(id).ok_or_else(sp_capture::no_picture)?;
    if !candidates.iter().any(|c| c.id == id) {
        return Err(sp_capture::no_picture());
    }
    check_pickable(&id, excluded)?;
    let thumb = thumbnailer.thumbnail(&id, THUMB_WIDTH, THUMB_HEIGHT)?;
    Ok(ThumbnailView {
        data_url: format!("data:image/png;base64,{}", STANDARD.encode(&thumb.png)),
        width: thumb.width,
        height: thumb.height,
    })
}

/// The real Windows list of windows, with screens taken from the display crate.
pub(crate) fn real_provider() -> WindowsCaptureProvider {
    WindowsCaptureProvider::new(|| {
        WindowsDisplayProvider::new()
            .displays()
            .unwrap_or_default()
            .into_iter()
            .map(|display| Candidate {
                id: SourceId::Screen(display.id.0),
                title: display.name,
                app: None,
                width: display.width,
                height: display.height,
            })
            .collect()
    })
}

/// What must never be captured right now: the screen the audience sees and every
/// window of this app (CAP-3).
fn excluded_now(app: &AppHandle) -> Excluded {
    let mut excluded = Excluded::new();
    if let Some(screen) = output::output_screen(app) {
        excluded.add(SourceId::Screen(screen.0));
    }
    for window in app.webview_windows().values() {
        if let Ok(handle) = window.hwnd() {
            excluded.add(SourceId::Window(handle.0 as usize as u64));
        }
    }
    excluded
}

/// Starts live pictures of a window or screen for the output (CAP-2). It checks again
/// that the thing is not the audience screen or one of our own windows (CAP-3), so a
/// screen added earlier and later chosen as the output can never mirror itself.
pub struct CaptureLiveSource {
    app: AppHandle,
}

impl CaptureLiveSource {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

/// Keeps a capture running; dropping it stops the capture.
struct RunningStream(Option<StreamHandle>);

impl LiveStream for RunningStream {}

impl Drop for RunningStream {
    fn drop(&mut self) {
        drop(self.0.take());
    }
}

impl LiveSource for CaptureLiveSource {
    fn start(&self, source: &str, sink: FrameSink) -> Result<Box<dyn LiveStream>, UserError> {
        let id = parse_id(source).ok_or_else(gone)?;
        check_pickable(&id, &excluded_now(&self.app))?;
        let handle = start_stream(
            &id,
            &|path| monitor_handle(&DisplayId(path.to_owned())),
            std::sync::Arc::new(move |width, height, bgra| {
                sink(LiveFrame {
                    width,
                    height,
                    bgra,
                });
            }),
        )?;
        Ok(Box::new(RunningStream(Some(handle))))
    }
}

/// Run slow Windows work off the async threads, turning a crash into a plain error.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, UserError> + Send + 'static,
) -> Result<T, ErrorView> {
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(result) => result.map_err(ErrorView::from),
        Err(_) => Err(UserError::new(
            "capture_failed",
            "SimplyProject could not look at your windows.",
            "Try again in a moment.",
        )
        .into()),
    }
}

/// Every screen and open window for the picker (CAP-1).
#[tauri::command]
pub async fn capture_sources(app: AppHandle) -> Result<SourcesView, ErrorView> {
    blocking(move || {
        let candidates = real_provider().candidates()?;
        Ok(sources_view(&candidates, &excluded_now(&app)))
    })
    .await
}

/// A small preview of one listed screen or window (CAP-1).
#[tauri::command]
pub async fn capture_thumbnail(app: AppHandle, id: String) -> Result<ThumbnailView, ErrorView> {
    blocking(move || {
        let candidates = real_provider().candidates()?;
        let thumbnailer =
            WindowsThumbnailer::new(|path| monitor_handle(&DisplayId(path.to_owned())));
        thumbnail_view(&thumbnailer, &candidates, &excluded_now(&app), &id)
    })
    .await
}

/// Add the chosen window or screen to the show list (CAP-1). Everything is re-checked
/// here; the UI's id is only a request.
#[tauri::command]
pub async fn capture_add(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AddResult, ErrorView> {
    let picked = {
        let app = app.clone();
        blocking(move || {
            let candidates = real_provider().candidates()?;
            pick_capture(&candidates, &excluded_now(&app), &id)
        })
        .await?
    };
    let view = {
        let mut list = state.list();
        list.add_capture(picked.0, picked.1)?;
        list.refresh_captures(&real_provider());
        list.view()
    };
    output::refresh(&app);
    Ok(AddResult {
        view,
        errors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use sp_capture::fake::FakeThumbnailer;

    use super::*;

    fn candidate(id: SourceId, title: &str) -> Candidate {
        Candidate {
            id,
            title: title.to_owned(),
            app: Some("App".to_owned()),
            width: 1920,
            height: 1080,
        }
    }

    fn world() -> (Vec<Candidate>, Excluded) {
        let candidates = vec![
            candidate(SourceId::Screen("main".to_owned()), "Main screen"),
            candidate(SourceId::Screen("projector".to_owned()), "Projector"),
            candidate(SourceId::Window(10), "Slides"),
            candidate(SourceId::Window(11), "SimplyProject"),
        ];
        let mut excluded = Excluded::new();
        excluded.add(SourceId::Screen("projector".to_owned()));
        excluded.add(SourceId::Window(11));
        (candidates, excluded)
    }

    #[test]
    fn cap_1_ids_round_trip_and_odd_ids_are_refused() {
        for id in [
            SourceId::Screen("\\\\?\\DISPLAY#A".to_owned()),
            SourceId::Window(42),
        ] {
            assert_eq!(parse_id(&id_text(&id)), Some(id));
        }
        for bad in [
            "",
            "screen:",
            "window:",
            "window:-1",
            "window:x",
            "file:C:/x",
            "Window:1",
        ] {
            assert_eq!(parse_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn cap_1_a_chosen_window_is_checked_again_before_it_is_added() {
        let (candidates, excluded) = world();
        let ok = pick_capture(&candidates, &excluded, "window:10");
        assert_eq!(ok, Ok((SourceId::Window(10), "Slides".to_owned())));
        for (id, code) in [
            ("window:11", "capture_own_window"),
            ("screen:projector", "capture_output_screen"),
            ("window:99", "capture_not_found"),
            ("junk", "capture_not_found"),
        ] {
            assert_eq!(
                pick_capture(&candidates, &excluded, id)
                    .err()
                    .map(|e| e.code),
                Some(code),
                "{id}"
            );
        }
    }

    #[test]
    fn cap_1_cap_3_the_picker_lists_groups_and_marks_the_blocked_ones() {
        let (candidates, excluded) = world();
        let view = sources_view(&candidates, &excluded);
        assert_eq!(view.screens.len(), 2);
        assert_eq!(view.windows.len(), 2);
        let blocked: Vec<_> = view
            .screens
            .iter()
            .chain(&view.windows)
            .filter(|s| s.blocked.is_some())
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(blocked, ["Projector", "SimplyProject"]);
        let codes: Vec<_> = view
            .screens
            .iter()
            .chain(&view.windows)
            .filter_map(|s| s.blocked.as_ref().map(|b| b.code))
            .collect();
        assert_eq!(codes, ["capture_output_screen", "capture_own_window"]);
    }

    #[test]
    fn cap_1_a_listed_source_gets_a_png_data_url_preview() {
        let (candidates, excluded) = world();
        let fake = FakeThumbnailer::new(vec![SourceId::Window(10)]);
        let thumb = thumbnail_view(&fake, &candidates, &excluded, "window:10");
        assert!(thumb.is_ok(), "{thumb:?}");
        if let Ok(thumb) = thumb {
            assert!(thumb.data_url.starts_with("data:image/png;base64,"));
        }
    }

    #[test]
    fn cap_3_a_blocked_source_never_gets_a_preview() {
        let (candidates, excluded) = world();
        let fake = FakeThumbnailer::new(vec![
            SourceId::Window(11),
            SourceId::Screen("projector".to_owned()),
        ]);
        for id in ["window:11", "screen:projector"] {
            let result = thumbnail_view(&fake, &candidates, &excluded, id);
            assert!(result.is_err(), "{id} must be blocked");
        }
    }

    #[test]
    fn cap_1_an_id_the_system_does_not_list_is_refused_even_if_well_formed() {
        let (candidates, excluded) = world();
        let fake = FakeThumbnailer::new(vec![SourceId::Window(99)]);
        let result = thumbnail_view(&fake, &candidates, &excluded, "window:99");
        assert_eq!(result.err().map(|e| e.code), Some("thumbnail_unavailable"));
        let result = thumbnail_view(&fake, &candidates, &excluded, "../../etc");
        assert_eq!(result.err().map(|e| e.code), Some("thumbnail_unavailable"));
    }
}

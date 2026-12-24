//! The real Windows [`CaptureProvider`] (PRD CAP-1, CAP-4).
//!
//! This is the only place in the crate with `unsafe`. Each block is one Windows call
//! with a `SAFETY:` note. What comes back is copied into plain values and checked, so a
//! strange window becomes a skipped entry, never a crash (AGENTS.md section 4.2).

use std::ffi::c_void;
use std::mem::size_of;

use sp_core::UserError;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WINDOWPLACEMENT, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::convert::{
    app_name_from_path, from_wide, is_pickable_window, size_from_edges, WindowFacts,
};
use crate::provider::CaptureProvider;
use crate::source::{Candidate, SourceId, SourceStatus};

/// Longest window title we read. Longer ones are cut, never overflowed.
const MAX_TITLE: usize = 512;

/// Where the screens come from. The app passes in the display list so this crate does
/// not need to know about displays.
type ScreenSource = Box<dyn Fn() -> Vec<Candidate> + Send + Sync>;

/// Lists real windows and, through `screens`, real screens.
pub struct WindowsCaptureProvider {
    screens: ScreenSource,
}

impl WindowsCaptureProvider {
    /// A provider that adds `screens()` to the windows it finds.
    pub fn new(screens: impl Fn() -> Vec<Candidate> + Send + Sync + 'static) -> Self {
        Self {
            screens: Box::new(screens),
        }
    }
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut c_void)
}

/// Callback for `EnumWindows`: collects each top-level window handle.
///
/// # Safety
/// Windows calls this with `data` set to the pointer we passed in `top_level_windows()`.
unsafe extern "system" fn collect_window(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the address of the `Vec<isize>` owned by `top_level_windows()`,
    // which outlives the enumeration and is not touched by anything else meanwhile.
    let list = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    list.push(window.0 as isize);
    BOOL(1)
}

fn top_level_windows() -> Result<Vec<isize>, UserError> {
    let mut list: Vec<isize> = Vec::new();
    // SAFETY: the callback only writes to `list`, which lives until this call returns.
    let result = unsafe {
        EnumWindows(
            Some(collect_window),
            LPARAM(std::ptr::addr_of_mut!(list) as isize),
        )
    };
    result.map(|()| list).map_err(|_| {
        UserError::new(
            "windows_unreadable",
            "SimplyProject could not read your open windows.",
            "Try again in a moment.",
        )
    })
}

fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: the pointer is to a local u32 and the size passed is exactly its size.
    let got = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            std::ptr::addr_of_mut!(cloaked).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    got.is_ok() && cloaked != 0
}

fn facts(window: HWND) -> WindowFacts {
    // SAFETY: plain queries on a handle; an invalid handle returns false or 0.
    let (visible, owner, style) = unsafe {
        (
            IsWindowVisible(window).as_bool(),
            GetWindow(window, GW_OWNER),
            GetWindowLongPtrW(window, GWL_EXSTYLE),
        )
    };
    let style = u32::try_from(style & 0xFFFF_FFFF).unwrap_or(0);
    WindowFacts {
        visible,
        cloaked: is_cloaked(window),
        has_owner: owner.is_ok_and(|o| !o.0.is_null()),
        tool_window: style & WS_EX_TOOLWINDOW.0 != 0,
        app_window: style & WS_EX_APPWINDOW.0 != 0,
    }
}

fn title(window: HWND) -> String {
    // SAFETY: plain query on a handle.
    let length = unsafe { GetWindowTextLengthW(window) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![
        0u16;
        usize::try_from(length)
            .unwrap_or(0)
            .saturating_add(1)
            .min(MAX_TITLE)
    ];
    // SAFETY: `buffer` is a valid, writable slice; Windows writes at most its length.
    let written = unsafe { GetWindowTextW(window, &mut buffer) };
    buffer.truncate(usize::try_from(written).unwrap_or(0));
    from_wide(&buffer)
}

fn app_name(window: HWND) -> Option<String> {
    let mut process_id = 0u32;
    // SAFETY: the pointer is to a local u32 that outlives the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    if process_id == 0 {
        return None;
    }
    // SAFETY: a limited-rights query; failure (a protected program) gives an error.
    let process =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = u32::try_from(buffer.len()).unwrap_or(0);
    // SAFETY: `buffer` is writable for `length` units, and `length` is updated to the
    // number written. The handle is valid until we close it just below.
    let result = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    // SAFETY: `process` came from OpenProcess above and is closed exactly once.
    let _ = unsafe { CloseHandle(process) };
    result.ok()?;
    let written = usize::try_from(length).unwrap_or(0);
    app_name_from_path(&from_wide(buffer.get(..written)?))
}

/// The size a minimised window will have when restored, from its saved placement.
fn restored_size(window: HWND) -> Option<(u32, u32)> {
    let mut placement = WINDOWPLACEMENT {
        length: u32::try_from(size_of::<WINDOWPLACEMENT>()).ok()?,
        ..WINDOWPLACEMENT::default()
    };
    // SAFETY: the pointer is to a local WINDOWPLACEMENT with its length set.
    unsafe { GetWindowPlacement(window, &mut placement) }.ok()?;
    let rect = placement.rcNormalPosition;
    Some((
        size_from_edges(rect.left, rect.right),
        size_from_edges(rect.top, rect.bottom),
    ))
}

/// The visible size of a window, without its shadow, in pixels. A minimised window
/// reports a tiny icon size, so it uses the size it will have when restored.
fn size(window: HWND) -> (u32, u32) {
    // SAFETY: plain query on a handle.
    if unsafe { IsIconic(window) }.as_bool() {
        if let Some(restored) = restored_size(window) {
            return restored;
        }
    }
    let mut rect = RECT::default();
    // SAFETY: the pointer is to a local RECT and the size passed is exactly its size.
    let framed = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::addr_of_mut!(rect).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    // SAFETY: the pointer is to a local RECT.
    if !framed && unsafe { GetWindowRect(window, &mut rect) }.is_err() {
        return (0, 0);
    }
    (
        size_from_edges(rect.left, rect.right),
        size_from_edges(rect.top, rect.bottom),
    )
}

impl CaptureProvider for WindowsCaptureProvider {
    fn candidates(&self) -> Result<Vec<Candidate>, UserError> {
        let mut found = (self.screens)();
        for raw in top_level_windows()? {
            let window = handle(raw);
            if !is_pickable_window(&facts(window)) {
                continue;
            }
            let (width, height) = size(window);
            let Ok(id) = u64::try_from(raw) else { continue };
            found.push(Candidate {
                id: SourceId::Window(id),
                title: title(window),
                app: app_name(window),
                width,
                height,
            });
        }
        Ok(found)
    }

    fn status(&self, id: &SourceId) -> SourceStatus {
        match id {
            SourceId::Screen(_) => {
                if (self.screens)().iter().any(|s| &s.id == id) {
                    SourceStatus::Live
                } else {
                    SourceStatus::Gone
                }
            }
            SourceId::Window(raw) => {
                let Ok(raw) = isize::try_from(*raw) else {
                    return SourceStatus::Gone;
                };
                let window = handle(raw);
                // SAFETY: plain queries on a handle; an invalid handle returns false.
                let (exists, minimised) =
                    unsafe { (IsWindow(Some(window)).as_bool(), IsIconic(window).as_bool()) };
                match (exists, minimised) {
                    (false, _) => SourceStatus::Gone,
                    (true, true) => SourceStatus::Minimised,
                    (true, false) => SourceStatus::Live,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_1_listing_windows_on_this_pc_works_and_has_sane_entries() {
        let provider = WindowsCaptureProvider::new(Vec::new);
        let found = provider.candidates();
        assert!(found.is_ok(), "listing windows failed: {found:?}");
        for candidate in found.unwrap_or_default() {
            assert!(matches!(candidate.id, SourceId::Window(_)));
        }
    }

    #[test]
    fn cap_4_a_window_that_does_not_exist_is_gone() {
        let provider = WindowsCaptureProvider::new(Vec::new);
        assert_eq!(
            provider.status(&SourceId::Window(0x7FFF_FFF0)),
            SourceStatus::Gone
        );
    }

    #[test]
    fn cap_4_a_screen_the_list_no_longer_has_is_gone() {
        let screen = Candidate {
            id: SourceId::Screen("a".to_owned()),
            title: "Screen".to_owned(),
            app: None,
            width: 1920,
            height: 1080,
        };
        let there = screen.clone();
        let provider = WindowsCaptureProvider::new(move || vec![there.clone()]);
        assert_eq!(provider.status(&screen.id), SourceStatus::Live);
        assert_eq!(
            provider.status(&SourceId::Screen("b".to_owned())),
            SourceStatus::Gone
        );
    }
}

//! The real Windows [`DisplayProvider`] (PRD OUT-1, OUT-2, OUT-5).
//!
//! This is the only place in the crate with `unsafe`. Each block is one Windows call
//! with a `SAFETY:` note. Everything the calls return is copied into plain values and
//! checked, so a strange answer from a driver becomes an error or a skipped screen,
//! never a crash (AGENTS.md section 4.2).

use std::ffi::c_void;
use std::mem::size_of;

use sp_core::UserError;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Devices::Display::{SetDisplayConfig, SDC_APPLY, SDC_TOPOLOGY_EXTEND};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, DISPLAY_DEVICEW,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNORMAL,
    WDA_EXCLUDEFROMCAPTURE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::arrange::{extend_result, DisplayArranger};
use crate::convert::{friendly_name, from_wide, scale_percent, size_from_edges};
use crate::display::{Display, DisplayId};
use crate::provider::DisplayProvider;

/// `MONITORINFOF_PRIMARY` from the Windows headers.
const MONITORINFOF_PRIMARY: u32 = 1;

/// `EDD_GET_DEVICE_INTERFACE_NAME` from the Windows headers: ask for the stable device path.
const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;

/// Asks Windows which displays are connected.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsDisplayProvider {
    /// The control window's handle, as a number, so we can tell which screen it is on.
    control_window: Option<isize>,
}

impl WindowsDisplayProvider {
    /// A provider that does not yet know where the control window is.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Tell the provider which window is the control window (its `HWND` as a number).
    #[must_use]
    pub fn with_control_window(mut self, hwnd: isize) -> Self {
        self.control_window = Some(hwnd);
        self
    }
}

fn unreadable() -> UserError {
    UserError::new(
        "displays_unreadable",
        "SimplyProject could not read your screens.",
        "Check that your projector cable is connected, then press Refresh.",
    )
}

/// Callback for `EnumDisplayMonitors`: collects each monitor handle.
///
/// # Safety
/// Windows calls this with `data` set to the pointer we passed in `monitors()`.
unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the address of the `Vec<isize>` owned by `monitors()`, which
    // outlives the enumeration and is not touched by anything else meanwhile.
    let list = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    list.push(monitor.0 as isize);
    BOOL(1)
}

fn monitors() -> Result<Vec<isize>, UserError> {
    let mut list: Vec<isize> = Vec::new();
    // SAFETY: the callback only writes to `list`, which lives until this call returns.
    let ok = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(std::ptr::addr_of_mut!(list) as isize),
        )
    };
    if ok.as_bool() {
        Ok(list)
    } else {
        Err(unreadable())
    }
}

fn describe(handle: isize) -> Option<Display> {
    let monitor = HMONITOR(handle as *mut c_void);

    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = u32::try_from(size_of::<MONITORINFOEXW>()).ok()?;
    // SAFETY: `info` is a properly sized MONITORINFOEXW with `cbSize` set, and the
    // pointer is valid for the call. MONITORINFOEXW starts with a MONITORINFO.
    let got =
        unsafe { GetMonitorInfoW(monitor, std::ptr::addr_of_mut!(info).cast::<MONITORINFO>()) };
    if !got.as_bool() {
        return None;
    }
    let rect = info.monitorInfo.rcMonitor;
    let is_primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
    let gdi_name = from_wide(&info.szDevice);

    // The device interface path is the stable identity (it differs between two
    // identical monitors and survives replugging). Fall back to the GDI name.
    let mut device = DISPLAY_DEVICEW {
        cb: u32::try_from(size_of::<DISPLAY_DEVICEW>()).ok()?,
        ..Default::default()
    };
    let wide_name: Vec<u16> = gdi_name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide_name` is zero-terminated and `device` has `cb` set; both outlive
    // the call.
    let found = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(wide_name.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
    };
    let (path, label) = if found.as_bool() {
        (from_wide(&device.DeviceID), from_wide(&device.DeviceString))
    } else {
        (String::new(), String::new())
    };
    let id = if path.is_empty() { gdi_name } else { path };

    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    // SAFETY: both out-pointers are valid for the call. A failure leaves 0, which
    // `scale_percent` treats as 100%.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };

    Some(Display {
        id: DisplayId(id),
        name: friendly_name(&label, is_primary),
        width: size_from_edges(rect.left, rect.right),
        height: size_from_edges(rect.top, rect.bottom),
        scale_percent: scale_percent(dpi_x),
        x: rect.left,
        y: rect.top,
        is_primary,
    })
}

impl DisplayProvider for WindowsDisplayProvider {
    fn displays(&self) -> Result<Vec<Display>, UserError> {
        // A screen that cannot be described is skipped, not fatal.
        Ok(monitors()?.into_iter().filter_map(describe).collect())
    }

    fn control_window_display(&self) -> Option<DisplayId> {
        let hwnd = self.control_window?;
        // SAFETY: MonitorFromWindow accepts any handle value; a stale or invalid one
        // simply returns a null monitor with MONITOR_DEFAULTTONULL.
        let monitor =
            unsafe { MonitorFromWindow(HWND(hwnd as *mut c_void), MONITOR_DEFAULTTONULL) };
        if monitor.0.is_null() {
            return None;
        }
        describe(monitor.0 as isize).map(|display| display.id)
    }
}

impl DisplayArranger for WindowsDisplayProvider {
    fn extend_screens(&self) -> Result<(), UserError> {
        // SAFETY: with no path or mode arrays, a topology flag asks Windows to apply
        // its saved "Extend" layout. No memory of ours is read or written.
        let code = unsafe { SetDisplayConfig(None, None, SDC_TOPOLOGY_EXTEND | SDC_APPLY) };
        extend_result(code)
    }

    fn open_display_settings(&self) -> Result<(), UserError> {
        // SAFETY: every string is a fixed, zero-terminated constant. Nothing from the
        // user or the UI reaches this call.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("ms-settings:display"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW reports success as a value above 32.
        if result.0 as isize > 32 {
            Ok(())
        } else {
            Err(UserError::new(
                "settings_unavailable",
                "Display settings could not be opened.",
                "Open Windows Settings, then System, then Display.",
            ))
        }
    }
}

/// The Windows handle of the screen with this id, as a number, if it is connected now.
/// Used to capture a picture of that screen. A screen that cannot be read is skipped.
#[must_use]
pub fn monitor_handle(id: &DisplayId) -> Option<isize> {
    monitors()
        .ok()?
        .into_iter()
        .find(|&handle| describe(handle).is_some_and(|display| &display.id == id))
}

/// Keep a window out of Alt+Tab and off the taskbar (OUT-4). A stale handle does nothing.
pub fn hide_from_window_switcher(hwnd: isize) {
    let window = HWND(hwnd as *mut c_void);
    // SAFETY: reading the style of an invalid handle returns 0 and changes nothing.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let tool = isize::try_from(WS_EX_TOOLWINDOW.0).unwrap_or(0);
    let app = isize::try_from(WS_EX_APPWINDOW.0).unwrap_or(0);
    // SAFETY: only changes style bits; an invalid handle makes the call fail harmlessly.
    let _ = unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, (style | tool) & !app) };
}

/// Make a window safe to use as the audience screen: out of Alt+Tab and the taskbar,
/// never taking keyboard focus, and invisible to screen capture so it can never show
/// itself inside itself (CAP-3, OUT-4). Returns true if capture exclusion took effect
/// (it needs Windows 10 version 2004 or later). A stale handle does nothing.
pub fn protect_output_window(hwnd: isize) -> bool {
    let window = HWND(hwnd as *mut c_void);
    // SAFETY: reading the style of an invalid handle returns 0 and changes nothing.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let add = isize::try_from(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0).unwrap_or(0);
    let app = isize::try_from(WS_EX_APPWINDOW.0).unwrap_or(0);
    // SAFETY: only changes style bits; an invalid handle makes the call fail harmlessly.
    let _ = unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, (style | add) & !app) };
    // SAFETY: a plain flag on a window handle; failure is reported as an error value.
    unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) }.is_ok()
}

/// Show a window and put it above every other always-on-top window, without taking
/// keyboard focus. A stale handle does nothing.
pub fn raise_output_window(hwnd: isize) {
    let window = HWND(hwnd as *mut c_void);
    // SAFETY: moves a window in the stacking order only; an invalid handle makes the call
    // fail harmlessly.
    let _ = unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    // These talk to the real machine, so they only check things that are true on any
    // Windows PC with at least one screen (CI runners have a virtual one).

    #[test]
    fn out_1_the_real_provider_answers_without_failing() {
        let provider = WindowsDisplayProvider::new();
        assert!(provider.displays().is_ok());
    }

    #[test]
    fn out_2_every_real_display_has_an_id_and_a_size_when_any_exist() {
        let displays = WindowsDisplayProvider::new().displays().unwrap_or_default();
        for display in &displays {
            assert!(!display.id.0.is_empty());
            assert!(display.scale_percent >= 100);
        }
        // At most one screen is the main one.
        assert!(displays.iter().filter(|d| d.is_primary).count() <= 1);
    }

    #[test]
    fn cap_3_protecting_a_bad_window_handle_is_harmless_and_reports_false() {
        assert!(!protect_output_window(0x1));
    }

    #[test]
    fn out_6_a_bad_window_handle_means_unknown_not_a_crash() {
        let provider = WindowsDisplayProvider::new().with_control_window(0x1);
        assert_eq!(provider.control_window_display(), None);
    }

    #[test]
    fn out_6_without_a_control_window_the_screen_is_unknown() {
        assert_eq!(WindowsDisplayProvider::new().control_window_display(), None);
    }
}

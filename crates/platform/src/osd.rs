//! Windows' own volume/brightness bar (drawn by Explorer).
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, GetWindowRect, IsWindowVisible, ShowWindowAsync, GWL_EXSTYLE, SW_HIDE,
    WS_EX_NOACTIVATE,
};

/// Is `hwnd` the bar, on screen right now?
pub fn is_level_bar(hwnd: isize) -> bool {
    let h = HWND(hwnd as *mut _);
    unsafe {
        if hwnd == 0 || !IsWindowVisible(h).as_bool() {
            return false;
        }
        let mut r = RECT::default();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(h, &mut r).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        azr_core::hud::flyout::is_level_bar(
            &crate::wins::enumerate::class_of_window(hwnd),
            GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0,
            (r.right - r.left, r.bottom - r.top),
            (m.right - m.left, m.bottom - m.top),
        )
    }
}

/// Explorer shows it again by itself at the next level change.
pub fn hide(hwnd: isize) {
    unsafe {
        let _ = ShowWindowAsync(HWND(hwnd as *mut _), SW_HIDE);
    }
}

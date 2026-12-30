//! Notification windows that apps draw themselves.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::*;

type Ltrb = azr_core::winrect::Rect;

fn ltrb(r: RECT) -> Ltrb {
    (r.left, r.top, r.right, r.bottom)
}

/// Whether it may be one: always on top and without a taskbar button. Costs next
/// to nothing: asked for every window that moves.
pub fn may_be_one(hwnd: isize) -> bool {
    let ex = unsafe { GetWindowLongW(HWND(hwnd as *mut _), GWL_EXSTYLE) } as u32;
    ex & WS_EX_TOPMOST.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0
}

/// The window and the work area of its monitor, in screen coordinates.
pub fn place(hwnd: isize) -> Option<(Ltrb, Ltrb)> {
    let h = HWND(hwnd as *mut _);
    let mut win = RECT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetWindowRect(h, &mut win).ok()?;
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info)
            .as_bool()
            .then(|| (ltrb(win), ltrb(info.rcWork)))
    }
}

/// Without waiting for the app, its focus or its size.
pub fn move_to(hwnd: isize, (x, y): (i32, i32)) {
    unsafe {
        let _ = SetWindowPos(
            HWND(hwnd as *mut _),
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

//! Diagnostic: logs once when another process's window is pushed mostly off
//! the screen sideways (rule: `azr_core::winrect::pushed_off_screen`).
//! One `EnumWindows` per call; called about once per second.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use azr_core::winrect::{pushed_off_screen, Rect};
use azr_platform::wins::{enumerate, park};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, IsIconic, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

const EVERY: u32 = 8; // timer is ~120 ms
thread_local! {
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static LAST: RefCell<HashMap<isize, Rect>> = RefCell::new(HashMap::new());
}

pub fn poll() {
    let t = TICKS.get().wrapping_add(1);
    TICKS.set(t);
    if t % EVERY != 0 {
        return;
    }
    if crate::fullscreen::gamemode::active() {
        LAST.with(|l| l.borrow_mut().clear());
        return;
    }
    let screen = unsafe {
        let (x, y) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        (
            x,
            y,
            x + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            y + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let mut now = HashMap::new();
    for w in enumerate::list(std::process::id()) {
        let h = HWND(w.hwnd as *mut _);
        let mut r = RECT::default();
        let ok = unsafe {
            !IsIconic(h).as_bool() && !park::is_parked(w.hwnd) && GetWindowRect(h, &mut r).is_ok()
        };
        if !ok {
            continue;
        }
        let cur = (r.left, r.top, r.right, r.bottom);
        let old = LAST.with(|l| l.borrow().get(&w.hwnd).copied());
        if let Some(old) = old {
            if pushed_off_screen(old, cur, screen) {
                let exe = w.path.rsplit(['\\', '/']).next().unwrap_or("?");
                azr_platform::log::line("winmove", &format!("{exe} old={old:?} new={cur:?}"));
            }
        }
        now.insert(w.hwnd, cur);
    }
    LAST.with(|l| *l.borrow_mut() = now);
}

//! Diagnostic: logs once when another process's window is pushed mostly off
//! the screen sideways (rule: `azr_core::winrect::pushed_off_screen`).
//! One `EnumWindows` per call; called about once per second.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use azr_core::winrect::{pushed_off_screen, rescue_rect, should_rescue_offscreen, Rect};
use azr_platform::wins::{enumerate, park};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowPlacement, GetWindowRect, IsIconic, SetWindowPos,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE,
    SWP_NOZORDER, WINDOWPLACEMENT,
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
                let show_cmd = unsafe {
                    let mut wp = WINDOWPLACEMENT {
                        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                        ..Default::default()
                    };
                    GetWindowPlacement(h, &mut wp).ok().map(|_| wp.showCmd)
                };
                azr_platform::log::line(
                    "winmove",
                    &format!(
                        "{exe} old={old:?} new={cur:?} hwnd={} showCmd={show_cmd:?}",
                        w.hwnd
                    ),
                );
                rescue(h, w.hwnd, exe, cur);
            }
        }
        now.insert(w.hwnd, cur);
    }
    LAST.with(|l| *l.borrow_mut() = now);
}

/// Puts a window that was just thrown off the screen edge back in view
/// (centred in the work area of the nearest monitor), unless the user is
/// dragging it, Azr parked/minimized it, or a game is running.
fn rescue(h: HWND, hwnd: isize, exe: &str, cur: Rect) {
    let mouse_down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
    let parked = park::is_parked(hwnd);
    let minimized = unsafe { IsIconic(h).as_bool() };
    let game = crate::fullscreen::gamemode::active();
    if !should_rescue_offscreen(true, mouse_down, parked, minimized, game) {
        return;
    }
    let Some(work) = park::work_area_of(cur) else {
        return;
    };
    let to = rescue_rect(cur, work);
    let moved = unsafe {
        SetWindowPos(
            h,
            None,
            to.0,
            to.1,
            to.2 - to.0,
            to.3 - to.1,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok()
    };
    if moved {
        azr_platform::log::line("winmove", &format!("{exe} rescued to {to:?}"));
    }
}

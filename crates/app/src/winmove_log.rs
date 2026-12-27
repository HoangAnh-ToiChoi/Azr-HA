//! Diagnostic: logs once when another process's window is pushed mostly off
//! the screen sideways (rule: `azr_core::winrect::pushed_off_screen`).
//! One `EnumWindows` per call; called about once per second.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use azr_core::winrect::{
    mostly_inside, opened_out_of_reach, pushed_off_screen, rescue_rect, should_rescue_offscreen,
    Rect,
};
use azr_platform::wins::{enumerate, park, tracker};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetSystemMetrics, GetWindowPlacement, GetWindowRect, IsIconic, SetWindowPos,
    GA_ROOT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, WINDOWPLACEMENT,
};

const EVERY: u32 = 8; // timer is ~120 ms
/// A window on Azr's parking spot that Stage has no record of may still be on
/// its way there: wait this many polls before calling it lost.
const LOST_POLLS: u32 = 4;
thread_local! {
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static LAST: RefCell<HashMap<isize, Rect>> = RefCell::new(HashMap::new());
    /// Consecutive polls a pushed window has stayed off-screen.
    static OFF: RefCell<HashMap<isize, u32>> = RefCell::new(HashMap::new());
}

pub fn poll() {
    let t = TICKS.get().wrapping_add(1);
    TICKS.set(t);
    if t % EVERY != 0 {
        return;
    }
    if crate::fullscreen::gamemode::active() {
        LAST.with(|l| l.borrow_mut().clear());
        OFF.with(|o| o.borrow_mut().clear());
        return;
    }
    let screen = virtual_screen();
    let mut now = HashMap::new();
    let mut off_now = HashMap::new();
    for w in enumerate::list_unnamed(std::process::id()) {
        let h = HWND(w.hwnd as *mut _);
        let mut r = RECT::default();
        let ok = unsafe { !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok() };
        let on_spot = park::is_parked(w.hwnd);
        if !ok || (on_spot && crate::stage::holds_window(w.hwnd)) {
            continue;
        }
        let cur = (r.left, r.top, r.right, r.bottom);
        let old = LAST.with(|l| l.borrow().get(&w.hwnd).copied());
        let exe = w.path.rsplit(['\\', '/']).next().unwrap_or("?");
        if let Some(old) = old {
            if pushed_off_screen(old, cur, screen) {
                let show_cmd = unsafe {
                    let mut wp = WINDOWPLACEMENT {
                        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                        ..Default::default()
                    };
                    GetWindowPlacement(h, &mut wp).ok().map(|_| wp.showCmd)
                };
                if !on_spot {
                    azr_platform::log::line(
                        "winmove",
                        &format!(
                            "{exe} old={old:?} new={cur:?} hwnd={} showCmd={show_cmd:?}",
                            w.hwnd
                        ),
                    );
                }
                off_now.insert(w.hwnd, 0u32);
            }
        } else if opened_out_of_reach(cur, screen)
            && tracker::ms_since_user_move(w.hwnd).is_none()
            && !crate::stage::holds_window(w.hwnd)
        {
            // First seen already off screen, and `on_window_event` missed it.
            azr_platform::log::line(
                "winmove",
                &format!("{exe} opened off screen at {cur:?} hwnd={}", w.hwnd),
            );
            off_now.insert(w.hwnd, 0u32);
        }
        // Count polls a pushed window stays off-screen; forget it once back.
        let prev = OFF.with(|o| o.borrow().get(&w.hwnd).copied());
        if let Some(n) = prev.or(off_now.get(&w.hwnd).copied()) {
            if mostly_inside(cur, screen) {
                off_now.remove(&w.hwnd);
            } else {
                let n = n + 1;
                if rescue(h, w.hwnd, exe, cur, n) {
                    off_now.remove(&w.hwnd);
                } else {
                    off_now.insert(w.hwnd, n);
                }
            }
        }
        now.insert(w.hwnd, cur);
    }
    LAST.with(|l| *l.borrow_mut() = now);
    OFF.with(|o| *o.borrow_mut() = off_now);
}

/// Puts a window that was just thrown off the screen edge back in view
/// (centred in the work area of the nearest monitor), unless the user is
/// dragging it, Azr parked/minimized it, or a game is running.
fn rescue(h: HWND, hwnd: isize, exe: &str, cur: Rect, polls_off: u32) -> bool {
    let mouse_down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
    let parked = crate::stage::holds_window(hwnd);
    if park::is_parked(hwnd) && polls_off < LOST_POLLS {
        return false;
    }
    let minimized = unsafe { IsIconic(h).as_bool() };
    let game = crate::fullscreen::gamemode::active();
    if !tracker::rescue_candidate(hwnd) {
        return true; // never rescued: stop counting
    }
    let since = tracker::ms_since_user_move(hwnd);
    if !should_rescue_offscreen(true, mouse_down, parked, minimized, game, since, polls_off) {
        return false;
    }
    put_back(h, exe, cur)
}

/// A window just appeared. Chrome, Word and others reopen where they were last
/// seen, which is the parking corner when they closed while queued: bring such
/// a window into view at once instead of leaving a strip nobody can drag.
pub fn on_window_event(event: u32, hwnd: isize) {
    let h = HWND(hwnd as *mut _);
    if event != tracker::EV_SHOW {
        return;
    }
    let mut r = RECT::default();
    let top_level = unsafe { GetAncestor(h, GA_ROOT) == h && !IsIconic(h).as_bool() };
    if !top_level || unsafe { GetWindowRect(h, &mut r) }.is_err() {
        return;
    }
    let cur = (r.left, r.top, r.right, r.bottom);
    // The mouse is down while a tab is torn off: that window follows the hand.
    if !opened_out_of_reach(cur, virtual_screen())
        || !tracker::rescue_candidate(hwnd)
        || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0
        || tracker::ms_since_user_move(hwnd).is_some()
        || crate::fullscreen::gamemode::active()
        || crate::stage::holds_window(hwnd)
        // Exactly on the parking spot: Stage may be putting it there right now,
        // `poll` decides.
        || park::is_parked(hwnd)
    {
        return;
    }
    let exe = enumerate::list_unnamed(std::process::id())
        .into_iter()
        .find(|w| w.hwnd == hwnd)
        .and_then(|w| Some(w.path.rsplit(['\\', '/']).next()?.to_owned()))
        .unwrap_or_else(|| "?".into());
    azr_platform::log::line(
        "winmove",
        &format!("{exe} opened off screen at {cur:?} hwnd={hwnd}"),
    );
    put_back(h, &exe, cur);
}

fn virtual_screen() -> Rect {
    unsafe {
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
    }
}

fn put_back(h: HWND, exe: &str, cur: Rect) -> bool {
    let Some(work) = park::work_area_of(cur) else {
        return false;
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
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
        .is_ok()
    };
    if moved {
        azr_platform::log::line("winmove", &format!("{exe} rescued to {to:?}"));
    }
    moved
}

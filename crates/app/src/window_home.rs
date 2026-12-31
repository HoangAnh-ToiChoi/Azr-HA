//! Puts windows back after a game squeezed them: LoL at 1680x1050 on a
//! 2560x1440 screen makes Windows shrink every window into the small mode and
//! push it to the top-left, and nothing grows them back. While the screen is
//! at its real size Azr remembers where windows are; once it is back at that
//! size after a smaller mode, the squeezed ones go back (rule:
//! `azr_core::winrect::squeezed_back`). Driven by the fullscreen poll (120 ms).

use std::cell::{Cell, RefCell};

use azr_core::stage::remember_places;
use azr_core::window_homes::{Left, Waiting};
use azr_core::winrect::{squeezed_back, Rect};
use azr_platform::log;
use azr_platform::wins::{enumerate, park};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, IsIconic, IsZoomed, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER,
};

/// Remember places every ~3 s (25 polls) while nothing is going on.
const SNAPSHOT_EVERY: u32 = 25;
/// Wait ~1 s at the real size before putting windows back: Windows finishes
/// its own moves first.
const SETTLE_POLLS: u32 = 8;

thread_local! {
    static REAL: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static SAVED: RefCell<Vec<(isize, Rect)>> = const { RefCell::new(Vec::new()) };
    static SQUEEZED: Cell<bool> = const { Cell::new(false) };
    /// The game's smaller mode (biggest seen while squeezed).
    static SMALL: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
}

fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// Plain (not minimized, not maximized, not parked by Stage) windows and
/// where they are. A parked window sits off screen on purpose: remembering
/// that spot would later pull it off screen again (Claude after a match).
pub(crate) fn places() -> Vec<(isize, Rect)> {
    enumerate::list_unnamed(std::process::id())
        .into_iter()
        .filter_map(|w| unsafe {
            let h = HWND(w.hwnd as *mut _);
            if IsIconic(h).as_bool() || IsZoomed(h).as_bool() || park::is_parked(w.hwnd) {
                return None;
            }
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).ok()?;
            Some((w.hwnd, (r.left, r.top, r.right, r.bottom)))
        })
        .collect()
}

fn put(windows: &[(isize, Rect)], why: &str) {
    for (hwnd, r) in windows {
        unsafe {
            let _ = SetWindowPos(
                HWND(*hwnd as *mut _),
                None,
                r.0,
                r.1,
                r.2 - r.0,
                r.3 - r.1,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
    if !windows.is_empty() {
        log::line("windows", &format!("put back {} {why}", windows.len()));
    }
}

/// Azr closes for a game: the places outlive it.
pub fn leave() {
    let (now, real) = (screen(), REAL.get());
    keep(&Left {
        real,
        small: if now == real { SMALL.get() } else { now },
        homes: SAVED.with_borrow(Clone::clone),
    });
}

/// For the Azr opened next: `small` when the windows are still squeezed.
pub fn hand_over(waiting: &Waiting, left: &Left) {
    keep(&Left {
        small: waiting.still_squeezed(),
        ..left.clone()
    });
}

fn keep(left: &Left) {
    if let Err(e) = std::fs::write(crate::paths::window_homes(), left.to_text()) {
        log::line("windows", &format!("places not kept: {e}"));
    }
}

pub fn left() -> Option<Left> {
    Left::from_text(&std::fs::read_to_string(crate::paths::window_homes()).ok()?)
}

/// Opened again after the game. Still squeezed when nobody put them back yet:
/// `poll` does it as after any game.
pub fn take_back() {
    let Some(left) = left() else { return };
    let _ = std::fs::remove_file(crate::paths::window_homes());
    REAL.set(left.real);
    SAVED.set(left.homes);
    SQUEEZED.set(left.small != (0, 0));
    SMALL.set(left.small);
}

/// One look of the process that waits.
pub fn while_waiting(waiting: &mut Waiting, left: &mut Left, game_in_front: bool) {
    let settled = waiting.still_squeezed() == (0, 0);
    let back = waiting.put_back(left, screen(), game_in_front, places);
    put(&back, "squeezed, Azr closed");
    // On the desktop during the match: what the user moves now stays there
    // after the next visit to the game.
    if settled && !game_in_front && screen() == left.real {
        left.homes = remember_places(&left.homes, &places(), &alive());
    }
}

fn alive() -> Vec<isize> {
    enumerate::list_unnamed(std::process::id())
        .iter()
        .map(|w| w.hwnd)
        .collect()
}

/// Stage hands this window back because a game starts: the screen may already
/// be the game's, which cuts the window, so its place is noted from Stage.
pub fn home_is(hwnd: isize, rect: Rect) {
    SAVED.with_borrow_mut(|homes| {
        homes.retain(|(h, _)| *h != hwnd);
        homes.push((hwnd, rect));
    });
}

/// Where a window belongs while the game's smaller screen squeezes it.
pub fn squeezed_from(hwnd: isize) -> Option<Rect> {
    if screen() == REAL.get() {
        return None;
    }
    SAVED.with_borrow(|homes| homes.iter().find(|(h, _)| *h == hwnd).map(|(_, r)| *r))
}

/// Look at the windows now and keep the old home of those not seen this time
/// (queued, minimized): a game squeezes them too.
pub fn remember() {
    // The game already switched to its smaller mode: these places are the
    // squeezed ones, keep the good ones from before.
    if screen() != REAL.get() || SQUEEZED.get() {
        return;
    }
    let seen = places();
    let alive = alive();
    SAVED.with(|s| {
        let next = remember_places(&s.borrow(), &seen, &alive);
        *s.borrow_mut() = next;
    });
}

pub fn poll() {
    crate::monitor_follow::prime();
    let now = screen();
    let real = REAL.get();
    let area = |s: (i32, i32)| s.0 as i64 * s.1 as i64;
    if area(now) > area(real) {
        REAL.set(now);
    }
    if now != REAL.get() {
        // A game's smaller mode: keep the places from the real size.
        SQUEEZED.set(true);
        let small = SMALL.get();
        SMALL.set((small.0.max(now.0), small.1.max(now.1)));
        TICKS.set(0);
        return;
    }
    if crate::fullscreen::game_holds_screen() {
        TICKS.set(0);
        return;
    }
    let ticks = TICKS.get() + 1;
    TICKS.set(ticks);
    if SQUEEZED.get() {
        if ticks < SETTLE_POLLS {
            return;
        }
        SQUEEZED.set(false);
        let small = SMALL.replace((0, 0));
        let back = SAVED.with_borrow(|homes| squeezed_back(homes, &places(), small));
        put(&back, "squeezed");
        TICKS.set(0);
        return;
    }
    if ticks >= SNAPSHOT_EVERY {
        TICKS.set(0);
        remember();
    }
}

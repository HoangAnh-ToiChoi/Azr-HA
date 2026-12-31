//! The other windows when a match starts. Rules: `azr_core::game_windows`.
use crate::{prefs, window_home};
use azr_core::game_windows::{at_match_start, Fate};
use azr_platform::{
    log,
    wins::{enumerate, focus, park},
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    MonitorFromRect, MonitorFromWindow, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};

/// A match started and its windows were not seen to yet.
static OWED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Sent down by Stage a moment ago: Windows may not have done it yet.
    static SENT: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Stage lets go of a window it had set aside: while a match starts it goes
/// straight down, never over the game. False: hand it back as usual.
pub fn fold_parked(p: &park::Parked, app: &str) -> bool {
    if !prefs::get().game_fold || !crate::fullscreen::gamemode::active() || p.topmost {
        return false;
    }
    let game = crate::fullscreen::gamemode::game_pid();
    let exe = enumerate::exe_path_of_pid(game).unwrap_or_default();
    // Still loading behind another window, it will be on the main screen.
    let front = match focus::foreground() {
        w if crate::fullscreen::gamemode::window_pid(w) == game => w,
        _ => 0,
    };
    let (l, t, r, b) = p.rect;
    let home = RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    };
    let beside = unsafe {
        MonitorFromRect(&home, MONITOR_DEFAULTTONEAREST)
            != MonitorFromWindow(HWND(front as *mut _), MONITOR_DEFAULTTOPRIMARY)
    };
    if at_match_start(app, &exe, beside, true, false) != Fate::Fold {
        return false;
    }
    park::fold(p.hwnd, Some(p.rect), p.maximized);
    SENT.with_borrow_mut(|sent| sent.push(p.hwnd));
    true
}

/// Called from the fullscreen poll. `started`: game mode just came on;
/// `front`: the game's window when it is in front. While the game still loads
/// behind, the window in use is left alone.
pub fn tick(started: bool, active: bool, front: Option<isize>) {
    if started {
        OWED.store(true, Ordering::Relaxed);
    }
    if !active {
        OWED.store(false, Ordering::Relaxed);
    }
    let Some(game) = front.filter(|_| OWED.swap(false, Ordering::Relaxed)) else {
        return;
    };
    let sent = SENT.take();
    let s = prefs::get();
    if !s.game_fold && !s.game_close_apps {
        return;
    }
    let pid = crate::fullscreen::gamemode::window_pid(game);
    let exe = enumerate::exe_path_of_pid(pid).unwrap_or_default();
    let monitor = |w: isize| unsafe {
        MonitorFromWindow(HWND(w as *mut _), MONITOR_DEFAULTTONEAREST).0 as isize
    };
    let on = monitor(game);
    let (mut folded, mut closed) = (0, 0);
    for w in enumerate::list(std::process::id()) {
        if crate::fullscreen::is_game_window(w.hwnd) {
            continue;
        }
        let beside = monitor(w.hwnd) != on;
        let fate = at_match_start(&w.path, &exe, beside, s.game_fold, s.game_close_apps);
        if fate == Fate::Stay {
            continue;
        }
        if !beside && !focus::is_minimized(w.hwnd) && !sent.contains(&w.hwnd) {
            // Its place on screen, not Windows' note of it: a snapped window's
            // note is from before it was snapped.
            let home = window_home::squeezed_from(w.hwnd).or_else(|| park::rect_of(w.hwnd));
            park::fold(w.hwnd, home, false);
            folded += 1;
        }
        if fate == Fate::Close {
            focus::request_close(w.hwnd);
            closed += 1;
        }
    }
    log::line(
        "gamemode",
        &format!("match started: {folded} windows down, {closed} asked to close"),
    );
}

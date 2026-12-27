//! Keeps windows on their screen when a game's display mode makes another
//! screen slide (rule: `azr_core::monitor_follow::follow`). Driven by
//! WM_DISPLAYCHANGE through `display_guard::note_change`; several Azr windows
//! get the same message, the second call finds nothing new.

use std::sync::Mutex;

use azr_core::monitor_follow::{effective, follow, Rect, Screen};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER,
};

struct State {
    screens: Vec<Screen>,
    /// Async moves asked for: window -> (where it was, where it goes).
    pending: Vec<(isize, (Rect, Rect))>,
}

static STATE: Mutex<State> = Mutex::new(State {
    screens: Vec::new(),
    pending: Vec::new(),
});

fn pending_of(list: &[(isize, (Rect, Rect))], hwnd: isize) -> Option<(Rect, Rect)> {
    list.iter().find(|(h, _)| *h == hwnd).map(|(_, p)| *p)
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn screens() -> Vec<Screen> {
    crate::display::list()
        .into_iter()
        .map(|d| Screen {
            id: d.id,
            rect: d.edges(),
        })
        .collect()
}

/// Remember the screens once at start, so the first change can be compared.
pub fn prime() {
    let mut s = lock();
    if s.screens.is_empty() {
        s.screens = screens();
    }
}

/// The screens changed: move the windows of a screen that slid along with it.
pub fn on_display_change() {
    let now = screens();
    let mut s = lock();
    if s.screens == now || now.is_empty() {
        return;
    }
    let old = std::mem::replace(&mut s.screens, now.clone());
    if old.is_empty() {
        return;
    }
    // Where each window really is (GetWindowRect) and where it counts as
    // being once Azr's own moves not done yet are taken into account.
    let actual = crate::window_home::places();
    let windows: Vec<(isize, Rect)> = actual
        .iter()
        .map(|&(h, r)| (h, effective(r, pending_of(&s.pending, h))))
        .collect();
    let moves = follow(&old, &now, &windows);
    s.pending.clear();
    for (hwnd, to) in &moves {
        if let Some((_, at)) = actual.iter().find(|(h, _)| h == hwnd) {
            s.pending.push((*hwnd, (*at, *to)));
        }
    }
    drop(s);
    for (hwnd, r) in &moves {
        unsafe {
            // Async: a hung app must not hold the UI thread.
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
    if !moves.is_empty() {
        azr_platform::log::line(
            "screens",
            &format!("{} windows followed their screen {:?}", moves.len(), moves),
        );
    }
}

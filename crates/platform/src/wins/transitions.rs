//! Turn Windows' own minimize/restore animations off for windows Stage manages. Owned by task H.
//!
//! With them on, Windows animates a restored window rising from the bottom and
//! a minimized one dropping to the taskbar, on top of Stage's own slide.

use super::snapshot::set_transitions_disabled;
use std::collections::HashSet;
use std::sync::Mutex;

/// Windows whose transitions this module switched off, so each can be restored.
static TOUCHED: Mutex<Option<HashSet<isize>>> = Mutex::new(None);

/// Turns Windows' transitions for one window on or off.
pub fn set_disabled(hwnd: isize, disabled: bool) -> bool {
    set_transitions_disabled(hwnd, disabled)
}

/// Disables transitions for `hwnd` once; remembers it for [`restore_all`].
pub fn disable(hwnd: isize) {
    let Ok(mut g) = TOUCHED.lock() else { return };
    if g.get_or_insert_with(HashSet::new).insert(hwnd) {
        set_disabled(hwnd, true);
    }
}

/// Re-enables transitions for one window that leaves Stage management.
pub fn restore(hwnd: isize) {
    let Ok(mut g) = TOUCHED.lock() else { return };
    if g.get_or_insert_with(HashSet::new).remove(&hwnd) {
        set_disabled(hwnd, false);
    }
}

/// Re-enables transitions for every window touched (Stage off, shutdown).
pub fn restore_all() {
    let Ok(mut g) = TOUCHED.lock() else { return };
    for hwnd in g.take().unwrap_or_default() {
        set_disabled(hwnd, false);
    }
}

/// How many windows are currently switched off (for tests/diagnostics).
pub fn touched_count() -> usize {
    TOUCHED
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.len()))
        .unwrap_or(0)
}

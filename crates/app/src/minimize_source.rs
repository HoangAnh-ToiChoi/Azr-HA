//! Remembers which minimizes Azr's own Dock started, so Stage leaves them to the Dock.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a Dock mark stays valid.
const TTL: Duration = Duration::from_millis(1500);

static MARKS: Mutex<Vec<(isize, Instant)>> = Mutex::new(Vec::new());

fn mark_at(marks: &mut Vec<(isize, Instant)>, hwnd: isize, now: Instant) {
    marks.retain(|&(h, t)| h != hwnd && now.saturating_duration_since(t) < TTL);
    marks.push((hwnd, now));
}

fn seen_at(marks: &mut Vec<(isize, Instant)>, hwnd: isize, now: Instant) -> bool {
    marks.retain(|&(_, t)| now.saturating_duration_since(t) < TTL);
    marks.iter().any(|&(h, _)| h == hwnd)
}

/// The Dock is about to minimize `hwnd` (click on the icon of the foreground app).
pub fn mark_dock(hwnd: isize) {
    if let Ok(mut m) = MARKS.lock() {
        mark_at(&mut m, hwnd, Instant::now());
    }
}

/// The window came back up: a later click on it is a new decision, not the
/// echo of the Dock minimize.
pub fn clear_dock(hwnd: isize) {
    if let Ok(mut m) = MARKS.lock() {
        m.retain(|&(h, _)| h != hwnd);
    }
}

/// True when the Dock started this window's minimize within the last ~1.5 s.
pub fn from_dock(hwnd: isize) -> bool {
    MARKS
        .lock()
        .map(|mut m| seen_at(&mut m, hwnd, Instant::now()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_mark_is_seen_for_its_own_window_only() {
        let (mut m, t) = (Vec::new(), Instant::now());
        mark_at(&mut m, 10, t);
        assert!(seen_at(&mut m, 10, t));
        assert!(!seen_at(&mut m, 11, t));
    }

    #[test]
    fn dock_mark_expires() {
        let (mut m, t) = (Vec::new(), Instant::now());
        mark_at(&mut m, 10, t);
        assert!(seen_at(&mut m, 10, t + Duration::from_millis(1000)));
        assert!(!seen_at(&mut m, 10, t + Duration::from_millis(1600)));
        assert!(m.is_empty());
    }

    #[test]
    fn unmarked_window_is_not_from_dock() {
        let mut m = Vec::new();
        assert!(!seen_at(&mut m, 10, Instant::now()));
    }
}

//! Windows says whether a game owns the screen, mostly at once but at times
//! only after 0.1 to 0.5 s. Azr asks eight times a second on the thread that
//! also moves the Dock, so it may not wait that long each time.
use std::time::Duration;

/// The window in front, and whether it covers the screen.
pub type Front = (isize, bool);

/// How long to wait for a new answer about the window in front before using
/// the last one; `None` = as long as it takes. An old answer only stands in
/// while the same ordinary window is still in front: on a switch, and for as
/// long as something covers the screen, nothing is decided without a new one.
pub fn patience(front: Front, answered_for: Option<Front>) -> Option<Duration> {
    let (window, covers) = front;
    (window != 0 && !covers && answered_for == Some(front)).then_some(Duration::from_millis(3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_windows_does_not_freeze_the_dock_while_the_same_app_is_in_front() {
        assert!(patience((7, false), Some((7, false))).unwrap() < Duration::from_millis(6));
    }

    #[test]
    fn switching_into_or_out_of_a_game_always_waits_for_a_new_answer() {
        assert_eq!(patience((8, false), Some((7, false))), None);
        assert_eq!(patience((7, false), None), None);
    }

    #[test]
    fn a_game_covering_the_screen_is_never_judged_by_an_old_answer() {
        // Alt+Enter: the same window, now over the whole screen, and back.
        assert_eq!(patience((7, true), Some((7, false))), None);
        assert_eq!(patience((7, true), Some((7, true))), None);
        assert_eq!(patience((7, false), Some((7, true))), None);
    }

    #[test]
    fn no_window_in_front_is_never_answered_from_memory() {
        assert_eq!(patience((0, false), Some((0, false))), None);
    }
}

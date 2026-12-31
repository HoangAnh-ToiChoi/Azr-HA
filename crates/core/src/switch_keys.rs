//! Alt+Tab while Azr itself is closed for a game: which keys the waiting
//! process takes, and which window each press picks. Everything else goes on
//! to the game untouched.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Alt,
    Tab,
    Esc,
    Other,
}

/// Held at the moment of the press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// As Windows says: a release can be missed behind the lock screen.
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub win: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Step { reverse: bool },
    Accept,
    Cancel,
}

/// A key kept down repeats within this time (Windows' slowest setting is one
/// second). Later it is a new press whose release before was never heard:
/// else one lost release would end Alt+Tab for the whole match.
const REPEAT_MS: u32 = 1_100;

/// One keyboard, followed press by press.
#[derive(Debug, Default)]
pub struct Keys {
    open: bool,
    /// When Tab, taken from Windows, was last heard going down: its release
    /// must be taken too.
    tab_taken: Option<u32>,
    esc_taken: bool,
}

impl Keys {
    /// Whether to keep the key from everyone else, and what the panel does.
    pub fn on_key(&mut self, key: Key, down: bool, held: Held, now: u32) -> (bool, Option<Act>) {
        match (key, down) {
            // Always passed on: a key the game saw go down must come up.
            (Key::Alt, false) => {
                let chosen = std::mem::take(&mut self.open);
                (false, chosen.then_some(Act::Accept))
            }
            (Key::Tab, true) if held.alt && !held.ctrl && !held.win => {
                // Held down it repeats: one press, one step.
                let before = self.tab_taken.replace(now);
                let step = before.is_none_or(|t| now.wrapping_sub(t) > REPEAT_MS);
                self.open = true;
                let reverse = held.shift;
                (true, step.then_some(Act::Step { reverse }))
            }
            (Key::Tab, false) => (self.tab_taken.take().is_some(), None),
            (Key::Esc, true) if self.open && held.alt => {
                self.open = false;
                self.esc_taken = true;
                (true, Some(Act::Cancel))
            }
            (Key::Esc, true) if self.esc_taken => (true, None),
            (Key::Esc, false) => (std::mem::take(&mut self.esc_taken), None),
            _ => (false, None),
        }
    }
}

/// The match comes right after the window in front, so that one Alt+Tab goes
/// back into it: minimized, Windows lists it last.
pub fn match_next<T>(windows: &mut Vec<T>, front: impl Fn(&T) -> bool, game: impl Fn(&T) -> bool) {
    let Some(at) = windows.iter().position(game) else {
        return;
    };
    if front(&windows[at]) {
        return;
    }
    let game = windows.remove(at);
    let after = windows.iter().position(front).map_or(0, |i| i + 1);
    windows.insert(after, game);
}

/// The card a press picks. `front`: the card of the window in front, which
/// the first press leaves.
pub fn pick(
    count: usize,
    current: Option<usize>,
    front: Option<usize>,
    reverse: bool,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (current.or(front).filter(|i| *i < count), reverse) {
        (Some(at), false) => (at + 1) % count,
        (Some(at), true) => (at + count - 1) % count,
        (None, false) => 0,
        (None, true) => count - 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held {
        alt: false,
        ctrl: false,
        shift: false,
        win: false,
    };
    const ALT: Held = Held { alt: true, ..NONE };
    const NEXT: Option<Act> = Some(Act::Step { reverse: false });

    #[test]
    fn alt_tab_in_a_match_opens_the_panel_and_letting_go_of_alt_picks() {
        let mut k = Keys::default();
        assert_eq!(k.on_key(Key::Alt, true, NONE, 0), (false, None));
        assert_eq!(k.on_key(Key::Tab, true, ALT, 0), (true, NEXT));
        assert_eq!(k.on_key(Key::Tab, false, ALT, 0), (true, None));
        assert_eq!(k.on_key(Key::Tab, true, ALT, 0), (true, NEXT));
        assert_eq!(k.on_key(Key::Tab, false, ALT, 0), (true, None));
        assert_eq!(
            k.on_key(Key::Alt, false, NONE, 0),
            (false, Some(Act::Accept))
        );
    }

    #[test]
    fn alt_for_a_self_cast_and_tab_for_the_scores_stay_with_the_game() {
        let mut k = Keys::default();
        for (key, down) in [
            (Key::Alt, true),
            (Key::Other, true),
            (Key::Other, false),
            (Key::Alt, false),
            (Key::Tab, true),
            (Key::Tab, false),
            (Key::Esc, true),
            (Key::Esc, false),
        ] {
            assert_eq!(
                k.on_key(key, down, NONE, 0),
                (false, None),
                "{key:?} {down}"
            );
        }
    }

    #[test]
    fn scores_held_open_before_alt_is_no_alt_tab_until_tab_is_pressed_again() {
        let mut k = Keys::default();
        assert!(!k.on_key(Key::Tab, true, NONE, 0).0);
        k.on_key(Key::Alt, true, NONE, 0);
        // Its release belongs to the game, which saw it go down.
        assert_eq!(k.on_key(Key::Tab, false, NONE, 0), (false, None));
        assert_eq!(k.on_key(Key::Alt, false, NONE, 0), (false, None));
    }

    #[test]
    fn tab_kept_down_moves_one_card_only() {
        let mut k = Keys::default();
        k.on_key(Key::Alt, true, NONE, 0);
        assert_eq!(k.on_key(Key::Tab, true, ALT, 0), (true, NEXT));
        assert_eq!(k.on_key(Key::Tab, true, ALT, 0), (true, None));
    }

    #[test]
    fn escape_goes_back_to_the_match_and_letting_go_of_alt_then_picks_nothing() {
        let mut k = Keys::default();
        k.on_key(Key::Alt, true, NONE, 0);
        k.on_key(Key::Tab, true, ALT, 0);
        k.on_key(Key::Tab, false, ALT, 0);
        assert_eq!(k.on_key(Key::Esc, true, ALT, 0), (true, Some(Act::Cancel)));
        assert_eq!(k.on_key(Key::Esc, true, ALT, 0), (true, None));
        assert_eq!(k.on_key(Key::Esc, false, ALT, 0), (true, None));
        assert_eq!(k.on_key(Key::Alt, false, NONE, 0), (false, None));
    }

    #[test]
    fn letting_go_of_alt_before_tab_still_takes_the_tab_release() {
        let mut k = Keys::default();
        k.on_key(Key::Alt, true, NONE, 0);
        k.on_key(Key::Tab, true, ALT, 0);
        assert_eq!(k.on_key(Key::Alt, false, NONE, 0).1, Some(Act::Accept));
        assert_eq!(k.on_key(Key::Tab, false, ALT, 0), (true, None));
    }

    #[test]
    fn alt_let_go_on_the_lock_screen_leaves_tab_and_escape_to_the_game() {
        let mut k = Keys::default();
        k.on_key(Key::Alt, true, NONE, 0);
        k.on_key(Key::Tab, true, ALT, 0);
        k.on_key(Key::Tab, false, ALT, 0);
        // Its release never came.
        for (key, down) in [
            (Key::Tab, true),
            (Key::Tab, false),
            (Key::Esc, true),
            (Key::Esc, false),
        ] {
            assert_eq!(
                k.on_key(key, down, NONE, 0),
                (false, None),
                "{key:?} {down}"
            );
        }
    }

    #[test]
    fn ctrl_alt_tab_and_win_tab_stay_with_windows() {
        for held in [Held { ctrl: true, ..ALT }, Held { win: true, ..ALT }] {
            let mut k = Keys::default();
            k.on_key(Key::Alt, true, NONE, 0);
            assert_eq!(k.on_key(Key::Tab, true, held, 0), (false, None));
        }
    }

    #[test]
    fn a_tab_release_nobody_heard_does_not_end_alt_tab() {
        let mut k = Keys::default();
        assert_eq!(k.on_key(Key::Tab, true, ALT, 1_000).1, NEXT);
        // Still down, repeating.
        assert_eq!(k.on_key(Key::Tab, true, ALT, 1_900).1, None);
        assert_eq!(k.on_key(Key::Tab, true, ALT, 4_000).1, NEXT);
    }

    #[test]
    fn one_alt_tab_on_the_desktop_goes_back_into_the_match() {
        let order = |mut w: Vec<&'static str>, front: &str| {
            match_next(&mut w, |x| *x == front, |x| *x == "match");
            let at = w.iter().position(|x| *x == front);
            (w.clone(), w[pick(w.len(), None, at, false).unwrap()])
        };
        let all = vec!["claude", "client", "chrome", "match"];
        assert_eq!(order(all.clone(), "claude").1, "match");
        assert_eq!(order(all.clone(), "chrome").1, "match");
        // The empty desktop is in front.
        assert_eq!(order(all, "").1, "match");
        // In the match itself: the window used before it.
        let playing = vec!["match", "claude", "chrome"];
        assert_eq!(order(playing.clone(), "match"), (playing, "claude"));
        assert_eq!(order(vec!["claude", "chrome"], "claude").1, "chrome");
    }

    #[test]
    fn the_first_press_leaves_the_match_for_the_window_used_before_it() {
        assert_eq!(pick(4, None, Some(0), false), Some(1));
        assert_eq!(pick(4, None, Some(0), true), Some(3));
        assert_eq!(pick(4, Some(3), Some(0), false), Some(0));
        // The match itself is not listed, or is the only window.
        assert_eq!(pick(4, None, None, false), Some(0));
        assert_eq!(pick(1, None, Some(0), false), Some(0));
        assert_eq!(pick(0, None, None, false), None);
        // Windows closed while choosing.
        assert_eq!(pick(2, Some(5), Some(0), false), Some(0));
    }
}

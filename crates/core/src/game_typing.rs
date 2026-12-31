//! Which language the Vietnamese keyboard (UniKey, EVKey) should be in around
//! a match: English once the game is in front, Vietnamese once it is not, by
//! Alt+Tab or because it closed. One switch each time: in between the user can
//! change it, to chat for example.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameTyping {
    english: bool,
}

impl GameTyping {
    /// Taken over from another process in the middle of a match.
    pub fn in_match() -> Self {
        Self { english: true }
    }

    /// The language to switch to now ('E' or 'V'), if any. `front` tells that
    /// the game's own window is in front: UniKey remembers a language per app,
    /// so switching earlier would change the app before it.
    pub fn next(&mut self, enabled: bool, running: bool, front: bool) -> Option<char> {
        if !enabled {
            self.english = false;
            return None;
        }
        let playing = running && front;
        if playing == self.english {
            return None;
        }
        self.english = playing;
        Some(if playing { 'E' } else { 'V' })
    }
}

/// The keyboard only has a "change language" click, so press it only when it is
/// known to be in the other one. Unknown: leave it alone.
pub fn must_switch(now: Option<char>, wanted: char) -> bool {
    now.is_some_and(|mode| mode != wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_starts_in_english_and_ends_in_vietnamese() {
        let mut t = GameTyping::default();
        assert_eq!(t.next(true, false, false), None);
        assert_eq!(t.next(true, true, true), Some('E'));
        assert_eq!(t.next(true, true, true), None);
        assert_eq!(t.next(true, false, false), Some('V'));
        assert_eq!(t.next(true, false, false), None);
    }

    #[test]
    fn a_game_still_loading_behind_chrome_does_not_change_chromes_language() {
        let mut t = GameTyping::default();
        assert_eq!(t.next(true, true, false), None);
        assert_eq!(t.next(true, true, true), Some('E'));
    }

    #[test]
    fn tabbing_out_of_a_game_brings_vietnamese_back_and_returning_brings_english() {
        let mut t = GameTyping::default();
        assert_eq!(t.next(true, true, true), Some('E'));
        assert_eq!(t.next(true, true, false), Some('V'));
        assert_eq!(t.next(true, true, false), None);
        assert_eq!(t.next(true, true, true), Some('E'));
        assert_eq!(t.next(true, false, false), Some('V'));
    }

    #[test]
    fn azr_closing_for_the_game_changes_nothing_until_the_game_is_left() {
        let mut t = GameTyping::in_match();
        assert_eq!(t.next(true, true, true), None);
        assert_eq!(t.next(true, true, false), Some('V'));
        // Left before the waiting process had its first look.
        assert_eq!(GameTyping::in_match().next(true, true, false), Some('V'));
        assert_eq!(GameTyping::in_match().next(false, true, false), None);
    }

    #[test]
    fn switching_to_vietnamese_inside_the_game_to_chat_is_not_undone() {
        let mut t = GameTyping::default();
        t.next(true, true, true);
        for _ in 0..3 {
            assert_eq!(t.next(true, true, true), None);
        }
    }

    #[test]
    fn closing_a_game_already_tabbed_out_does_not_switch_a_second_time() {
        let mut t = GameTyping::default();
        t.next(true, true, true);
        assert_eq!(t.next(true, true, false), Some('V'));
        assert_eq!(t.next(true, false, false), None);
    }

    #[test]
    fn nothing_happens_when_the_switch_in_settings_is_off() {
        let mut t = GameTyping::default();
        for (running, front) in [(true, true), (true, false), (false, false)] {
            assert_eq!(t.next(false, running, front), None);
        }
    }

    #[test]
    fn switched_off_mid_match_the_end_of_the_match_changes_nothing() {
        let mut t = GameTyping::default();
        t.next(true, true, true);
        assert_eq!(t.next(false, true, true), None);
        assert_eq!(t.next(true, false, false), None);
    }

    #[test]
    fn a_game_that_never_came_to_the_front_leaves_the_language_alone() {
        let mut t = GameTyping::default();
        t.next(true, true, false);
        assert_eq!(t.next(true, false, false), None);
    }

    #[test]
    fn already_right_or_unreadable_is_never_clicked() {
        assert!(must_switch(Some('V'), 'E'));
        assert!(must_switch(Some('E'), 'V'));
        assert!(!must_switch(Some('E'), 'E'));
        assert!(!must_switch(None, 'E'));
    }
}

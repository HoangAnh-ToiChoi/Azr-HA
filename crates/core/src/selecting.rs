//! The text pointer while text is being selected. On a Mac it stays until the
//! button is let go; Windows' apps turn it into the arrow as soon as the mouse
//! leaves the letters, and the eye loses the end of the selection.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Text,
    /// The arrow or the pointing hand: what apps show beside the text.
    Plain,
    /// Resizing, waiting, an app's own picture (dragging a file or a word).
    Other,
}

#[derive(Debug, Default)]
pub struct Selecting {
    from_text: bool,
}

impl Selecting {
    /// The pointer changed to `seen`; `held` is the main button. True when the
    /// text pointer has to stay until the button is let go.
    pub fn changed(&mut self, seen: Seen, held: bool) -> bool {
        if held {
            return self.from_text && seen == Seen::Plain;
        }
        self.from_text = seen == Seen::Text;
        false
    }

    /// The button was let go.
    pub fn released(&mut self) {
        self.from_text = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: bool = true;
    const FREE: bool = false;

    fn over_text() -> Selecting {
        let mut s = Selecting::default();
        assert!(!s.changed(Seen::Text, FREE));
        s
    }

    #[test]
    fn selecting_text_and_sliding_off_the_letters_keeps_the_text_pointer() {
        let mut s = over_text();
        assert!(s.changed(Seen::Plain, HELD));
    }

    #[test]
    fn sliding_back_onto_the_letters_and_off_again_still_keeps_it() {
        let mut s = over_text();
        assert!(!s.changed(Seen::Text, HELD));
        assert!(s.changed(Seen::Plain, HELD));
    }

    #[test]
    fn leaving_the_text_without_pressing_shows_the_arrow() {
        let mut s = over_text();
        assert!(!s.changed(Seen::Plain, FREE));
        assert!(!s.changed(Seen::Plain, HELD));
    }

    #[test]
    fn dragging_a_window_or_a_scroll_bar_over_text_keeps_the_arrow() {
        let mut s = Selecting::default();
        assert!(!s.changed(Seen::Plain, FREE));
        assert!(!s.changed(Seen::Text, HELD));
        assert!(!s.changed(Seen::Plain, HELD));
    }

    #[test]
    fn carrying_a_selected_word_shows_the_apps_own_picture() {
        let mut s = over_text();
        assert!(!s.changed(Seen::Other, HELD));
    }

    #[test]
    fn after_letting_go_the_next_press_starts_afresh() {
        let mut s = over_text();
        assert!(s.changed(Seen::Plain, HELD));
        s.released();
        assert!(!s.changed(Seen::Plain, HELD));
    }
}

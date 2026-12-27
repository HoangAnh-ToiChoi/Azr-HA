//! Rules of the Win+P panel: what pressing each way of using the screens does.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    PcOnly,
    Duplicate,
    Extend,
    SecondOnly,
}

pub const MODES: [Mode; 4] = [
    Mode::PcOnly,
    Mode::Duplicate,
    Mode::Extend,
    Mode::SecondOnly,
];

/// What Windows says now: connected screens (used or not) and the mode in use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Screens {
    pub connected: usize,
    pub mode: Option<Mode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Already in use: only close the panel.
    Close,
    /// Ask Windows. Without a second screen it refuses and changes nothing.
    Switch(Mode),
}

impl Screens {
    pub fn has_second(self) -> bool {
        self.connected >= 2
    }

    pub fn in_use(self, mode: Mode) -> bool {
        self.mode == Some(mode) && (mode == Mode::PcOnly || self.has_second())
    }

    pub fn press(self, mode: Mode) -> Press {
        if self.in_use(mode) {
            Press::Close
        } else {
            Press::Switch(mode)
        }
    }

    /// The row highlighted when the panel opens.
    pub fn first_choice(self) -> Mode {
        self.mode
            .filter(|m| self.in_use(*m))
            .unwrap_or(Mode::PcOnly)
    }

    /// The next row (`by` 1) or the previous one (-1) and around.
    pub fn step(self, from: Mode, by: i32) -> Mode {
        let n = MODES.len() as i32;
        let at = MODES.iter().position(|m| *m == from).unwrap_or(0) as i32;
        MODES[(at + by).rem_euclid(n) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALONE: Screens = Screens {
        connected: 1,
        mode: Some(Mode::PcOnly),
    };
    const EXTENDED: Screens = Screens {
        connected: 2,
        mode: Some(Mode::Extend),
    };

    #[test]
    fn every_row_can_be_pressed_even_with_only_the_laptop_screen() {
        for mode in [Mode::Duplicate, Mode::Extend, Mode::SecondOnly] {
            assert_eq!(ALONE.press(mode), Press::Switch(mode));
            assert_eq!(
                EXTENDED.press(Mode::Duplicate),
                Press::Switch(Mode::Duplicate)
            );
        }
    }

    #[test]
    fn choosing_the_mode_in_use_only_closes_the_panel() {
        assert_eq!(EXTENDED.press(Mode::Extend), Press::Close);
        assert_eq!(ALONE.press(Mode::PcOnly), Press::Close);
    }

    #[test]
    fn the_panel_opens_on_the_mode_in_use() {
        assert_eq!(EXTENDED.first_choice(), Mode::Extend);
        assert!(EXTENDED.in_use(Mode::Extend) && !EXTENDED.in_use(Mode::PcOnly));
    }

    #[test]
    fn pressing_win_p_again_goes_down_the_list_and_around() {
        for screens in [EXTENDED, ALONE] {
            assert_eq!(screens.step(Mode::PcOnly, 1), Mode::Duplicate);
            assert_eq!(screens.step(Mode::Extend, 1), Mode::SecondOnly);
            assert_eq!(screens.step(Mode::SecondOnly, 1), Mode::PcOnly);
            assert_eq!(screens.step(Mode::PcOnly, -1), Mode::SecondOnly);
        }
    }

    #[test]
    fn a_mode_remembered_for_an_unplugged_screen_is_not_shown_as_in_use() {
        let unplugged = Screens {
            connected: 1,
            mode: Some(Mode::Extend),
        };
        assert!(!unplugged.in_use(Mode::Extend));
        assert_eq!(unplugged.first_choice(), Mode::PcOnly);
        assert_eq!(unplugged.press(Mode::Extend), Press::Switch(Mode::Extend));
        let unknown = Screens::default();
        assert_eq!(unknown.first_choice(), Mode::PcOnly);
        assert_eq!(unknown.press(Mode::PcOnly), Press::Switch(Mode::PcOnly));
    }
}

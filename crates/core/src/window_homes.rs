//! Where windows live, across a game's smaller screen and across
//! Azr closing itself for that game.
use crate::winrect::{squeezed_back, Rect};

pub type Homes = Vec<(isize, Rect)>;

/// What Azr leaves for the process that waits while a game runs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Left {
    /// The screen at its real size.
    pub real: (i32, i32),
    /// The game's screen while windows are still squeezed by it, else (0, 0).
    pub small: (i32, i32),
    pub homes: Homes,
}

impl Left {
    pub fn to_text(&self) -> String {
        let (real, small) = (self.real, self.small);
        let mut out = format!("{} {} {} {}\n", real.0, real.1, small.0, small.1);
        for (h, r) in &self.homes {
            out += &format!("{h} {} {} {} {}\n", r.0, r.1, r.2, r.3);
        }
        out
    }

    /// `None` when the text is not whole.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let numbers = |line: &str| -> Option<Vec<i64>> {
            line.split_whitespace().map(|n| n.parse().ok()).collect()
        };
        let first = numbers(lines.next()?)?;
        let &[w, h, sw, sh] = first.as_slice() else {
            return None;
        };
        let homes = lines
            .map(|line| match numbers(line)?.as_slice() {
                &[id, l, t, r, b] => Some((id as isize, (l as i32, t as i32, r as i32, b as i32))),
                _ => None,
            })
            .collect::<Option<_>>()?;
        Some(Self {
            real: (w as i32, h as i32),
            small: (sw as i32, sh as i32),
            homes,
        })
    }
}

/// The process that waits looks once a second: puts windows back once after
/// each visit to the desktop, a second look after the real size returned.
#[derive(Debug, Default)]
pub struct Waiting {
    small: (i32, i32),
    looks: u32,
}

impl Waiting {
    /// `left.small`: the windows were squeezed before Azr closed.
    pub fn new(left: &Left) -> Self {
        Self {
            small: left.small,
            looks: 0,
        }
    }

    /// The game's screen while its windows have not been put back.
    pub fn still_squeezed(&self) -> (i32, i32) {
        self.small
    }

    pub fn put_back(
        &mut self,
        left: &Left,
        screen: (i32, i32),
        game_in_front: bool,
        shown: impl FnOnce() -> Homes,
    ) -> Homes {
        if screen != left.real {
            self.small = (self.small.0.max(screen.0), self.small.1.max(screen.1));
            self.looks = 0;
            return Vec::new();
        }
        if game_in_front || self.small == (0, 0) {
            self.looks = 0;
            return Vec::new();
        }
        self.looks += 1;
        if self.looks < 2 {
            return Vec::new();
        }
        let small = std::mem::take(&mut self.small);
        squeezed_back(&left.homes, &shown(), small)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: (i32, i32) = (2560, 1440);
    const LOL: (i32, i32) = (1680, 1050);
    const CHROME: (isize, Rect) = (262630, (200, 100, 2360, 1340));

    fn left() -> Left {
        Left {
            real: REAL,
            small: LOL,
            homes: vec![CHROME, (7, (-8, 0, 900, 700))],
        }
    }

    #[test]
    fn places_survive_azr_closing_itself_for_the_match() {
        assert_eq!(Left::from_text(&left().to_text()), Some(left()));
    }

    #[test]
    fn a_damaged_file_moves_no_window() {
        for bad in [
            "",
            "2560 1440",
            "2560 1440 0 0\n5 1 2 3",
            "2560 1440 0 0\nx 1 2 3 4",
        ] {
            assert_eq!(Left::from_text(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn chrome_squeezed_by_lol_is_back_in_its_place_while_azr_is_closed() {
        let mut w = Waiting::default();
        let squeezed = || vec![(CHROME.0, (0, 0, 1672, 1042))];
        assert!(w.put_back(&left(), LOL, true, squeezed).is_empty());
        // Tabbed out: Windows finishes its own moves first.
        assert!(w.put_back(&left(), REAL, false, squeezed).is_empty());
        assert_eq!(w.put_back(&left(), REAL, false, squeezed), vec![CHROME]);
        // Once: moved by hand afterwards, it stays there.
        assert!(w.put_back(&left(), REAL, false, squeezed).is_empty());
    }

    #[test]
    fn a_match_left_before_the_first_look_still_gives_chrome_its_place() {
        let mut w = Waiting::new(&left());
        let squeezed = || vec![(CHROME.0, (0, 0, 1672, 1042))];
        assert!(w.put_back(&left(), REAL, false, squeezed).is_empty());
        assert_eq!(w.put_back(&left(), REAL, false, squeezed), vec![CHROME]);
    }

    #[test]
    fn no_window_moves_while_the_match_is_in_front() {
        let mut w = Waiting::default();
        let squeezed = || vec![(CHROME.0, (0, 0, 1672, 1042))];
        w.put_back(&left(), LOL, true, squeezed);
        for _ in 0..5 {
            assert!(w.put_back(&left(), REAL, true, squeezed).is_empty());
        }
    }

    #[test]
    fn azr_opened_before_the_windows_went_back_is_told_so() {
        let mut w = Waiting::default();
        let squeezed = || vec![(CHROME.0, (0, 0, 1672, 1042))];
        w.put_back(&left(), LOL, true, squeezed);
        assert_eq!(w.still_squeezed(), LOL);
        w.put_back(&left(), REAL, false, squeezed);
        w.put_back(&left(), REAL, false, squeezed);
        assert_eq!(w.still_squeezed(), (0, 0));
    }
}

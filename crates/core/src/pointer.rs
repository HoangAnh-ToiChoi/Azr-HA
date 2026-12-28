//! Which mouse pointer is on screen: Windows' own or Azr's macOS-style one,
//! and when it may be swapped. Azr only hands pictures to Windows, which does
//! all the drawing; the Mac pointer stays through a game, but
//! while one runs the only thing Azr may do is give the Windows pointer back.

/// How the choice is stored: the words of when there were three of them, so
/// older files, and older builds, still understand it.
pub fn mac_key(on: bool) -> &'static str {
    if on {
        "keep_in_game"
    } else {
        "windows"
    }
}

/// "Off in games" is gone: whoever had it wanted the Mac pointer.
pub fn parse_mac(v: &str) -> Option<bool> {
    match v {
        "windows" => Some(false),
        "keep_in_game" | "release_in_game" => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PointerColor {
    #[default]
    Black,
    White,
}

impl PointerColor {
    pub const ALL: [Self; 2] = [Self::Black, Self::White];

    pub fn key(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::White => "white",
        }
    }

    pub fn parse(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == v)
    }
}

/// The macOS-style pointer the user asked for; `percent` of Windows' size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub color: PointerColor,
    pub percent: u8,
}

/// Smallest and largest `Look::percent`.
pub const PERCENT: (u8, u8) = (50, 200);

/// What of Azr's own the mouse is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Nothing,
    App,
    /// A desktop widget: it can be picked up anywhere.
    Widget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Arrow,
    Finger,
    Open,
    Fist,
}

/// The pointer for that place; `held` while something is carried.
pub fn shape(over: Over, held: bool) -> Shape {
    match (over, held) {
        (_, true) => Shape::Fist,
        (Over::Nothing, _) => Shape::Arrow,
        (Over::App, _) => Shape::Finger,
        (Over::Widget, _) => Shape::Open,
    }
}

/// Whether something dragged out of the program `exe` is a file in the hand:
/// File Explorer and the desktop. Text, links and tabs keep the arrow, as on a Mac.
pub fn carries_file(exe: &str) -> bool {
    exe.rsplit(['\\', '/'])
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case("explorer.exe"))
}

/// What the machine is doing now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// A game process lives, in front or tabbed out.
    pub game: bool,
    /// The display mode is changing or a fullscreen app owns the screen.
    pub unsettled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Draw(Look),
    GiveBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Windows,
    Azr(Look),
    /// Left by an Azr that was killed, or possibly reset by Windows.
    Unsure,
}

#[derive(Debug)]
pub struct Pointer {
    shown: Shown,
}

impl Pointer {
    pub fn new(leftover: bool) -> Self {
        Self {
            shown: if leftover {
                Shown::Unsure
            } else {
                Shown::Windows
            },
        }
    }

    /// Windows may have put its own pointer back (new resolution or size).
    pub fn may_be_reset(&mut self) {
        if self.shown != Shown::Windows {
            self.shown = Shown::Unsure;
        }
    }

    /// The one thing to do now, if any; assumes the caller does it.
    pub fn step(&mut self, mac: bool, look: Look, now: Scene) -> Option<Action> {
        if !mac {
            return (std::mem::replace(&mut self.shown, Shown::Windows) != Shown::Windows)
                .then_some(Action::GiveBack);
        }
        if now.game || now.unsettled || self.shown == Shown::Azr(look) {
            return None;
        }
        self.shown = Shown::Azr(look);
        Some(Action::Draw(look))
    }
}

/// Pointer side in pixels: Windows' own size setting (32 = normal) at `dpi`,
/// times the user's `percent`.
pub fn side(base: u32, dpi: u32, percent: u8) -> u32 {
    let base = if base == 0 { 32 } else { base.clamp(32, 256) };
    let percent = percent.clamp(PERCENT.0, PERCENT.1) as u32;
    (base * dpi.clamp(96, 480) * percent / 9600).clamp(16, 256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_file_in_a_folder_is_a_closed_hand() {
        assert!(carries_file(r"C:\Windows\explorer.exe"));
        assert!(carries_file(r"C:\WINDOWS\Explorer.EXE"));
    }

    #[test]
    fn dragging_a_link_or_a_word_in_another_app_keeps_the_arrow() {
        for exe in [r"C:\Apps\chrome.exe", r"C:\Apps\myexplorer.exe", ""] {
            assert!(!carries_file(exe), "{exe}");
        }
    }

    const MAC: bool = true;
    const WINDOWS: bool = false;
    const BLACK: Look = Look {
        color: PointerColor::Black,
        percent: 100,
    };
    const WHITE: Look = Look {
        color: PointerColor::White,
        percent: 100,
    };
    const DESKTOP: Scene = Scene {
        game: false,
        unsettled: false,
    };
    const GAME: Scene = Scene {
        game: true,
        unsettled: false,
    };
    const SWITCHING: Scene = Scene {
        game: false,
        unsettled: true,
    };

    #[test]
    fn windows_pointer_is_never_touched_until_the_user_picks_the_mac_one() {
        let mut p = Pointer::new(false);
        for now in [DESKTOP, GAME, SWITCHING] {
            assert_eq!(p.step(WINDOWS, BLACK, now), None);
        }
        assert_eq!(p.step(MAC, BLACK, DESKTOP), Some(Action::Draw(BLACK)));
        assert_eq!(p.step(MAC, BLACK, DESKTOP), None);
    }

    #[test]
    fn the_mac_pointer_stays_in_game_and_azr_does_nothing_from_the_first_to_the_last_second_of_the_match(
    ) {
        let mut p = Pointer::new(false);
        p.step(MAC, BLACK, DESKTOP);
        assert_eq!(p.step(MAC, BLACK, SWITCHING), None);
        // The game changes the resolution, tabs out and in, the user picks white.
        for _ in 0..5 {
            p.may_be_reset();
            assert_eq!(p.step(MAC, BLACK, GAME), None);
            assert_eq!(p.step(MAC, WHITE, GAME), None);
        }
        assert_eq!(p.step(MAC, WHITE, SWITCHING), None);
        assert_eq!(p.step(MAC, WHITE, DESKTOP), Some(Action::Draw(WHITE)));
    }

    #[test]
    fn switching_it_off_during_a_match_works_at_once() {
        let mut p = Pointer::new(false);
        p.step(MAC, BLACK, DESKTOP);
        assert_eq!(p.step(MAC, BLACK, GAME), None);
        assert_eq!(p.step(WINDOWS, BLACK, GAME), Some(Action::GiveBack));
        assert_eq!(p.step(MAC, BLACK, GAME), None);
    }

    #[test]
    fn a_pointer_left_by_a_killed_azr_is_cleaned_up() {
        assert_eq!(
            Pointer::new(true).step(WINDOWS, BLACK, DESKTOP),
            Some(Action::GiveBack)
        );
        assert_eq!(
            Pointer::new(true).step(WINDOWS, BLACK, GAME),
            Some(Action::GiveBack)
        );
        assert_eq!(Pointer::new(true).step(MAC, BLACK, GAME), None);
        assert_eq!(
            Pointer::new(true).step(MAC, BLACK, DESKTOP),
            Some(Action::Draw(BLACK))
        );
    }

    #[test]
    fn a_resolution_change_on_the_desktop_draws_the_pointer_again() {
        let mut p = Pointer::new(false);
        p.may_be_reset();
        assert_eq!(p.step(WINDOWS, BLACK, DESKTOP), None);
        p.step(MAC, WHITE, DESKTOP);
        p.may_be_reset();
        assert_eq!(p.step(MAC, WHITE, SWITCHING), None);
        assert_eq!(p.step(MAC, WHITE, DESKTOP), Some(Action::Draw(WHITE)));
    }

    #[test]
    fn the_pointer_follows_the_windows_size_and_screen_scale() {
        assert_eq!(side(32, 96, 100), 32);
        assert_eq!(side(32, 168, 100), 56);
        assert_eq!(side(0, 96, 100), 32);
        assert_eq!(side(64, 192, 100), 128);
        assert_eq!(side(9999, 9999, 100), 256);
    }

    #[test]
    fn the_size_slider_makes_the_pointer_bigger_or_smaller_within_limits() {
        assert_eq!(side(32, 168, 50), 28);
        assert_eq!(side(32, 168, 200), 112);
        assert_eq!(side(32, 168, 0), 28);
        assert_eq!(side(32, 96, 50), 16);
        assert_eq!(side(256, 480, 200), 256);
        let bigger = Look {
            percent: 150,
            ..BLACK
        };
        let mut p = Pointer::new(false);
        p.step(MAC, BLACK, DESKTOP);
        assert_eq!(p.step(MAC, bigger, GAME), None);
        assert_eq!(p.step(MAC, bigger, DESKTOP), Some(Action::Draw(bigger)));
        assert_eq!(p.step(MAC, bigger, DESKTOP), None);
    }

    #[test]
    fn every_choice_survives_a_save() {
        for on in [true, false] {
            assert_eq!(parse_mac(mac_key(on)), Some(on));
        }
        // The mode that is gone still means the Mac pointer.
        assert_eq!(parse_mac("release_in_game"), Some(true));
        for c in PointerColor::ALL {
            assert_eq!(PointerColor::parse(c.key()), Some(c));
        }
        assert_eq!(parse_mac("neon"), None);
    }

    #[test]
    fn a_widget_opens_the_hand_and_carrying_anything_closes_it() {
        assert_eq!(shape(Over::Widget, false), Shape::Open);
        assert_eq!(shape(Over::Widget, true), Shape::Fist);
        assert_eq!(shape(Over::App, false), Shape::Finger);
        assert_eq!(shape(Over::App, true), Shape::Fist);
        // An icon dragged off the Dock is still carried.
        assert_eq!(shape(Over::Nothing, true), Shape::Fist);
        assert_eq!(shape(Over::Nothing, false), Shape::Arrow);
    }
}

//! A game that starts (or comes back) by switching the display mode. Its
//! window covers the screen for seconds before it is in front, and CS2 asks
//! Windows for a spot inside the work area meanwhile: with the menu bar's
//! strip still reserved it lands that much too low and every click misses.
//! Pure rules only; the caller reads the windows.

/// How long after a display change a game window is looked for.
pub const SCAN_MS: u64 = 15_000;
/// Longest wait for a game that never comes to the front.
pub const START_MS: u64 = 20_000;
/// Another window must stay in front this long before the strip comes back:
/// a popup passing by must not make Windows move the game.
pub const LEAVE_MS: u64 = 1_500;

/// A game-engine window as large as its monitor. Only the size counts: the
/// window is still the game's while it sits too low. A maximized launcher
/// (Steam is drawn with SDL too) is not a game.
pub fn covers(
    class: &str,
    window: (i32, i32),
    monitor: (i32, i32),
    maximized: bool,
    minimized: bool,
) -> bool {
    crate::gamemode::windowed_game_class(class)
        && !maximized
        && !minimized
        && monitor.0 > 0
        && monitor.1 > 0
        && window.0 >= monitor.0
        && window.1 >= monitor.1
}

/// How long the game must be in front before its window is corrected, and
/// between two tries.
pub const FIT_MS: u64 = 800;
/// Tries per visit: a game that insists on its size is left alone.
pub const FIT_TRIES: u8 = 3;

/// The window sits exactly on its monitor (`offset` from the monitor's
/// corner). Otherwise the game maps the mouse to the wrong place.
pub fn fits(offset: (i32, i32), window: (i32, i32), monitor: (i32, i32)) -> bool {
    offset == (0, 0) && window == monitor
}

/// Engines that place their window inside the work area. Other games sit
/// right with the strip reserved, so theirs is left alone.
pub fn needs_whole_screen(class: &str) -> bool {
    class == "SDL_app"
}

/// Longest wait for a game's window to be back in its place before it is
/// brought to the front anyway.
pub const PLACE_MS: u64 = 250;

/// Coming back to a minimized game: its window has to be in place before the
/// game gets the focus. CS2 switches the display mode as soon as it is in
/// front; still parked at -32000 it misses the new size, unfolds as large as
/// the desktop and every click is off. Other apps keep the usual way, and so
/// does a window that comes back maximized (Steam is drawn with SDL too).
pub fn place_before_front(class: &str, minimized: bool, back_to_maximized: bool) -> bool {
    minimized && !back_to_maximized && needs_whole_screen(class)
}

/// The window has left the spot where Windows keeps minimized windows.
pub fn in_place(corner: (i32, i32), minimized: bool) -> bool {
    !minimized && corner != (-32000, -32000)
}

/// The game window that took the screen, from its display change until it
/// closes, is minimized or gives the mode back.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    hwnd: isize,
    since_ms: u64,
    seen_front: bool,
    /// When another window came in front of the game, None while it is there.
    left_ms: Option<u64>,
    /// In front since then (or since the last correction).
    front_ms: Option<u64>,
    fit_tries: u8,
    /// This visit was written to the log.
    noted: bool,
}

impl Arrival {
    /// The game window being followed, 0 when there is none.
    pub fn window(&self) -> isize {
        self.hwnd
    }

    /// Whether windows have to be read at all: just after a display change,
    /// or while a game is followed. Otherwise an idle machine does nothing.
    pub fn looking(&self, now_ms: u64, last_change_ms: u64) -> bool {
        self.hwnd != 0 || now_ms.saturating_sub(last_change_ms) < SCAN_MS
    }

    /// `found` = the game window covering the screen now; `front` = the
    /// window in front.
    pub fn step(&mut self, now_ms: u64, last_change_ms: u64, found: Option<isize>, front: isize) {
        let recent = now_ms.saturating_sub(last_change_ms) < SCAN_MS;
        match found {
            Some(h) if h == self.hwnd => {
                if front == h {
                    self.seen_front = true;
                    if self.left_ms.take().is_some() {
                        // A new visit: tabbing out twice must not use up the tries.
                        self.fit_tries = 0;
                        self.noted = false;
                    }
                    self.front_ms.get_or_insert(now_ms);
                } else {
                    self.front_ms = None;
                    self.left_ms.get_or_insert(now_ms);
                }
            }
            Some(h) if recent && h != 0 => {
                *self = Arrival {
                    hwnd: h,
                    since_ms: now_ms,
                    seen_front: front == h,
                    left_ms: (front != h).then_some(now_ms),
                    front_ms: (front == h).then_some(now_ms),
                    fit_tries: 0,
                    noted: false,
                }
            }
            _ => *self = Arrival::default(),
        }
    }

    /// Azr must not rebuild now: the game is in front, or still loading
    /// behind. Once it has been in front, another window in front means the
    /// user left it, so the Dock and menu bar work again at once.
    pub fn holding(&self, now_ms: u64, front: isize) -> bool {
        self.hwnd != 0
            && (front == self.hwnd
                || (!self.seen_front && now_ms.saturating_sub(self.since_ms) < START_MS))
    }

    /// Whether to put the game's window exactly on its monitor now. Counts
    /// the try when it answers yes.
    pub fn fit_now(&mut self, now_ms: u64, fits: bool) -> bool {
        let settled = self
            .front_ms
            .is_some_and(|t| now_ms.saturating_sub(t) >= FIT_MS);
        if fits || !settled || self.fit_tries >= FIT_TRIES {
            return false;
        }
        self.fit_tries += 1;
        self.front_ms = Some(now_ms);
        true
    }

    /// True once per visit, when the game has settled in front: the caller logs
    /// how its window sits, so a mouse offset can be traced afterwards.
    pub fn note_now(&mut self, now_ms: u64) -> bool {
        let settled = self
            .front_ms
            .is_some_and(|t| now_ms.saturating_sub(t) >= FIT_MS);
        settled && !std::mem::replace(&mut self.noted, true)
    }

    /// The game still needs the menu bar's strip: until the user leaves it
    /// for another window. However long it loads, taking the strip back
    /// under a game that holds the screen makes it sit too low.
    pub fn wants_strip(&self, now_ms: u64, front: isize) -> bool {
        self.hwnd != 0
            && (front == self.hwnd
                || !self.seen_front
                || self
                    .left_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) < LEAVE_MS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CS2: isize = 25660;
    const CHROME: isize = 77;
    const MODE: (i32, i32) = (1600, 1200);

    #[test]
    fn cs2_is_a_game_while_it_loads_behind_another_window() {
        let mut a = Arrival::default();
        a.step(300, 0, Some(CS2), CHROME);
        assert!(a.holding(300, CHROME));
        assert!(a.holding(7_000, CHROME));
    }

    #[test]
    fn cs2_pushed_below_the_menu_bar_still_counts_as_covering() {
        // Recorded on the real machine: (0,45)-(1600,1245) on 1600x1200.
        assert!(covers("SDL_app", (1600, 1245 - 45), MODE, false, false));
    }

    #[test]
    fn steam_window_does_not_take_the_menu_bar_space() {
        assert!(!covers("SDL_app", (1280, 800), (2560, 1440), false, false));
        assert!(!covers("SDL_app", (2576, 1456), (2560, 1440), true, false));
    }

    #[test]
    fn chrome_covering_the_screen_is_not_a_game_arriving() {
        assert!(!covers("Chrome_WidgetWin_1", MODE, MODE, false, false));
    }

    #[test]
    fn only_cs2_kind_of_games_take_the_menu_bar_space() {
        assert!(needs_whole_screen("SDL_app"));
        assert!(!needs_whole_screen("UnrealWindow"), "Delta Force");
        assert!(!needs_whole_screen("RiotWindowClass"), "LoL");
    }

    #[test]
    fn leaving_cs2_gives_the_space_back_and_returning_takes_it_again() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        // Minimized: no longer covering.
        a.step(40_000, 39_900, None, CHROME);
        assert_eq!(a.window(), 0);
        assert!(!a.holding(40_000, CHROME));
        a.step(48_000, 47_900, Some(CS2), CHROME);
        assert_eq!(a.window(), CS2);
        assert!(a.holding(48_000, CHROME));
    }

    #[test]
    fn a_game_that_never_comes_to_the_front_stops_blocking_the_dock() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CHROME);
        assert!(a.holding(START_MS - 1, CHROME));
        assert!(!a.holding(START_MS, CHROME));
    }

    #[test]
    fn switching_from_the_game_to_chrome_frees_the_dock_at_once() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        a.step(1_000, 0, Some(CS2), CHROME);
        assert!(!a.holding(1_000, CHROME));
        assert!(a.holding(1_100, CS2), "back in front");
    }

    #[test]
    fn windows_are_only_searched_just_after_a_display_change() {
        let mut a = Arrival::default();
        assert!(a.looking(100, 0));
        assert!(!a.looking(SCAN_MS, 0), "idle machine: no polling");
        a.step(100, 0, Some(CS2), CS2);
        assert!(a.looking(600_000, 0), "the game is watched until it leaves");
    }

    #[test]
    fn a_window_found_long_after_the_change_is_ignored() {
        let mut a = Arrival::default();
        a.step(SCAN_MS, 0, Some(CS2), CS2);
        assert_eq!(a.window(), 0);
    }

    #[test]
    fn odd_monitor_sizes_never_match() {
        assert!(!covers("SDL_app", (0, 0), (0, 0), false, false));
        assert!(!covers("SDL_app", (1600, 1200), (-1, 1200), false, false));
        assert!(!covers("SDL_app", MODE, MODE, false, true), "minimized");
    }

    #[test]
    fn chrome_in_front_of_borderless_cs2_gets_its_menu_bar_space_back() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        assert!(a.wants_strip(0, CS2));
        a.step(30_000, 0, Some(CS2), CHROME);
        assert!(a.wants_strip(30_000, CHROME), "a popup may pass by");
        a.step(30_000 + LEAVE_MS, 0, Some(CS2), CHROME);
        assert!(!a.wants_strip(30_000 + LEAVE_MS, CHROME));
        a.step(60_000, 0, Some(CS2), CS2);
        assert!(a.wants_strip(60_000, CS2), "back in the game");
    }

    #[test]
    fn a_passing_popup_does_not_move_the_game() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        a.step(1_000, 0, Some(CS2), CHROME);
        a.step(1_200, 0, Some(CS2), CS2);
        a.step(9_000, 0, Some(CS2), CHROME);
        assert!(a.wants_strip(9_100, CHROME), "each visit counts anew");
    }

    #[test]
    fn cs2_loading_for_a_long_time_keeps_the_whole_screen() {
        // Recorded on the real machine: the strip came back after 20 s while
        // CS2 still held its display mode, and the game sat 45 px too low.
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CHROME);
        a.step(START_MS, 0, Some(CS2), CHROME);
        assert!(a.wants_strip(START_MS, CHROME));
        assert!(a.wants_strip(START_MS * 10, CHROME));
        assert!(!Arrival::default().wants_strip(0, 0), "no game at all");
    }

    #[test]
    fn cs2_coming_back_at_the_desktop_size_is_fitted_to_its_mode() {
        // Recorded: 2560x1440 at (0,0) on a 1600x1200 screen, clicks 1.6x off.
        assert!(!fits((0, 0), (2560, 1440), MODE));
        assert!(!fits((0, 45), MODE, MODE), "pushed below the menu bar");
        assert!(fits((0, 0), MODE, MODE));
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        assert!(!a.fit_now(FIT_MS - 1, false), "the game may still settle");
        assert!(a.fit_now(FIT_MS, false));
        assert!(!a.fit_now(FIT_MS + 1, false), "one try at a time");
    }

    #[test]
    fn cs2_gets_the_focus_only_after_its_window_is_back_in_place() {
        // Recorded 28/12: the visits with the mouse off had the game in front
        // at (-32000,-32000), no longer minimized; the good one at (0,0).
        assert!(!in_place((-32000, -32000), false), "02:06:06 mouse off");
        assert!(!in_place((-32000, -32000), true), "still minimized");
        assert!(in_place((0, 0), false), "02:06:30 mouse right");
    }

    #[test]
    fn a_game_on_a_screen_to_the_left_counts_as_in_place() {
        assert!(in_place((-2560, 0), false));
        assert!(in_place((-5120, -1440), false));
    }

    #[test]
    fn alt_tab_back_to_minimized_cs2_places_its_window_first() {
        assert!(place_before_front("SDL_app", true, false));
        assert!(
            !place_before_front("SDL_app", false, false),
            "nothing to restore"
        );
    }

    #[test]
    fn maximized_steam_minimized_and_reopened_stays_maximized() {
        assert!(!place_before_front("SDL_app", true, true));
    }

    #[test]
    fn docker_chrome_and_other_games_come_back_the_usual_way() {
        for class in ["Chrome_WidgetWin_1", "UnrealWindow", "RiotWindowClass", ""] {
            assert!(!place_before_front(class, true, false), "{class}");
        }
    }

    #[test]
    fn a_game_that_fits_is_never_touched() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        assert!(!a.fit_now(60_000, true));
    }

    #[test]
    fn a_game_behind_another_window_is_not_resized() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        a.step(100, 0, Some(CS2), CHROME);
        assert!(!a.fit_now(60_000, false));
    }

    #[test]
    fn tabbing_out_of_cs2_again_and_again_still_fixes_the_mouse() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        for visit in 0..5u64 {
            let t = visit * 60_000;
            a.step(t, 0, Some(CS2), CS2);
            for n in 1..=FIT_TRIES as u64 {
                assert!(a.fit_now(t + n * FIT_MS, false), "visit {visit} try {n}");
            }
            assert!(!a.fit_now(t + 30_000, false), "three tries per visit");
            a.step(t + 40_000, 0, Some(CS2), CHROME);
        }
    }

    #[test]
    fn each_visit_to_the_game_is_logged_once() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        assert!(!a.note_now(FIT_MS - 1));
        assert!(a.note_now(FIT_MS));
        assert!(!a.note_now(FIT_MS * 2));
        a.step(10_000, 0, Some(CS2), CHROME);
        a.step(20_000, 0, Some(CS2), CS2);
        assert!(a.note_now(20_000 + FIT_MS));
    }

    #[test]
    fn a_game_that_insists_on_its_size_is_left_alone() {
        let mut a = Arrival::default();
        a.step(0, 0, Some(CS2), CS2);
        let tries = (0..100).filter(|n| a.fit_now(n * FIT_MS, false)).count();
        assert_eq!(tries, FIT_TRIES as usize);
    }
}

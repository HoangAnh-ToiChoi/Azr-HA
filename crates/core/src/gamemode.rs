//! Game mode: while a game runs, Stage keeps its hands off every window.
//! Pure rules only; the app feeds in signals of the foreground window.

/// Folders where game launchers install games (lower case).
const LIBRARIES: &[&str] = &[
    "\\steamapps\\common\\",
    "\\riot games\\",
    "\\epic games\\",
    "\\xboxgames\\",
    "\\ea games\\",
    "\\ubisoft game launcher\\games\\",
    "\\battle.net\\",
];

/// Launchers and clients live in those folders but stay open after the match.
fn is_launcher(file: &str) -> bool {
    matches!(
        file,
        "steam.exe"
            | "epicgameslauncher.exe"
            | "riotclientservices.exe"
            | "riot client.exe"
            | "battle.net.exe"
            | "eadesktop.exe"
            | "ubisoftconnect.exe"
    ) || file.starts_with("leagueclient")
}

/// S5: the exe sits under a game library and is not a launcher itself.
pub fn in_game_library(exe_path: &str) -> bool {
    let path = exe_path.replace('/', "\\").to_ascii_lowercase();
    let file = path.rsplit('\\').next().unwrap_or(&path);
    !is_launcher(file) && LIBRARIES.iter().any(|l| path.contains(l))
}

/// Evidence about the foreground window, one flag per signal.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signals {
    /// S1: Windows' own game list knows this exe.
    pub windows_list: bool,
    /// S2: cursor clipped to a rect inside the window.
    pub cursor_clipped: bool,
    /// S3: cursor hidden.
    pub cursor_hidden: bool,
    /// S4: fullscreen state machine says exclusive game.
    pub exclusive: bool,
    /// S5: exe under a game library.
    pub game_library: bool,
}

impl Signals {
    /// The Windows game list is strong evidence on its own, so it weighs 2.
    pub fn score(&self) -> u32 {
        2 * self.windows_list as u32
            + self.cursor_clipped as u32
            + self.cursor_hidden as u32
            + self.game_library as u32
    }

    /// Names of the signals that fired, for the log ("S1,S2").
    pub fn labels(&self) -> String {
        let all = [
            (self.windows_list, "S1"),
            (self.cursor_clipped, "S2"),
            (self.cursor_hidden, "S3"),
            (self.exclusive, "S4"),
            (self.game_library, "S5"),
        ];
        let v: Vec<&str> = all.iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
        v.join(",")
    }
}

/// Never a browser; exclusive fullscreen alone is enough; otherwise the window
/// must cover its monitor and score at least 2.
/// S4: the window is the one the fullscreen machine calls an exclusive game
/// AND it draws with Direct3D now. A busy launcher that covers the screen for
/// a moment (LeagueClientUx loading) is not enough on its own.
pub fn exclusive_signal(is_exclusive_window: bool, d3d: bool) -> bool {
    is_exclusive_window && d3d
}

pub fn is_game(s: &Signals, covers_monitor: bool, is_browser: bool) -> bool {
    if is_browser {
        return false;
    }
    s.exclusive || (covers_monitor && s.score() >= 2)
}

/// Exe paths already judged to be games this session (instant on re-launch).
#[derive(Default, Debug, Clone)]
pub struct Judged(std::collections::HashSet<String>);

impl Judged {
    pub fn remember(&mut self, exe_path: &str) {
        self.0.insert(exe_path.to_ascii_lowercase());
    }

    pub fn is_known(&self, exe_path: &str) -> bool {
        self.0.contains(&exe_path.to_ascii_lowercase())
    }
}

/// The game processes seen so far. Game mode is on while any of them lives.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct GameSession {
    pids: Vec<u32>,
}

impl GameSession {
    pub fn mark(&mut self, pid: u32) {
        if pid != 0 && !self.pids.contains(&pid) {
            self.pids.push(pid);
        }
    }

    pub fn is_marked(&self, pid: u32) -> bool {
        self.pids.contains(&pid)
    }

    /// Forgets the processes that exited. Returns the new state of game mode.
    pub fn refresh(&mut self, alive: impl Fn(u32) -> bool) -> bool {
        self.pids.retain(|p| alive(*p));
        self.active()
    }

    pub fn active(&self) -> bool {
        !self.pids.is_empty()
    }

    pub fn clear(&mut self) {
        self.pids.clear();
    }
}

/// Stage is frozen only when the user asked for it and a game is running.
pub fn stage_is_paused(setting_on: bool, game_mode: bool) -> bool {
    setting_on && game_mode
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAGUE: &str = r"C:\Riot Games\League of Legends\Game\League of Legends.exe";

    fn sig(f: impl FnOnce(&mut Signals)) -> Signals {
        let mut s = Signals::default();
        f(&mut s);
        s
    }

    #[test]
    fn league_match_window_is_a_game_by_clip_and_library() {
        let s = sig(|s| {
            s.cursor_clipped = true;
            s.game_library = in_game_library(LEAGUE);
        });
        assert!(s.game_library);
        assert!(is_game(&s, true, false));
        assert_eq!(s.labels(), "S2,S5");
    }

    #[test]
    fn steam_launcher_is_not_a_game() {
        for p in [
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\Riot Games\Riot Client\RiotClientServices.exe",
            r"C:\Riot Games\League of Legends\LeagueClientUx.exe",
            r"C:\Program Files\Epic Games\Launcher\EpicGamesLauncher.exe",
            r"C:\Program Files (x86)\Battle.net\Battle.net.exe",
        ] {
            assert!(!in_game_library(p), "{p}");
        }
        assert!(in_game_library(
            r"D:\SteamLibrary\steamapps\common\Foooo.exe"
        ));
        // launcher: a covering window with only the cursor clipped is still one signal.
        assert!(!is_game(&sig(|s| s.cursor_clipped = true), true, false));
    }

    #[test]
    fn chrome_fullscreen_video_is_never_a_game() {
        let all = Signals {
            windows_list: true,
            cursor_clipped: true,
            cursor_hidden: true,
            exclusive: true,
            game_library: true,
        };
        assert!(!is_game(&all, true, true));
    }

    #[test]
    fn windowed_app_with_clipped_cursor_is_not_a_game_unless_fullscreen() {
        let s = sig(|s| {
            s.cursor_clipped = true;
            s.game_library = true;
        });
        assert!(!is_game(&s, false, false));
        assert!(is_game(&s, true, false));
    }

    #[test]
    fn lol_client_busy_loading_fullscreen_is_not_a_game() {
        // LeagueClientUx briefly covered the screen while busy (no Direct3D):
        // it turned game mode on for as long as the client stayed open.
        assert!(!exclusive_signal(true, false));
        assert!(exclusive_signal(true, true));
        assert!(!exclusive_signal(false, true));
    }

    #[test]
    fn exclusive_d3d_alone_is_a_game() {
        let s = sig(|s| s.exclusive = true);
        assert!(is_game(&s, false, false));
        assert!(!is_game(&Signals::default(), true, false));
    }

    #[test]
    fn windows_game_list_plus_fullscreen_is_a_game() {
        let s = sig(|s| s.windows_list = true);
        assert!(is_game(&s, true, false));
        assert!(!is_game(&s, false, false));
    }

    #[test]
    fn judged_exes_are_remembered_for_relaunch() {
        let mut j = Judged::default();
        assert!(!j.is_known(LEAGUE));
        j.remember(LEAGUE);
        assert!(j.is_known(&LEAGUE.to_ascii_uppercase()));
    }

    #[test]
    fn game_mode_stays_on_while_any_game_process_lives() {
        let mut s = GameSession::default();
        assert!(!s.active());
        s.mark(10);
        s.mark(20);
        s.mark(20);
        assert!(s.refresh(|p| p == 20));
        assert!(s.is_marked(20) && !s.is_marked(10));
        assert!(!s.refresh(|_| false));
    }

    #[test]
    fn stage_is_paused_in_game_mode() {
        assert!(stage_is_paused(true, true));
        assert!(!stage_is_paused(true, false));
        assert!(!stage_is_paused(false, true));
    }
}

/// One key as the admin helper sees it (Azr itself hears no keys while a
/// program running as administrator, such as a Garena game, is in front).
#[derive(Clone, Copy, Debug, Default)]
pub struct RelayKey {
    pub tab: bool,
    pub alt_key: bool,
    pub esc: bool,
    pub down: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

/// What the helper does with that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relay {
    /// Let it through untouched.
    Pass,
    /// Eat it (Windows must not see it).
    Swallow,
    /// Eat it and open / step Azr's switcher.
    Step { backwards: bool },
    /// Let it through and pick the selected window.
    Accept,
    /// Eat it and close the switcher without switching.
    Cancel,
}

/// Switch state the helper keeps between keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RelayState {
    pub switching: bool,
    pub tab_held: bool,
}

/// The helper's rule. It acts only while an administrator program is in
/// front; otherwise Azr's own key hook hears the keys and handles them.
pub fn admin_relay(key: RelayKey, admin_in_front: bool, state: &mut RelayState) -> Relay {
    // The release of a Tab we ate is eaten too, wherever the focus went.
    if key.tab && !key.down && state.tab_held {
        state.tab_held = false;
        return Relay::Swallow;
    }
    if !admin_in_front {
        if key.alt_key && !key.down {
            state.switching = false;
        }
        return Relay::Pass;
    }
    if key.tab && key.down && key.alt && !key.ctrl {
        state.switching = true;
        if state.tab_held {
            return Relay::Swallow; // key repeat while Tab is held
        }
        state.tab_held = true;
        return Relay::Step {
            backwards: key.shift,
        };
    }
    if key.esc && key.down && state.switching {
        state.switching = false;
        return Relay::Cancel;
    }
    if key.alt_key && !key.down && state.switching {
        state.switching = false;
        return Relay::Accept;
    }
    Relay::Pass
}

#[cfg(test)]
mod admin_relay_tests {
    use super::*;

    fn tab(down: bool) -> RelayKey {
        RelayKey {
            tab: true,
            down,
            alt: true,
            ..Default::default()
        }
    }
    fn alt_up() -> RelayKey {
        RelayKey {
            alt_key: true,
            ..Default::default()
        }
    }

    #[test]
    fn alt_tab_in_an_admin_game_opens_azr_switcher_not_windows() {
        let mut s = RelayState::default();
        assert_eq!(
            admin_relay(tab(true), true, &mut s),
            Relay::Step { backwards: false }
        );
        assert_eq!(admin_relay(tab(false), true, &mut s), Relay::Swallow);
    }

    #[test]
    fn holding_tab_does_not_race_through_every_window() {
        let mut s = RelayState::default();
        admin_relay(tab(true), true, &mut s);
        assert_eq!(admin_relay(tab(true), true, &mut s), Relay::Swallow);
        admin_relay(tab(false), true, &mut s);
        assert_eq!(
            admin_relay(tab(true), true, &mut s),
            Relay::Step { backwards: false }
        );
    }

    #[test]
    fn releasing_alt_in_the_game_picks_the_window() {
        let mut s = RelayState::default();
        admin_relay(tab(true), true, &mut s);
        admin_relay(tab(false), true, &mut s);
        assert_eq!(admin_relay(alt_up(), true, &mut s), Relay::Accept);
        assert_eq!(admin_relay(alt_up(), true, &mut s), Relay::Pass);
    }

    #[test]
    fn escape_closes_the_switcher_and_stays_in_the_game() {
        let mut s = RelayState::default();
        admin_relay(tab(true), true, &mut s);
        let esc = RelayKey {
            esc: true,
            down: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(admin_relay(esc, true, &mut s), Relay::Cancel);
    }

    #[test]
    fn once_azr_has_the_focus_the_helper_steps_aside() {
        let mut s = RelayState::default();
        admin_relay(tab(true), true, &mut s);
        // Azr's switcher took the focus: Azr's own hook hears the rest.
        assert_eq!(admin_relay(tab(false), false, &mut s), Relay::Swallow);
        assert_eq!(admin_relay(tab(true), false, &mut s), Relay::Pass);
        assert_eq!(admin_relay(alt_up(), false, &mut s), Relay::Pass);
        assert!(!s.switching);
    }

    #[test]
    fn keys_in_normal_apps_are_left_to_azr() {
        let mut s = RelayState::default();
        assert_eq!(admin_relay(tab(true), false, &mut s), Relay::Pass);
    }

    #[test]
    fn ctrl_alt_tab_and_plain_escape_stay_with_windows_and_the_game() {
        let mut s = RelayState::default();
        let ctrl = RelayKey {
            ctrl: true,
            ..tab(true)
        };
        assert_eq!(admin_relay(ctrl, true, &mut s), Relay::Pass);
        let esc = RelayKey {
            esc: true,
            down: true,
            ..Default::default()
        };
        assert_eq!(admin_relay(esc, true, &mut s), Relay::Pass);
    }
}

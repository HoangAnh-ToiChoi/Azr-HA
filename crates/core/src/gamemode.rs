//! Game mode: while a game runs, Stage keeps its hands off every window.
//! Pure rules only. A game is a window in exclusive fullscreen drawing with
//! Direct3D; game mode lasts until that process exits.

/// S4: the window is the one the fullscreen machine calls an exclusive game
/// AND it draws with Direct3D now. A busy launcher that covers the screen for
/// a moment (LeagueClientUx loading) is not enough on its own.
pub fn exclusive_signal(is_exclusive_window: bool, d3d: bool) -> bool {
    is_exclusive_window && d3d
}

/// Windows' own surfaces: the Alt+Tab view, the taskbar, the desktop, Task
/// Manager, and Start or search (a CoreWindow of the shell's own hosts; a
/// Game Pass game also draws in a CoreWindow, so the exe decides). They cover
/// the screen during a match (Alt+Tab while the game still hides and clips the
/// cursor) but are never a game: explorer.exe never exits, so as "the game"
/// it kept game mode on after the match.
pub fn shell_window(class: &str, exe_file: &str) -> bool {
    match class {
        "XamlExplorerHostIslandWindow"
        | "MultitaskingViewFrame"
        | "ForegroundStaging"
        | "TaskManagerWindow"
        | "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "Progman"
        | "WorkerW" => true,
        "Windows.UI.Core.CoreWindow" => {
            let f = exe_file.to_ascii_lowercase();
            matches!(
                f.as_str(),
                "startmenuexperiencehost.exe"
                    | "searchhost.exe"
                    | "searchapp.exe"
                    | "shellexperiencehost.exe"
                    | "explorer.exe"
            )
        }
        _ => false,
    }
}

/// Game mode starts only for a window in exclusive fullscreen drawing with
/// Direct3D (`exclusive_signal`) that is not a browser; the caller has
/// already left out Windows' own surfaces (`shell_window`).
pub fn starts_game(exclusive: bool, front_class: &str) -> bool {
    exclusive && !browser_like(front_class)
}

/// Common rendering window classes used by games that start directly in a
/// windowed/borderless mode, before Windows reports exclusive fullscreen.
/// Keep this allowlist narrow so ordinary maximized applications stay managed.
pub const GAME_CLASSES: [&str; 5] = [
    "RiotWindowClass",
    "UnityWndClass",
    "UnrealWindow",
    "SDL_app",
    "GLFW30",
];

pub fn windowed_game_class(class: &str) -> bool {
    GAME_CLASSES.contains(&class)
}

/// A game-engine window that fills the screen (borderless fullscreen) before
/// Windows reports exclusive fullscreen. Filling the screen is required: a
/// launcher drawn with the same engine (Steam's window is an SDL_app) is not
/// a game, or game mode would stay on, with Stage off, while it runs.
pub fn windowed_game(class: &str, fills_screen: bool) -> bool {
    fills_screen && windowed_game_class(class)
}

/// Steam draws its own windows with a game engine (Big Picture covers the
/// screen) and stays running: remembered as a game, it kept Stage off.
pub fn game_launcher(exe: &str) -> bool {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or("");
    ["steam.exe", "steamwebhelper.exe"]
        .iter()
        .any(|l| file.eq_ignore_ascii_case(l))
}

/// Whether `pid` is a game Stage must leave alone: the detected fullscreen
/// game, or one seen taking the screen that is not in front yet.
pub fn game_process(pid: u32, detected: u32, arrived: u32) -> bool {
    pid != 0 && (pid == detected || pid == arrived)
}

/// Chromium/Electron (Chrome, Discord, Claude) and Firefox. Windows'
/// fullscreen flag lags after Alt+Tab, so one of these can be in front while
/// it still reads "D3D fullscreen"; it must never become the game.
pub fn browser_like(class: &str) -> bool {
    matches!(
        class,
        "Chrome_WidgetWin_1"
            | "MozillaWindowClass"
            | "CabinetWClass"
            | "CASCADIA_HOSTING_WINDOW_CLASS"
    )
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

    #[test]
    fn only_an_exclusive_d3d_window_starts_game_mode() {
        assert!(starts_game(exclusive_signal(true, true), "RiotWindowClass"));
        // LeagueClientUx covering the screen while busy loading: no Direct3D.
        assert!(!starts_game(exclusive_signal(true, false), "RCLIENT"));
        // A borderless or maximized window is not a game any more.
        assert!(!starts_game(
            exclusive_signal(false, true),
            "Chrome_WidgetWin_1"
        ));
    }

    #[test]
    fn common_windowed_game_classes_are_recognized_without_matching_browsers() {
        for class in [
            "RiotWindowClass",
            "UnityWndClass",
            "UnrealWindow",
            "SDL_app",
            "GLFW30",
        ] {
            assert!(windowed_game_class(class), "{class}");
        }
        for class in ["Chrome_WidgetWin_1", "MozillaWindowClass", "CabinetWClass"] {
            assert!(!windowed_game_class(class), "{class}");
        }
    }

    #[test]
    fn alt_tab_view_during_a_match_is_never_taken_for_a_game() {
        for class in [
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "Windows.UI.Core.CoreWindow",
            "TaskManagerWindow",
            "Shell_TrayWnd",
            "Progman",
            "WorkerW",
        ] {
            assert!(shell_window(class, "explorer.exe"), "{class}");
        }
    }

    #[test]
    fn alt_tab_to_chrome_while_windows_still_says_fullscreen_is_not_a_game() {
        // Windows' D3D-fullscreen flag lags a moment after Alt+Tab: Chrome,
        // Discord or Claude in front then must not keep game mode on.
        for class in ["Chrome_WidgetWin_1", "MozillaWindowClass"] {
            assert!(!starts_game(true, class), "{class}");
        }
    }

    #[test]
    fn a_game_pass_game_in_fullscreen_is_still_a_game() {
        // UWP games draw in a CoreWindow, like Start; only the exe tells them apart.
        assert!(!shell_window("Windows.UI.Core.CoreWindow", "GameApp.exe"));
        assert!(starts_game(true, "ApplicationFrameWindow"));
        assert!(shell_window(
            "Windows.UI.Core.CoreWindow",
            "StartMenuExperienceHost.exe"
        ));
        assert!(shell_window("Windows.UI.Core.CoreWindow", "searchhost.exe"));
    }

    #[test]
    fn chrome_never_becomes_the_fullscreen_game() {
        assert!(browser_like("Chrome_WidgetWin_1"));
        assert!(!browser_like("RiotWindowClass"));
    }

    /// File Explorer never quits: taken for a game once, it stayed one until
    /// Azr was restarted, without dots and with the typing switched to English.
    #[test]
    fn f11_in_file_explorer_or_the_terminal_is_no_game() {
        assert!(browser_like("CabinetWClass"));
        assert!(browser_like("CASCADIA_HOSTING_WINDOW_CLASS"));
    }

    #[test]
    fn the_alt_tab_view_never_becomes_the_fullscreen_game() {
        assert!(shell_window("XamlExplorerHostIslandWindow", "explorer.exe"));
        assert!(shell_window("Progman", "explorer.exe"));
        assert!(!shell_window("RiotWindowClass", "League of Legends.exe"));
    }

    #[test]
    fn explorer_never_keeps_game_mode_on() {
        // LoL (pid 27776) in a match, Alt+Tab shows explorer's view (pid 12924),
        // then the match ends: game mode ends with the game.
        let mut s = GameSession::default();
        // The fullscreen poll treats shell windows as nothing in front, so
        // only the game reaches `starts_game`.
        for (pid, class, exe) in [
            (27776, "RiotWindowClass", "League of Legends.exe"),
            (12924, "XamlExplorerHostIslandWindow", "explorer.exe"),
        ] {
            if !shell_window(class, exe) && starts_game(true, class) {
                s.mark(pid);
            }
        }
        let explorer_alive = |p: u32| p == 12924;
        assert!(!s.refresh(explorer_alive));
    }

    #[test]
    fn game_mode_ends_when_the_game_process_exits() {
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

    #[test]
    fn steam_window_is_not_a_game() {
        // Steam's own window is an SDL_app too, but it does not fill the screen.
        assert!(!windowed_game("SDL_app", false));
    }

    #[test]
    fn a_borderless_unreal_game_filling_the_screen_is_a_game() {
        assert!(windowed_game("UnrealWindow", true));
        assert!(windowed_game("SDL_app", true));
    }

    #[test]
    fn a_maximized_browser_is_never_a_game() {
        assert!(!windowed_game("Chrome_WidgetWin_1", true));
    }

    #[test]
    fn cs2_loading_behind_claude_is_never_sent_to_the_strip() {
        // Not detected as the fullscreen game yet, only seen covering.
        assert!(game_process(25660, 0, 25660));
        assert!(game_process(25660, 25660, 0), "detected the usual way");
        assert!(!game_process(77, 25660, 25660), "Claude stays managed");
        assert!(!game_process(0, 0, 0), "a dead window is no game");
    }

    #[test]
    fn steam_big_picture_is_not_remembered_as_a_game() {
        assert!(game_launcher(
            r"D:\Steam\bin\cef\cef.win64\steamwebhelper.exe"
        ));
        assert!(game_launcher(r"d:\steam\STEAM.EXE"));
        assert!(!game_launcher(r"D:\Steam\steamapps\common\cs2\cs2.exe"));
        assert!(!game_launcher(""), "unreadable path: judged by its window");
    }
}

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
pub fn windowed_game_class(class: &str) -> bool {
    matches!(
        class,
        "RiotWindowClass" | "UnityWndClass" | "UnrealWindow" | "SDL_app" | "GLFW30"
    )
}

/// Chromium/Electron (Chrome, Discord, Claude) and Firefox. Windows'
/// fullscreen flag lags after Alt+Tab, so one of these can be in front while
/// it still reads "D3D fullscreen"; it must never become the game.
pub fn browser_like(class: &str) -> bool {
    matches!(class, "Chrome_WidgetWin_1" | "MozillaWindowClass")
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

/// What Azr does with the Windows taskbar. Windows 11 draws its own volume
/// and brightness bar through the taskbar; with the bar hidden and parked
/// off-screen that bar cannot show, so during a game it is left to Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarMode {
    /// Azr hides it fully (parked off-screen), as always.
    Hidden,
    /// Plain Windows auto-hide: Azr keeps hands off, the OSD can show.
    AutoHideOnly,
    /// Azr never hid it, so there is nothing to manage.
    Untouched,
}

pub fn taskbar_mode(takeover_hidden: bool, game_active: bool) -> TaskbarMode {
    match (takeover_hidden, game_active) {
        (false, _) => TaskbarMode::Untouched,
        (true, true) => TaskbarMode::AutoHideOnly,
        (true, false) => TaskbarMode::Hidden,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn during_a_game_the_taskbar_is_left_to_windows_so_its_volume_bar_shows() {
        assert_eq!(taskbar_mode(true, true), TaskbarMode::AutoHideOnly);
    }

    #[test]
    fn after_the_game_azr_hides_the_taskbar_again() {
        assert_eq!(taskbar_mode(true, false), TaskbarMode::Hidden);
    }

    #[test]
    fn azr_never_touches_a_taskbar_it_did_not_hide() {
        assert_eq!(taskbar_mode(false, true), TaskbarMode::Untouched);
        assert_eq!(taskbar_mode(false, false), TaskbarMode::Untouched);
    }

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
}

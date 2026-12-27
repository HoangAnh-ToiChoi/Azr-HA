//! Pure rules for Windows' own volume/brightness bar while Azr draws its own.
//! Swallowing the volume key keeps Windows' bar away, but a level changed any
//! other way (touchpad, headset, an app running as administrator) never goes
//! through the key hook: both bars came up together.

/// How long after a level change a Windows bar still belongs to that change.
pub const LEVEL_CHANGE_MS: u64 = 1_000;

/// Is this window Windows' small level bar? Explorer uses the same class for
/// Alt+Tab and Task View, which are large and take the keyboard.
/// `size` and `monitor` are (width, height).
pub fn is_level_bar(class: &str, no_activate: bool, size: (i32, i32), monitor: (i32, i32)) -> bool {
    class == "XamlExplorerHostIslandWindow"
        && no_activate
        && size.0 > 0
        && size.1 > 0
        && size.0 * 2 <= monitor.0
        && size.1 * 4 <= monitor.1
}

/// Hide Windows' bar only when Azr shows its own for the same change. A game
/// keeps Windows' bar, and other Windows notices (airplane mode) are left alone.
pub fn hide_windows_bar(azr_draws: bool, game: bool, since_level_change: Option<u64>) -> bool {
    azr_draws && !game && since_level_change.is_some_and(|ms| ms <= LEVEL_CHANGE_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "XamlExplorerHostIslandWindow";
    const SCREEN: (i32, i32) = (2560, 1440);

    #[test]
    fn volume_changed_without_a_key_shows_only_azrs_bar() {
        // Sizes measured on Windows 11 at 175 %: when shown, then settled.
        assert!(is_level_bar(HOST, true, (296, 106), SCREEN));
        assert!(is_level_bar(HOST, true, (411, 110), SCREEN));
        assert!(hide_windows_bar(true, false, Some(0)));
        assert!(hide_windows_bar(true, false, Some(LEVEL_CHANGE_MS)));
    }

    #[test]
    fn during_a_game_windows_bar_is_never_hidden() {
        assert!(!hide_windows_bar(true, true, Some(0)));
    }

    #[test]
    fn windows_bar_stays_when_azr_draws_none() {
        assert!(!hide_windows_bar(false, false, Some(0)));
    }

    #[test]
    fn other_windows_notices_are_left_alone() {
        // Airplane mode: same window, but no level changed.
        assert!(!hide_windows_bar(true, false, None));
        assert!(!hide_windows_bar(true, false, Some(LEVEL_CHANGE_MS + 1)));
    }

    #[test]
    fn alt_tab_and_task_view_are_not_the_level_bar() {
        assert!(!is_level_bar(HOST, true, SCREEN, SCREEN));
        assert!(!is_level_bar(HOST, false, (411, 110), SCREEN));
        assert!(!is_level_bar(HOST, true, (1300, 110), SCREEN));
        assert!(!is_level_bar("Shell_TrayWnd", true, (411, 110), SCREEN));
    }

    #[test]
    fn a_window_without_a_size_or_monitor_is_not_the_level_bar() {
        assert!(!is_level_bar(HOST, true, (0, 0), SCREEN));
        assert!(!is_level_bar(HOST, true, (411, 110), (0, 0)));
    }

    #[test]
    fn small_screens_still_recognise_the_bar() {
        assert!(is_level_bar(HOST, true, (235, 63), (1024, 768)));
        assert!(is_level_bar(HOST, true, (411, 110), (1080, 2400)));
    }
}

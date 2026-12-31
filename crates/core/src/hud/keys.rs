//! Pure rules for the custom volume popup and Win+A: which keys Azr takes over, and where the popup sits.

pub const VK_VOLUME_MUTE: u32 = 0xAD;
pub const VK_VOLUME_DOWN: u32 = 0xAE;
pub const VK_VOLUME_UP: u32 = 0xAF;
pub const VK_A: u32 = 0x41;
pub const VK_V: u32 = 0x56;
pub const VK_P: u32 = 0x50;
pub const VK_X: u32 = 0x58;
/// Windows moves the volume by 2% per key press.
pub const VOLUME_STEP_PERCENT: i32 = 2;
/// Space between the island and the popup, in dp.
pub const POPUP_GAP_DP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Leave the key to Windows.
    PassThrough,
    /// Swallow the key and move the volume by this many steps.
    Step(i8),
    /// Swallow the key and toggle mute.
    ToggleMute,
}

/// Volume keys belong to Azr only when the custom popup is on and no game is running.
pub fn volume_key_action(vk: u32, hud_custom: bool, game_active: bool) -> KeyAction {
    if !hud_custom || game_active {
        return KeyAction::PassThrough;
    }
    match vk {
        VK_VOLUME_UP => KeyAction::Step(1),
        VK_VOLUME_DOWN => KeyAction::Step(-1),
        VK_VOLUME_MUTE => KeyAction::ToggleMute,
        _ => KeyAction::PassThrough,
    }
}

/// Is the volume popup a game's business (leave it to Windows)? A browser or
/// Electron window covering the screen is video or F11, not a game; any other
/// covering window is still treated as a game, borderless ones included.
pub fn game_keeps_windows_popup(
    game_session: bool,
    exclusive: bool,
    game_window: bool,
    covers_screen: bool,
    class: &str,
) -> bool {
    game_session
        || exclusive
        || game_window
        || (covers_screen && !crate::gamemode::browser_like(class))
}

/// New volume (0..=1) after `steps` key presses, snapped to whole percents like Windows.
pub fn stepped_level(level: f32, steps: i8) -> f32 {
    let now = (level.clamp(0.0, 1.0) * 100.0).round() as i32;
    let next = (now + steps as i32 * VOLUME_STEP_PERCENT).clamp(0, 100);
    next as f32 / 100.0
}

/// How long a level asked by a key press stands in for the device's own value:
/// the audio thread applies it asynchronously.
pub const LEVEL_FRESH_MS: u32 = 150;

/// `(level, muted)` to show and to build the next key press on. `asked` is the
/// level a key press asked for and how many ms ago; until Windows confirms it
/// the device still reports the previous one, which made the bar step back.
pub fn shown_volume(asked: Option<(f32, u32)>, device: f32, muted: bool) -> (f32, bool) {
    match asked {
        // Setting a level above zero also unmutes.
        Some((level, age)) if age < LEVEL_FRESH_MS => (level, muted && level <= 0.0),
        _ => (device, muted),
    }
}

/// What a Win+key press should do instead of the Windows default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combo {
    None,
    ControlCenter,
    Clipboard,
    Sound,
    Projection,
    PowerMenu,
}

/// Modifier keys held besides Win.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Settings that enable the Win-key combos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComboCfg {
    pub win_a_cc: bool,
    pub win_v_azr: bool,
    pub win_p_azr: bool,
    pub win_x_azr: bool,
}

/// Is the key left to Windows because of what fills the screen? A game takes
/// them all. Over a slideshow or a video only Win+P and Win+X matter: Windows'
/// own panels can show there, Azr's cannot.
pub fn left_to_windows(vk: u32, game: bool, fullscreen: bool) -> bool {
    game || (fullscreen && matches!(vk, VK_P | VK_X))
}

/// Win+A opens the Control Center; Win+V the clipboard history; Ctrl+Win+V the Sound panel.
/// Anything else, a fullscreen game, or a disabled setting is left to Windows.
pub fn win_combo_action(
    vk: u32,
    win_held: bool,
    mods: Mods,
    cfg: ComboCfg,
    game_active: bool,
) -> Combo {
    if game_active || !win_held || mods.alt || mods.shift {
        return Combo::None;
    }
    match vk {
        VK_A if cfg.win_a_cc && !mods.ctrl => Combo::ControlCenter,
        VK_V if cfg.win_v_azr && mods.ctrl => Combo::Sound,
        VK_V if cfg.win_v_azr => Combo::Clipboard,
        VK_P if cfg.win_p_azr && !mods.ctrl => Combo::Projection,
        VK_X if cfg.win_x_azr && !mods.ctrl => Combo::PowerMenu,
        _ => Combo::None,
    }
}

/// Top-left of the popup: centred on the screen, `POPUP_GAP_DP` below the island.
pub fn hud_top_center(screen_w: i32, box_w: i32, island_bottom: i32, dpi: f32) -> (i32, i32) {
    (
        (screen_w - box_w) / 2,
        island_bottom + (POPUP_GAP_DP * dpi).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn during_a_game_the_volume_popup_stays_with_windows_even_in_a_window() {
        // League's loading screen is a plain window, not fullscreen yet: Azr
        // must not show its own popup next to Windows' one.
        assert!(super::game_keeps_windows_popup(
            true,
            false,
            false,
            false,
            "RiotWindowClass"
        ));
    }

    #[test]
    fn without_a_game_a_normal_window_keeps_azrs_popup() {
        assert!(!super::game_keeps_windows_popup(
            false,
            false,
            false,
            false,
            "Chrome_WidgetWin_1"
        ));
    }

    use super::*;

    #[test]
    fn popup_shows_the_level_just_pressed_before_windows_confirms_it() {
        // Key pressed: Azr asked for 52 %, the device still reports 50 %.
        assert_eq!(shown_volume(Some((0.52, 3)), 0.50, false), (0.52, false));
        // Volume up while muted unmutes: never flash an empty bar first.
        assert_eq!(shown_volume(Some((0.52, 3)), 0.50, true), (0.52, false));
        assert_eq!(shown_volume(Some((0.0, 3)), 0.02, true), (0.0, true));
    }

    #[test]
    fn fullscreen_youtube_or_discord_keeps_azr_volume_popup() {
        for class in ["Chrome_WidgetWin_1", "MozillaWindowClass"] {
            assert!(!game_keeps_windows_popup(false, false, false, true, class));
        }
    }

    #[test]
    fn any_game_leaves_volume_keys_and_popup_to_windows() {
        // Borderless game without D3D exclusive (LoL).
        assert!(game_keeps_windows_popup(
            false,
            false,
            false,
            true,
            "RiotWindowClass"
        ));
        // Unknown full-screen window: stay safe.
        assert!(game_keeps_windows_popup(
            false,
            false,
            false,
            true,
            "SomeEngine"
        ));
        assert!(game_keeps_windows_popup(
            false,
            true,
            false,
            false,
            "Chrome_WidgetWin_1"
        ));
        assert!(game_keeps_windows_popup(
            false,
            false,
            true,
            true,
            "Chrome_WidgetWin_1"
        ));
        assert!(!game_keeps_windows_popup(
            false,
            false,
            false,
            false,
            "RiotWindowClass"
        ));
    }

    #[test]
    fn popup_follows_the_device_once_the_key_press_is_old() {
        assert_eq!(
            shown_volume(Some((0.52, LEVEL_FRESH_MS)), 0.80, false),
            (0.80, false)
        );
        assert_eq!(shown_volume(None, 0.80, true), (0.80, true));
    }

    #[test]
    fn volume_keys_go_to_azr_when_custom_popup_is_on() {
        assert_eq!(
            volume_key_action(VK_VOLUME_UP, true, false),
            KeyAction::Step(1)
        );
        assert_eq!(
            volume_key_action(VK_VOLUME_DOWN, true, false),
            KeyAction::Step(-1)
        );
        assert_eq!(
            volume_key_action(VK_VOLUME_MUTE, true, false),
            KeyAction::ToggleMute
        );
        assert_eq!(volume_key_action(0x41, true, false), KeyAction::PassThrough);
    }

    #[test]
    fn games_get_volume_keys_untouched() {
        for vk in [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE] {
            assert_eq!(volume_key_action(vk, true, true), KeyAction::PassThrough);
        }
    }

    #[test]
    fn custom_popup_off_keeps_windows_behaviour() {
        for vk in [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE] {
            assert_eq!(volume_key_action(vk, false, false), KeyAction::PassThrough);
        }
    }

    #[test]
    fn popup_sits_centered_under_the_island() {
        let (x, y) = hud_top_center(1920, 250, 40, 1.0);
        assert_eq!((x, y), (835, 48));
        let (_, y2) = hud_top_center(2560, 375, 60, 1.5);
        assert_eq!(y2, 72);
    }

    #[test]
    fn popup_wider_than_screen_stays_centered() {
        let (x, _) = hud_top_center(200, 250, 0, 1.0);
        assert_eq!(x, -25);
    }

    const A_ON: ComboCfg = ComboCfg {
        win_a_cc: true,
        win_v_azr: false,
        win_p_azr: false,
        win_x_azr: false,
    };
    const V_ON: ComboCfg = ComboCfg {
        win_a_cc: false,
        win_v_azr: true,
        win_p_azr: false,
        win_x_azr: false,
    };
    const CTRL: Mods = Mods {
        ctrl: true,
        alt: false,
        shift: false,
    };

    #[test]
    fn win_a_opens_control_center_only_when_enabled() {
        let m = Mods::default();
        assert_eq!(
            win_combo_action(VK_A, true, m, A_ON, false),
            Combo::ControlCenter
        );
        assert_eq!(win_combo_action(VK_A, true, m, V_ON, false), Combo::None);
        assert_eq!(win_combo_action(VK_A, false, m, A_ON, false), Combo::None);
        assert_eq!(win_combo_action(0x42, true, m, A_ON, false), Combo::None);
    }

    #[test]
    fn win_a_with_other_modifiers_is_left_to_windows() {
        for m in [
            CTRL,
            Mods {
                alt: true,
                ..Mods::default()
            },
            Mods {
                shift: true,
                ..Mods::default()
            },
        ] {
            assert_eq!(win_combo_action(VK_A, true, m, A_ON, false), Combo::None);
        }
    }

    const P_ON: ComboCfg = ComboCfg {
        win_a_cc: false,
        win_v_azr: false,
        win_p_azr: true,
        win_x_azr: false,
    };

    #[test]
    fn win_p_opens_azrs_projection_panel_only_when_enabled() {
        let m = Mods::default();
        assert_eq!(
            win_combo_action(VK_P, true, m, P_ON, false),
            Combo::Projection
        );
        assert_eq!(win_combo_action(VK_P, true, m, A_ON, false), Combo::None);
        assert_eq!(win_combo_action(VK_P, false, m, P_ON, false), Combo::None);
        assert_eq!(win_combo_action(VK_P, true, CTRL, P_ON, false), Combo::None);
    }

    #[test]
    fn win_x_opens_azrs_menu_only_when_enabled() {
        let m = Mods::default();
        let on = ComboCfg {
            win_x_azr: true,
            ..ComboCfg::default()
        };
        assert_eq!(win_combo_action(VK_X, true, m, on, false), Combo::PowerMenu);
        assert_eq!(win_combo_action(VK_X, true, m, P_ON, false), Combo::None);
        // Ctrl+X, and X alone, are not ours.
        assert_eq!(win_combo_action(VK_X, false, CTRL, on, false), Combo::None);
        assert_eq!(win_combo_action(VK_X, false, m, on, false), Combo::None);
        assert!(left_to_windows(VK_X, false, true));
    }

    #[test]
    fn during_a_slideshow_win_p_stays_with_windows() {
        assert!(left_to_windows(VK_P, false, true));
        assert!(!left_to_windows(VK_P, false, false));
        // Win+A and Win+V behave as before over a video.
        assert!(!left_to_windows(VK_A, false, true));
        assert!(!left_to_windows(VK_V, false, true));
        for vk in [VK_A, VK_V, VK_P] {
            assert!(left_to_windows(vk, true, true));
        }
    }

    #[test]
    fn win_v_opens_azr_clipboard_history() {
        assert_eq!(
            win_combo_action(VK_V, true, Mods::default(), V_ON, false),
            Combo::Clipboard
        );
    }

    #[test]
    fn ctrl_win_v_opens_azr_sound_panel() {
        assert_eq!(
            win_combo_action(VK_V, true, CTRL, V_ON, false),
            Combo::Sound
        );
        let alt = Mods { alt: true, ..CTRL };
        assert_eq!(win_combo_action(VK_V, true, alt, V_ON, false), Combo::None);
    }

    #[test]
    fn win_v_left_to_windows_when_setting_off() {
        for m in [Mods::default(), CTRL] {
            assert_eq!(win_combo_action(VK_V, true, m, A_ON, false), Combo::None);
        }
    }

    #[test]
    fn combos_left_to_windows_in_fullscreen_games() {
        let both = ComboCfg {
            win_a_cc: true,
            win_v_azr: true,
            win_p_azr: false,
            win_x_azr: true,
        };
        for (vk, m) in [
            (VK_A, Mods::default()),
            (VK_V, Mods::default()),
            (VK_V, CTRL),
            (VK_X, Mods::default()),
        ] {
            assert_eq!(win_combo_action(vk, true, m, both, true), Combo::None);
        }
    }

    #[test]
    fn volume_steps_two_percent_and_clamps() {
        assert_eq!(stepped_level(0.50, 1), 0.52);
        assert_eq!(stepped_level(0.50, -1), 0.48);
        assert_eq!(stepped_level(0.99, 1), 1.0);
        assert_eq!(stepped_level(0.01, -1), 0.0);
        assert_eq!(stepped_level(1.0, 1), 1.0);
    }
}

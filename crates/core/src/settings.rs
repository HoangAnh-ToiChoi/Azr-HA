use crate::glass_theme::GlassTheme;
use crate::i18n::Lang;
use crate::pointer::{self, PointerColor};
use crate::visibility::policy::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    Fixed,
    Overlay,
    Smart,
    /// Hide while a window is maximized on the same monitor (top bar only).
    Maximized,
}

impl Behavior {
    pub fn parse(s: &str) -> Option<Behavior> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fixed" | "tetap" | "permanent" => Some(Behavior::Fixed),
            "overlay" | "menimpa" => Some(Behavior::Overlay),
            "smart" | "autohide" | "auto-hide" | "auto" | "peek" | "hidden" => {
                Some(Behavior::Smart)
            }
            "maximized" | "hide-when-maximized" => Some(Behavior::Maximized),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Behavior::Fixed => "fixed",
            Behavior::Overlay => "overlay",
            Behavior::Smart => "smart",
            Behavior::Maximized => "maximized",
        }
    }

    pub fn mode(self) -> Mode {
        match self {
            Behavior::Fixed | Behavior::Overlay => Mode::Always,
            Behavior::Smart => Mode::AutoHide,
            Behavior::Maximized => Mode::HideWhenMaximized,
        }
    }

    pub fn reserves(self) -> bool {
        matches!(self, Behavior::Fixed | Behavior::Maximized)
    }

    pub const ALL: [Behavior; 3] = [Behavior::Fixed, Behavior::Overlay, Behavior::Smart];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub fn parse(s: &str) -> Option<Theme> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" => Some(Theme::Auto),
            "light" | "terang" => Some(Theme::Light),
            "dark" | "gelap" => Some(Theme::Dark),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Theme::Auto => "auto",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
    pub const ALL: [Theme; 3] = [Theme::Auto, Theme::Light, Theme::Dark];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StagePreviewMode {
    None,
    #[default]
    Static,
    HoverLive,
}

impl StagePreviewMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "0" => Some(Self::None),
            "static" | "still" | "1" => Some(Self::Static),
            "hover" | "live-hover" | "2" => Some(Self::HoverLive),
            _ => None,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Static => "static",
            Self::HoverLive => "hover",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::None => 0,
            Self::Static => 1,
            Self::HoverLive => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlurStyle {
    Frosted,
    Clear,
    Vivid,
}

impl BlurStyle {
    pub fn parse(s: &str) -> Option<BlurStyle> {
        match s.trim().to_ascii_lowercase().as_str() {
            "frosted" | "buram" => Some(BlurStyle::Frosted),
            "clear" | "bening" => Some(BlurStyle::Clear),
            "vivid" | "hidup" => Some(BlurStyle::Vivid),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            BlurStyle::Frosted => "frosted",
            BlurStyle::Clear => "clear",
            BlurStyle::Vivid => "vivid",
        }
    }
    pub const ALL: [BlurStyle; 3] = [BlurStyle::Frosted, BlurStyle::Clear, BlurStyle::Vivid];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Blur,
    Glass,
    Black,
}

impl Material {
    pub fn parse(s: &str) -> Option<Material> {
        match s.trim().to_ascii_lowercase().as_str() {
            "blur" | "buram" | "frosted" => Some(Material::Blur),
            "glass" | "liquid" | "liquidglass" => Some(Material::Glass),
            "black" | "hitam" => Some(Material::Black),
            "clear" | "transparan" | "transparent" => Some(Material::Glass),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Material::Blur => "blur",
            Material::Glass => "glass",
            Material::Black => "black",
        }
    }
    pub const ALL: [Material; 3] = [Material::Blur, Material::Glass, Material::Black];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarStyle {
    Light,
    Dark,
}

impl BarStyle {
    pub fn parse(s: &str) -> Option<BarStyle> {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" | "terang" => Some(BarStyle::Light),
            "dark" | "gelap" => Some(BarStyle::Dark),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            BarStyle::Light => "light",
            BarStyle::Dark => "dark",
        }
    }
}

pub const ACCENT_MULTI: u8 = 255;

/// Azr-HA brand red (#CC2C2C), the last accent swatch.
pub const BRAND_RED: [u8; 3] = [0xCC, 0x2C, 0x2C];

pub const ACCENTS: [[u8; 3]; 9] = [
    [10, 132, 255],
    [175, 82, 222],
    [255, 55, 95],
    [255, 69, 58],
    [255, 149, 10],
    [255, 204, 0],
    [48, 209, 88],
    [142, 142, 147],
    BRAND_RED,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStyle {
    Default,
    Dark,
    Clear,
    Tinted,
}

impl IconStyle {
    pub fn parse(s: &str) -> Option<IconStyle> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" | "bawaan" => Some(IconStyle::Default),
            "dark" | "gelap" => Some(IconStyle::Dark),
            "clear" | "bening" => Some(IconStyle::Clear),
            "tinted" | "berwarna" => Some(IconStyle::Tinted),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            IconStyle::Default => "default",
            IconStyle::Dark => "dark",
            IconStyle::Clear => "clear",
            IconStyle::Tinted => "tinted",
        }
    }
}

pub fn round_factor(round: u8) -> f32 {
    0.2 + 1.6 * (round.min(100) as f32 / 100.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotAction {
    None,
    Mission,
    Launchpad,
    Desktop,
    Stage,
    Notifications,
    Lock,
}

impl HotAction {
    pub const ALL: [HotAction; 7] = [
        HotAction::None,
        HotAction::Mission,
        HotAction::Launchpad,
        HotAction::Desktop,
        HotAction::Stage,
        HotAction::Notifications,
        HotAction::Lock,
    ];

    pub fn parse(s: &str) -> Option<HotAction> {
        Self::ALL
            .into_iter()
            .find(|a| a.key() == s.trim().to_ascii_lowercase())
    }
    pub fn key(self) -> &'static str {
        match self {
            HotAction::None => "none",
            HotAction::Mission => "mission",
            HotAction::Launchpad => "launchpad",
            HotAction::Desktop => "desktop",
            HotAction::Stage => "stage",
            HotAction::Notifications => "notifications",
            HotAction::Lock => "lock",
        }
    }
    pub fn next(self) -> HotAction {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ShortText {
    len: u8,
    buf: [u8; 96],
}

impl ShortText {
    pub const EMPTY: ShortText = ShortText {
        len: 0,
        buf: [0; 96],
    };

    pub fn new(s: &str) -> ShortText {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        let clean = clean.trim();
        let mut end = clean.len().min(96);
        while !clean.is_char_boundary(end) {
            end -= 1;
        }
        let mut buf = [0u8; 96];
        buf[..end].copy_from_slice(&clean.as_bytes()[..end]);
        ShortText {
            len: end as u8,
            buf,
        }
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for ShortText {
    fn default() -> Self {
        ShortText::EMPTY
    }
}

impl std::fmt::Debug for ShortText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub takeover: bool,
    pub quick_power_actions: bool,
    pub dock: Behavior,
    pub notch: Behavior,
    pub blur: u8,
    pub style: BlurStyle,
    pub transparency: u8,
    pub theme: Theme,
    pub lang: Lang,
    pub dock_material: Material,
    pub dock_surface: u8,
    pub dock_opacity: u8,
    pub dock_blur: u8,
    pub icon_round: u8,
    pub icon_background: u8,
    pub dock_round: u8,
    pub notch_material: Material,
    pub notch_round: u8,
    pub autostart: bool,
    pub dock_hide_delay: u8,
    pub dock_size: u8,
    pub dock_gap: u8,
    pub dock_zoom: u8,
    pub dock_margin: u8,
    pub anim: bool,
    pub refraction: bool,
    pub dock_enabled: bool,
    pub notch_enabled: bool,
    pub notch_hover_open: bool,
    pub win_shadow: bool,
    pub menubar: bool,
    pub clock_24h: bool,
    pub menubar_glass: bool,
    pub menubar_material: bool,
    pub menubar_style: BarStyle,
    pub menubar_desktop: bool,
    pub menubar_tray: bool,
    pub hot: [HotAction; 4],
    pub stage: bool,
    pub switcher: bool,
    pub stage_right: bool,
    pub stage_size: u8,
    pub stage_gap: u8,
    pub stage_count: u8,
    pub stage_speed: u8,
    pub stage_desktop_click: bool,
    pub stage_media: bool,
    pub game_mode_pause_stage: bool,
    pub stage_icons: u8,
    pub stage_titles: bool,
    pub hide_desktop_icons: bool,
    pub dock_plates: bool,
    pub above_fullscreen: bool,
    pub clipboard_history: bool,
    pub icon_style: IconStyle,
    pub icon_tint: u8,
    pub accent: u8,
    pub icon_variant: u8,
    pub min_effect: u8,
    pub notch_idle: u8,
    pub greet_name: ShortText,
    pub greet_text: ShortText,
    pub lyrics_compact: bool,
    pub lyrics_online: bool,
    pub notch_downloads: bool,
    pub notch_send: bool,
    pub mac_shortcuts: bool,
    pub downloads_stack: bool,
    pub recent_apps: bool,
    pub icon_pack: bool,
    pub ui_scale: u8,
    pub notch_island: bool,
    pub widget_style: u8,
    pub battery_pct: u8,
    pub menu_logo: u8,
    pub main_display: u8,
    pub overview_alt_tab: bool,
    pub launchpad_key: u8,
    pub shortcuts: [Option<crate::shortcuts::Chord>; 3],
    pub launchpad_icon: u8,
    /// Apps shown together on the main screen while windowed (1..=3).
    pub stage_screen_apps: u8,
    /// Each monitor has its own Stage: a switch on one leaves the others alone.
    pub stage_per_screen: bool,
    /// Minimize button sends the app to the right queue instead of the Dock.
    pub stage_minimize_to_queue: bool,
    /// Minimizing one window of an app that still has another on screen sends
    /// only that window to the queue, as its own card (off: the whole app).
    pub stage_minimize_window_alone: bool,
    /// A full queue sends its oldest app to the Dock instead of back to screen.
    pub stage_overflow_to_dock: bool,
    /// Greeting mode shows compact track info while media plays.
    pub notch_glance_media: bool,
    /// Stage swap: the leaving app slides to the queue first, then the chosen one slides in.
    pub stage_sequential: bool,
    /// Right-hand window strip stays visible over ordinary windows and hides
    /// only while an app is maximized (off: hides under any window).
    pub stage_strip_pinned: bool,
    /// Azr's own volume/brightness popup (top center) replaces Windows' one.
    pub hud_custom: bool,
    /// Show Azr-owned update notices. Windows and other app notifications remain Shell-managed.
    pub azr_update_notice: bool,
    /// Win+A opens Azr's Control Center instead of Windows Quick Settings.
    pub win_a_cc: bool,
    /// Focus, Nearby sharing and Display open a page inside Control Center instead of Windows Settings.
    pub cc_pages: bool,
    /// Control Center background: 0 today's look, 1 dark glass, 2 solid dark, 3 light.
    pub cc_style: u8,
    /// Stage queue cards tilted in perspective (left edge higher and nearer).
    pub stage_tilt: bool,
    /// Preview policy for cards in the Stage queue.
    pub stage_preview_mode: StagePreviewMode,
    /// Win+V opens Azr's clipboard history, Ctrl+Win+V Azr's Sound panel.
    pub win_v_azr: bool,
    /// Win+P opens Azr's own projection panel instead of the Windows one.
    pub win_p_azr: bool,
    /// Win+X opens Azr's own menu above the Dock.
    pub win_x_azr: bool,
    /// The clock opens Azr's calendar and notifications instead of Win+N.
    pub clock_panel_azr: bool,
    /// One look for the Dock, Control Center, its pages and the clipboard panel.
    pub glass_theme: GlassTheme,
    /// Dynamic Island follows `glass_theme` instead of `notch_material`.
    pub island_theme: bool,
    /// Dynamic Island gets the Dock's red-to-blue edge, whatever its material.
    pub island_edge: bool,
    /// macOS touches of the Dock: same-size icons, hopping until the app opens,
    /// red number of waiting notifications.
    pub dock_mac: bool,
    /// The macOS-style mouse pointer, in games too, or Windows' own.
    pub pointer_mac: bool,
    pub pointer_color: PointerColor,
    /// Size of the macOS-style pointer, percent of Windows' own.
    pub pointer_size: u8,
    /// Hand pointer over the apps in the Dock and in the side queue.
    pub pointer_hand: bool,
    /// UniKey/EVKey: English when a game starts, Vietnamese when it closes.
    pub game_english: bool,
    /// Azr closes itself while a game fills the screen (`crate::game_sleep`).
    pub game_sleep: bool,
    /// Windows go down to the Dock when a match starts (`crate::game_windows`).
    pub game_fold: bool,
    /// Apps other than Chrome and Discord are asked to close then.
    pub game_close_apps: bool,
    /// Mac-style dots over the window buttons of the app in front.
    pub window_dots: bool,
    /// Notification windows apps draw themselves (Zalo) go to the top right.
    pub app_notices_top: bool,
    /// The first time Stage puts an app away, Azr says where it went.
    pub stage_hint: bool,
    /// Hide Windows' snap-layouts bar that drops down when dragging a window to the top.
    pub hide_snap_bar: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            takeover: false,
            quick_power_actions: false,
            dock: Behavior::Smart,
            notch: Behavior::Fixed,
            blur: 100,
            style: BlurStyle::Clear,
            transparency: 50,
            theme: Theme::Auto,
            lang: Lang::En,
            dock_material: Material::Glass,
            dock_surface: 0,
            dock_opacity: 32,
            dock_blur: 45,
            icon_round: 75,
            icon_background: 0,
            dock_round: 62,
            notch_material: Material::Black,
            notch_round: 60,
            autostart: false,
            dock_hide_delay: 3,
            dock_size: 48,
            dock_gap: 8,
            dock_zoom: 184,
            dock_margin: 8,
            anim: true,
            refraction: true,
            dock_enabled: true,
            notch_enabled: true,
            notch_hover_open: true,
            win_shadow: true,
            menubar: true,
            clock_24h: false,
            menubar_glass: false,
            menubar_material: true,
            menubar_style: BarStyle::Dark,
            menubar_desktop: false,
            menubar_tray: false,
            hot: [HotAction::None; 4],
            stage: false,
            switcher: true,
            stage_right: false,
            stage_size: 152,
            stage_gap: 20,
            stage_count: 6,
            stage_speed: 100,
            stage_desktop_click: true,
            stage_media: false,
            game_mode_pause_stage: true,
            stage_icons: 2,
            stage_titles: true,
            hide_desktop_icons: true,
            dock_plates: true,
            above_fullscreen: false,
            clipboard_history: false,
            icon_style: IconStyle::Default,
            icon_tint: 0,
            accent: 0,
            icon_variant: 1,
            min_effect: 2,
            notch_idle: 0,
            greet_name: ShortText::EMPTY,
            greet_text: ShortText::EMPTY,
            lyrics_compact: true,
            lyrics_online: false,
            notch_downloads: true,
            notch_send: false,
            mac_shortcuts: true,
            downloads_stack: true,
            recent_apps: true,
            icon_pack: true,
            ui_scale: 100,
            notch_island: false,
            widget_style: 0,
            battery_pct: 2,
            menu_logo: 1,
            main_display: 0,
            overview_alt_tab: true,
            launchpad_key: 0,
            shortcuts: [None; 3],
            launchpad_icon: 0,
            stage_screen_apps: 1,
            stage_per_screen: true,
            stage_minimize_to_queue: true,
            stage_minimize_window_alone: true,
            stage_overflow_to_dock: false,
            notch_glance_media: false,
            stage_sequential: true,
            stage_strip_pinned: false,
            hud_custom: false,
            azr_update_notice: true,
            win_a_cc: false,
            cc_pages: false,
            cc_style: 0,
            stage_tilt: false,
            stage_preview_mode: StagePreviewMode::HoverLive,
            win_v_azr: false,
            win_p_azr: false,
            win_x_azr: false,
            clock_panel_azr: false,
            glass_theme: GlassTheme::Custom,
            island_theme: false,
            island_edge: false,
            pointer_mac: false,
            pointer_color: PointerColor::Black,
            pointer_size: 100,
            pointer_hand: false,
            game_english: false,
            game_sleep: true,
            game_fold: true,
            game_close_apps: false,
            window_dots: false,
            app_notices_top: true,
            stage_hint: false,
            dock_mac: false,
            hide_snap_bar: false,
        }
    }
}

impl Settings {
    /// Control Center style in use: a theme always draws its glass panel.
    pub fn control_center_style(&self) -> u8 {
        if self.glass_theme == GlassTheme::Custom {
            self.cc_style
        } else {
            1
        }
    }

    /// The user mixes the Dock background by hand; with a ready-made one these
    /// controls would do nothing, so Settings leaves them out.
    pub fn own_background(&self) -> bool {
        self.glass_theme == GlassTheme::Custom
    }

    /// Whether Dynamic Island is drawn with the shared theme.
    pub fn island_follows_theme(&self) -> bool {
        self.island_theme && self.glass_theme != GlassTheme::Custom
    }

    pub fn first_launch() -> Self {
        // The fork owner's setup, except machine/person-specific values.
        Self {
            takeover: true,
            autostart: true,
            quick_power_actions: true,
            notch: Behavior::Fixed,
            theme: Theme::Dark,
            lang: Lang::Vi,
            downloads_stack: false,
            menubar_tray: true,
            menu_logo: 2,
            launchpad_key: 1,
            notch_glance_media: true,
            shortcuts: [crate::shortcuts::Chord::parse("2,32"), None, None],
            dock_opacity: 19,
            dock_blur: 15,
            icon_background: 1,
            dock_round: 41,
            notch_material: Material::Glass,
            notch_round: 60,
            dock_size: 45,
            dock_gap: 4,
            dock_zoom: 124,
            dock_margin: 5,
            clock_24h: true,
            menubar_material: false,
            switcher: false,
            stage_right: true,
            stage_size: 111,
            stage_gap: 11,
            stage_media: true,
            game_mode_pause_stage: true,
            stage_minimize_to_queue: true,
            stage_minimize_window_alone: true,
            stage_overflow_to_dock: true,
            stage_sequential: true,
            stage_strip_pinned: true,
            stage_desktop_click: true,
            stage_preview_mode: StagePreviewMode::HoverLive,
            widget_style: 1,
            overview_alt_tab: true,
            launchpad_icon: 3,
            hud_custom: true,
            win_a_cc: true,
            cc_style: 1,
            win_v_azr: true,
            hide_snap_bar: true,
            clipboard_history: true,
            // Ready to use: nobody finds a switch they do not know of.
            stage: true,
            stage_hint: true,
            window_dots: true,
            dock_mac: true,
            cc_pages: true,
            win_p_azr: true,
            win_x_azr: true,
            clock_panel_azr: true,
            game_english: true,
            ..Self::default()
        }
    }

    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let mut legacy_glass = false;
        let mut legacy_stage_live = None;
        let mut stage_preview_mode = None;
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "shortcut_search" => s.shortcuts[0] = crate::shortcuts::Chord::parse(v),
                "shortcut_launchpad" => s.shortcuts[1] = crate::shortcuts::Chord::parse(v),
                "shortcut_overview" => s.shortcuts[2] = crate::shortcuts::Chord::parse(v),
                "stage_screen_apps" => {
                    s.stage_screen_apps = v
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=3).contains(n))
                        .unwrap_or(1);
                }
                "stage_per_screen" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_per_screen = b;
                    }
                }
                "stage_minimize_to_queue" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_minimize_to_queue = b;
                    }
                }
                "stage_minimize_window_alone" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_minimize_window_alone = b;
                    }
                }
                "stage_overflow_to_dock" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_overflow_to_dock = b;
                    }
                }
                "glass_theme" => s.glass_theme = GlassTheme::parse(v).unwrap_or(s.glass_theme),
                "pointer_mode" => s.pointer_mac = pointer::parse_mac(v).unwrap_or(s.pointer_mac),
                "pointer_size" => {
                    s.pointer_size = v
                        .parse::<u8>()
                        .map(|n| n.clamp(crate::pointer::PERCENT.0, crate::pointer::PERCENT.1))
                        .unwrap_or(s.pointer_size)
                }
                "pointer_color" => {
                    s.pointer_color = PointerColor::parse(v).unwrap_or(s.pointer_color)
                }
                "pointer_hand" => s.pointer_hand = parse_bool(v).unwrap_or(s.pointer_hand),
                "dock_mac" => s.dock_mac = parse_bool(v).unwrap_or(s.dock_mac),
                // Three separate switches for one evening (27/12/2026).
                "dock_even_icons" | "dock_hop" | "dock_badges" => {
                    s.dock_mac |= parse_bool(v).unwrap_or(false)
                }
                "island_theme" => s.island_theme = parse_bool(v).unwrap_or(s.island_theme),
                "window_dots" => s.window_dots = parse_bool(v).unwrap_or(s.window_dots),
                "stage_hint" => s.stage_hint = parse_bool(v).unwrap_or(s.stage_hint),
                "app_notices_top" => s.app_notices_top = parse_bool(v).unwrap_or(s.app_notices_top),
                "game_sleep" => s.game_sleep = parse_bool(v).unwrap_or(s.game_sleep),
                "game_fold" => s.game_fold = parse_bool(v).unwrap_or(s.game_fold),
                "game_close_apps" => s.game_close_apps = parse_bool(v).unwrap_or(s.game_close_apps),
                "game_english" => s.game_english = parse_bool(v).unwrap_or(s.game_english),
                "island_edge" => s.island_edge = parse_bool(v).unwrap_or(s.island_edge),
                "hud_custom" | "azr_update_notice" | "win_a_cc" | "cc_pages" | "stage_tilt"
                | "win_v_azr" | "win_p_azr" | "win_x_azr" | "clock_panel_azr" | "hide_snap_bar" => {
                    if let Some(b) = parse_bool(v) {
                        match k {
                            "hide_snap_bar" => s.hide_snap_bar = b,
                            "hud_custom" => s.hud_custom = b,
                            "azr_update_notice" => s.azr_update_notice = b,
                            "win_a_cc" => s.win_a_cc = b,
                            "cc_pages" => s.cc_pages = b,
                            "win_v_azr" => s.win_v_azr = b,
                            "win_p_azr" => s.win_p_azr = b,
                            "win_x_azr" => s.win_x_azr = b,
                            "clock_panel_azr" => s.clock_panel_azr = b,
                            _ => s.stage_tilt = b,
                        }
                    }
                }
                "stage_live" => legacy_stage_live = parse_bool(v),
                "stage_preview_mode" => stage_preview_mode = StagePreviewMode::parse(v),
                "cc_style" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.cc_style = n.min(3);
                    }
                }
                "stage_sequential" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_sequential = b;
                    }
                }
                "notch_glance_media" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_glance_media = b;
                    }
                }
                "launchpad_key" => {
                    s.launchpad_key = v.parse::<u8>().ok().filter(|n| *n <= 2).unwrap_or(0);
                }
                "quick_power_actions" => {
                    s.quick_power_actions = parse_bool(v).unwrap_or(s.quick_power_actions);
                }
                "launchpad_icon" => {
                    s.launchpad_icon = v.parse::<u8>().ok().filter(|n| *n <= 3).unwrap_or(0);
                }
                "overview_alt_tab" => {
                    s.overview_alt_tab = parse_bool(v).unwrap_or(s.overview_alt_tab);
                }
                "main_display" => {
                    s.main_display = v.parse().unwrap_or(s.main_display);
                }
                "menu_logo" => {
                    s.menu_logo = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 2) as u8)
                        .unwrap_or(s.menu_logo)
                }
                "dock_surface" => {
                    s.dock_surface = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 3) as u8)
                        .unwrap_or(s.dock_surface)
                }
                "dock_opacity" => {
                    s.dock_opacity = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 100) as u8)
                        .unwrap_or(s.dock_opacity)
                }
                "dock_blur" => {
                    s.dock_blur = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 100) as u8)
                        .unwrap_or(s.dock_blur)
                }
                "icon_round" => {
                    s.icon_round = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 100) as u8)
                        .unwrap_or(s.icon_round)
                }
                "icon_background" => {
                    s.icon_background = v
                        .parse::<i32>()
                        .map(|v| v.clamp(0, 2) as u8)
                        .unwrap_or(s.icon_background)
                }
                "takeover" => {
                    if let Some(b) = parse_bool(v) {
                        s.takeover = b;
                    }
                }
                "dock" => s.dock = Behavior::parse(v).unwrap_or(s.dock),
                "notch" => s.notch = Behavior::parse(v).unwrap_or(s.notch),
                "blur" => {
                    s.blur = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 100) as u8)
                        .unwrap_or(s.blur)
                }
                "style" => {}
                "transparency" => {
                    s.transparency = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 100) as u8)
                        .unwrap_or(s.transparency)
                }
                "theme" => s.theme = Theme::parse(v).unwrap_or(s.theme),
                "lang" => s.lang = Lang::parse(v).unwrap_or(s.lang),
                "dock_material" => s.dock_material = Material::parse(v).unwrap_or(s.dock_material),
                "notch_material" => {
                    s.notch_material = Material::parse(v).unwrap_or(s.notch_material)
                }
                "dock_round" => {
                    s.dock_round = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 100) as u8)
                        .unwrap_or(s.dock_round)
                }
                "notch_round" => {
                    s.notch_round = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 100) as u8)
                        .unwrap_or(s.notch_round)
                }
                "dock_hide_delay" => {
                    if let Ok(delay @ (1 | 3 | 5 | 10)) = v.parse() {
                        s.dock_hide_delay = delay;
                    }
                }
                "dock_size" => {
                    s.dock_size = v
                        .parse::<i32>()
                        .map(|n| n.clamp(32, 72) as u8)
                        .unwrap_or(s.dock_size)
                }
                "dock_gap" => {
                    s.dock_gap = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 24) as u8)
                        .unwrap_or(s.dock_gap)
                }
                "dock_zoom" => {
                    s.dock_zoom = v
                        .parse::<i32>()
                        .map(|n| n.clamp(100, 250) as u8)
                        .unwrap_or(s.dock_zoom)
                }
                "dock_margin" => {
                    s.dock_margin = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 60) as u8)
                        .unwrap_or(s.dock_margin)
                }
                "dock_enabled" => {
                    if let Some(b) = parse_bool(v) {
                        s.dock_enabled = b;
                    }
                }
                "menubar" => {
                    if let Some(b) = parse_bool(v) {
                        s.menubar = b;
                    }
                }
                "hot_tl" => s.hot[0] = HotAction::parse(v).unwrap_or(s.hot[0]),
                "hot_tr" => s.hot[1] = HotAction::parse(v).unwrap_or(s.hot[1]),
                "hot_bl" => s.hot[2] = HotAction::parse(v).unwrap_or(s.hot[2]),
                "hot_br" => s.hot[3] = HotAction::parse(v).unwrap_or(s.hot[3]),
                "switcher" => {
                    if let Some(b) = parse_bool(v) {
                        s.switcher = b;
                    }
                }
                "stage" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage = b;
                    }
                }
                "stage_strip_pinned" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_strip_pinned = b;
                    }
                }
                "stage_right" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_right = b;
                    }
                }
                "game_mode_pause_stage" => {
                    if let Some(b) = parse_bool(v) {
                        s.game_mode_pause_stage = b;
                    }
                }
                "stage_desktop_click" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_desktop_click = b;
                    }
                }
                "icon_style" => s.icon_style = IconStyle::parse(v).unwrap_or(s.icon_style),
                "downloads_stack" => {
                    if let Some(b) = parse_bool(v) {
                        s.downloads_stack = b;
                    }
                }
                "icon_pack" => {
                    if let Some(b) = parse_bool(v) {
                        s.icon_pack = b;
                    }
                }
                "recent_apps" => {
                    if let Some(b) = parse_bool(v) {
                        s.recent_apps = b;
                    }
                }
                "mac_shortcuts" => {
                    if let Some(b) = parse_bool(v) {
                        s.mac_shortcuts = b;
                    }
                }
                "accent" => {
                    s.accent = v
                        .parse::<i32>()
                        .map(|n| {
                            if n == ACCENT_MULTI as i32 {
                                ACCENT_MULTI
                            } else {
                                n.clamp(0, ACCENTS.len() as i32 - 1) as u8
                            }
                        })
                        .unwrap_or(s.accent)
                }
                "min_effect" => {
                    s.min_effect = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 2) as u8)
                        .unwrap_or(s.min_effect)
                }
                "notch_idle" => {
                    s.notch_idle = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 2) as u8)
                        .unwrap_or(s.notch_idle)
                }
                "greet_name" => s.greet_name = ShortText::new(v),
                "greet_text" => s.greet_text = ShortText::new(v),
                "lyrics_compact" => {
                    if let Some(b) = parse_bool(v) {
                        s.lyrics_compact = b;
                    }
                }
                "lyrics_online" => {
                    if let Some(b) = parse_bool(v) {
                        s.lyrics_online = b;
                    }
                }
                "notch_downloads" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_downloads = b;
                    }
                }
                "notch_send" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_send = b;
                    }
                }
                "icon_variant" => {
                    s.icon_variant = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 2) as u8)
                        .unwrap_or(s.icon_variant)
                }
                "icon_tint" => {
                    s.icon_tint = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 4) as u8)
                        .unwrap_or(s.icon_tint)
                }
                "clipboard_history" => {
                    if let Some(b) = parse_bool(v) {
                        s.clipboard_history = b;
                    }
                }
                "above_fullscreen" => {
                    if let Some(b) = parse_bool(v) {
                        s.above_fullscreen = b;
                    }
                }
                "dock_plates" => {
                    if let Some(b) = parse_bool(v) {
                        s.dock_plates = b;
                    }
                }
                "hide_desktop_icons" => {
                    if let Some(b) = parse_bool(v) {
                        s.hide_desktop_icons = b;
                    }
                }
                "stage_media" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_media = b;
                    }
                }
                "stage_titles" => {
                    if let Some(b) = parse_bool(v) {
                        s.stage_titles = b;
                    }
                }
                "stage_size" => {
                    s.stage_size = v
                        .parse::<i32>()
                        .map(|n| n.clamp(70, 260) as u8)
                        .unwrap_or(s.stage_size)
                }
                "stage_gap" => {
                    s.stage_gap = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 60) as u8)
                        .unwrap_or(s.stage_gap)
                }
                "stage_count" => {
                    s.stage_count = v
                        .parse::<i32>()
                        .map(|n| n.clamp(2, 10) as u8)
                        .unwrap_or(s.stage_count)
                }
                "stage_speed" => {
                    s.stage_speed = v
                        .parse::<i32>()
                        .map(|n| n.clamp(50, 200) as u8)
                        .unwrap_or(s.stage_speed)
                }
                "stage_icons" => {
                    s.stage_icons = v
                        .parse::<i32>()
                        .map(|n| n.clamp(0, 2) as u8)
                        .unwrap_or(s.stage_icons)
                }
                "menubar_style" => {
                    if matches!(v.to_ascii_lowercase().as_str(), "glass" | "kaca") {
                        legacy_glass = true;
                    } else {
                        s.menubar_style = BarStyle::parse(v).unwrap_or(s.menubar_style);
                    }
                }
                "menubar_desktop" => {
                    if let Some(b) = parse_bool(v) {
                        s.menubar_desktop = b;
                    }
                }
                "menubar_tray" => {
                    if let Some(b) = parse_bool(v) {
                        s.menubar_tray = b;
                    }
                }
                "menubar_material" => {
                    if let Some(b) = parse_bool(v) {
                        s.menubar_material = b;
                    }
                }
                "menubar_glass" => {
                    if let Some(b) = parse_bool(v) {
                        s.menubar_glass = b;
                    }
                }
                "clock_24h" => {
                    if let Some(b) = parse_bool(v) {
                        s.clock_24h = b;
                    }
                }
                "win_shadow" => {
                    if let Some(b) = parse_bool(v) {
                        s.win_shadow = b;
                    }
                }
                "notch_hover_open" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_hover_open = b;
                    }
                }
                "notch_enabled" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_enabled = b;
                    }
                }
                "refraction" => {
                    if let Some(b) = parse_bool(v) {
                        s.refraction = b;
                    }
                }
                "anim" => {
                    if let Some(b) = parse_bool(v) {
                        s.anim = b;
                    }
                }
                "ui_scale" => {
                    s.ui_scale = v
                        .trim_end_matches('%')
                        .parse::<i32>()
                        .map(|n| n.clamp(75, 200) as u8)
                        .unwrap_or(s.ui_scale)
                }
                "notch_island" => {
                    if let Some(b) = parse_bool(v) {
                        s.notch_island = b;
                    }
                }
                "widget_style" => {
                    s.widget_style = v.parse::<u8>().map(|n| n.min(1)).unwrap_or(s.widget_style)
                }
                "battery_pct" => {
                    s.battery_pct = v.parse::<u8>().map(|n| n.min(2)).unwrap_or(s.battery_pct)
                }
                "autostart" => {
                    if let Some(b) = parse_bool(v) {
                        s.autostart = b;
                    }
                }
                _ => {}
            }
        }
        if legacy_glass {
            s.menubar_glass = false;
        }
        s.stage_preview_mode = stage_preview_mode.unwrap_or_else(|| match legacy_stage_live {
            Some(true) => StagePreviewMode::HoverLive,
            Some(false) => StagePreviewMode::Static,
            None => s.stage_preview_mode,
        });
        // Keep the owner's selected Window Management behavior fixed even when
        // an older settings file still contains the controls hidden in this build.
        s.stage_desktop_click = true;
        s.game_mode_pause_stage = true;
        s.stage_minimize_to_queue = true;
        s.stage_minimize_window_alone = true;
        s.stage_sequential = true;
        s
    }

    pub fn serialize(&self) -> String {
        let mut text=format!(
            "# Azr settings\ntakeover={}\ndock={}\nnotch={}\nblur={}\nstyle={}\ntransparency={}\ntheme={}\nlang={}\ndock_material={}\ndock_round={}\nnotch_material={}\nnotch_round={}\nautostart={}\ndock_size={}\ndock_gap={}\ndock_zoom={}\ndock_margin={}\nanim={}\nrefraction={}\ndock_enabled={}\nnotch_enabled={}\nnotch_hover_open={}\nwin_shadow={}\nmenubar={}\nclock_24h={}\nmenubar_glass={}\nhot_tl={}\nhot_tr={}\nhot_bl={}\nhot_br={}\nstage={}\nswitcher={}\nstage_right={}\nstage_size={}\nstage_gap={}\nstage_count={}\nstage_speed={}\nstage_desktop_click={}\nstage_media={}\nstage_icons={}\nstage_titles={}\nhide_desktop_icons={}\nmenubar_style={}\ndock_plates={}\nabove_fullscreen={}\nclipboard_history={}\nicon_style={}\nicon_tint={}\naccent={}\nmac_shortcuts={}\ndownloads_stack={}\nrecent_apps={}\nicon_pack={}\nmenubar_material={}\nicon_variant={}\nmin_effect={}\nnotch_idle={}\ngreet_name={}\ngreet_text={}\nlyrics_compact={}\nlyrics_online={}\nnotch_downloads={}\nnotch_send={}\nui_scale={}\nnotch_island={}\nwidget_style={}\nbattery_pct={}\n",
            self.takeover,
            self.dock.key(),
            self.notch.key(),
            self.blur,
            self.style.key(),
            self.transparency,
            self.theme.key(),
            self.lang.key(),
            self.dock_material.key(),
            self.dock_round,
            self.notch_material.key(),
            self.notch_round,
            self.autostart,
            self.dock_size,
            self.dock_gap,
            self.dock_zoom,
            self.dock_margin,
            self.anim,
            self.refraction,
            self.dock_enabled,
            self.notch_enabled,
            self.notch_hover_open,
            self.win_shadow,
            self.menubar,
            self.clock_24h,
            self.menubar_glass,
            self.hot[0].key(),
            self.hot[1].key(),
            self.hot[2].key(),
            self.hot[3].key(),
            self.stage,
            self.switcher,
            self.stage_right,
            self.stage_size,
            self.stage_gap,
            self.stage_count,
            self.stage_speed,
            self.stage_desktop_click,
            self.stage_media,
            self.stage_icons,
            self.stage_titles,
            self.hide_desktop_icons,
            self.menubar_style.key(),
            self.dock_plates,
            self.above_fullscreen,
            self.clipboard_history,
            self.icon_style.key(),
            self.icon_tint,
            self.accent,
            self.mac_shortcuts,
            self.downloads_stack,
            self.recent_apps,
            self.icon_pack,
            self.menubar_material,
            self.icon_variant,
            self.min_effect,
            self.notch_idle,
            self.greet_name.as_str(),
            self.greet_text.as_str(),
            self.lyrics_compact,
            self.lyrics_online,
            self.notch_downloads,
            self.notch_send,
            self.ui_scale,
            self.notch_island,
            self.widget_style,
            self.battery_pct
        );
        text.push_str(&format!(
            "dock_surface={}\ndock_opacity={}\ndock_blur={}\nicon_round={}\nicon_background={}\n",
            self.dock_surface,
            self.dock_opacity,
            self.dock_blur,
            self.icon_round,
            self.icon_background
        ));
        text.push_str(&format!(
            "menu_logo={}\noverview_alt_tab={}\nmenubar_desktop={}\nmenubar_tray={}\n",
            self.menu_logo, self.overview_alt_tab, self.menubar_desktop, self.menubar_tray
        ));
        text.push_str(&format!(
            "stage_screen_apps={}
stage_per_screen={}
stage_minimize_to_queue={}
stage_minimize_window_alone={}
stage_overflow_to_dock={}
notch_glance_media={}
stage_sequential={}
stage_strip_pinned={}
",
            self.stage_screen_apps,
            self.stage_per_screen,
            self.stage_minimize_to_queue,
            self.stage_minimize_window_alone,
            self.stage_overflow_to_dock,
            self.notch_glance_media,
            self.stage_sequential,
            self.stage_strip_pinned
        ));
        text.push_str(&format!(
            "hud_custom={}
azr_update_notice={}
win_a_cc={}
cc_pages={}
cc_style={}
stage_tilt={}
stage_preview_mode={}
win_v_azr={}
win_p_azr={}
win_x_azr={}
clock_panel_azr={}
glass_theme={}
island_theme={}
island_edge={}
dock_mac={}
hide_snap_bar={}
",
            self.hud_custom,
            self.azr_update_notice,
            self.win_a_cc,
            self.cc_pages,
            self.cc_style,
            self.stage_tilt,
            self.stage_preview_mode.key(),
            self.win_v_azr,
            self.win_p_azr,
            self.win_x_azr,
            self.clock_panel_azr,
            self.glass_theme.key(),
            self.island_theme,
            self.island_edge,
            self.dock_mac,
            self.hide_snap_bar,
        ));
        text.push_str(&format!(
            "launchpad_key={}\nlaunchpad_icon={}\n",
            self.launchpad_key, self.launchpad_icon
        ));
        for (name, shortcut) in ["shortcut_search", "shortcut_launchpad", "shortcut_overview"]
            .into_iter()
            .zip(self.shortcuts)
        {
            if let Some(shortcut) = shortcut {
                text.push_str(&format!("{name}={}\n", shortcut.encode()));
            }
        }
        text.push_str(&format!("dock_hide_delay={}\n", self.dock_hide_delay));
        text.push_str(&format!("main_display={}\n", self.main_display));
        text.push_str(&format!(
            "pointer_mode={}\npointer_color={}\npointer_size={}\npointer_hand={}\ngame_english={}\ngame_sleep={}\ngame_fold={}\ngame_close_apps={}\nwindow_dots={}\napp_notices_top={}\nstage_hint={}\n",
            pointer::mac_key(self.pointer_mac),
            self.pointer_color.key(),
            self.pointer_size,
            self.pointer_hand,
            self.game_english,
            self.game_sleep,
            self.game_fold,
            self.game_close_apps,
            self.window_dots,
            self.app_notices_top,
            self.stage_hint
        ));
        text.push_str(&format!(
            "quick_power_actions={}\n",
            self.quick_power_actions
        ));
        text.push_str(&format!(
            "game_mode_pause_stage={}\n",
            self.game_mode_pause_stage
        ));
        text
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub blur_sigma: f32,
    pub saturation: f32,
    pub tint: [u8; 4],
    pub rim: [u8; 4],
    pub solid: [u8; 4],
    pub highlight: f32,
    pub fg: [u8; 3],
    pub liquify: bool,
}

/// Minimum cover of a panel that shows text (menus, Wi-Fi/sound lists,
/// clipboard): glass thinner than this let a bright app behind wash the text out.
pub const READABLE_PANEL_ALPHA: u8 = 225;

/// The same look with enough cover behind text to read over any app; the
/// colours of the theme (dark or light) stay.
pub fn readable_panel(look: Look) -> Look {
    panel_cover(look, READABLE_PANEL_ALPHA)
}

/// Text and icon colour on a theme-following panel (menus, Wi-Fi, Sound).
pub fn panel_ink(dark: bool) -> [u8; 3] {
    if dark {
        [255, 255, 255]
    } else {
        [24, 24, 28]
    }
}

/// Secondary text colour used on theme-following popup panels.
pub fn panel_muted_ink(dark: bool) -> [u8; 3] {
    if dark {
        [201, 208, 219]
    } else {
        [76, 80, 89]
    }
}

/// Control Center cover in the Crystal material: dark like the sound panel
/// but a little more see-through (the user's choice); other materials keep
/// their look.
pub const CC_CRYSTAL_ALPHA: u8 = 200;

pub fn control_center_panel(look: Look, material: Material) -> Look {
    if material == Material::Glass {
        panel_cover(look, CC_CRYSTAL_ALPHA)
    } else {
        look
    }
}

/// Background of the pages opened from Control Center (Win+P, Focus, Sound...).
pub fn page_look(style: u8, themed: Look, control_center: Look) -> Look {
    let cl = crate::controls::cc_look(style);
    if !cl.panel {
        return readable_panel(themed);
    }
    let mut look = panel_cover(control_center, CC_CRYSTAL_ALPHA);
    look.dark = !cl.light_text;
    if cl.bg[0] != 0 {
        (look.tint, look.solid) = (cl.bg, cl.bg);
    }
    look
}

/// At least `alpha` of cover behind the content; never thinner than before.
fn panel_cover(mut look: Look, alpha: u8) -> Look {
    look.tint[0] = look.tint[0].max(alpha);
    look.solid[0] = look.solid[0].max(alpha);
    look
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn look(s: &Settings, system_dark: bool, material: Material) -> Look {
    let dark = match (material, s.theme) {
        (Material::Black, _) => true,
        (_, Theme::Auto) => system_dark,
        (_, Theme::Dark) => true,
        (_, Theme::Light) => false,
    };
    let b = s.blur.min(100) as f32 / 100.0;
    let t = s.transparency.min(100) as f32 / 100.0;
    let (sigma_k, sat) = match s.style {
        BlurStyle::Frosted => (1.0, 1.25),
        BlurStyle::Clear => (0.45, 1.05),
        BlurStyle::Vivid => (0.85, 1.9),
    };
    let mut blur_sigma = lerp(1.0, 40.0, b) * sigma_k;
    let mut saturation: f32 = sat;
    let (tr, tg, tb, a_max, a_min) = if dark {
        (20u8, 20u8, 24u8, 232.0, 40.0)
    } else {
        (255, 255, 255, 215.0, 24.0)
    };
    let mut a = lerp(a_max, a_min, t);
    let highlight: f32;
    let (mut rim, mut solid, fg) = if dark {
        (
            [70u8, 255, 255, 255],
            [235u8, 28, 28, 32],
            [255u8, 255, 255],
        )
    } else {
        ([150, 255, 255, 255], [235, 238, 240, 246], [24, 24, 28])
    };
    let (mut tr, mut tg, mut tb) = (tr, tg, tb);
    match material {
        Material::Glass => {
            a = if dark {
                lerp(120.0, 22.0, t)
            } else {
                lerp(80.0, 18.0, t)
            };
            if !dark {
                (tr, tg, tb) = (226, 231, 240);
            }
            blur_sigma = lerp(1.5, 7.0, b) * sigma_k;
            saturation = saturation.max(1.4);
            rim = [140, 255, 255, 255];
            highlight = 0.35;
        }
        Material::Blur => {
            a = if dark {
                lerp(100.0, 30.0, t)
            } else {
                lerp(120.0, 40.0, t)
            };
            (tr, tg, tb) = if dark { (26, 28, 30) } else { (240, 242, 246) };
            blur_sigma = lerp(8.0, 36.0, b);
            saturation = 1.1;
            rim = if dark {
                [34, 255, 255, 255]
            } else {
                [60, 255, 255, 255]
            };
            highlight = 0.2;
        }
        Material::Black => {
            (tr, tg, tb) = (10, 10, 12);
            a = lerp(255.0, 225.0, t);
            saturation = 1.0;
            blur_sigma *= 0.8;
            rim = [0, 255, 255, 255];
            solid = [255, 10, 10, 12];
            highlight = 0.0;
        }
    }
    let liquify = material == Material::Glass && s.refraction;
    Look {
        dark,
        blur_sigma,
        saturation,
        tint: [a.round() as u8, tr, tg, tb],
        rim,
        solid,
        highlight,
        fg,
        liquify,
    }
}

pub fn bar_look(s: &Settings, system_dark: bool) -> Look {
    let mut t = s.clone();
    match s.menubar_style {
        BarStyle::Light => t.theme = Theme::Light,
        BarStyle::Dark => t.theme = Theme::Dark,
    }
    let mut l = look(&t, system_dark, Material::Glass);
    l.tint[0] = 238;
    l.blur_sigma = l.blur_sigma.min(14.0);
    l.saturation = 1.0;
    l.highlight = 0.25;
    l.rim[0] = l.rim[0].min(60);
    l.liquify = false;
    l
}

#[cfg(test)]
mod tests {
    #[test]
    fn power_confirmation_defaults_on_and_persists_quick_mode() {
        assert!(!Settings::parse("").quick_power_actions);
        let quick = Settings::parse("quick_power_actions=true");
        assert!(quick.quick_power_actions);
        assert!(Settings::parse(&quick.serialize()).quick_power_actions);
    }

    #[test]
    fn hardened_defaults_require_explicit_sensitive_features() {
        let s = super::Settings::default();
        assert!(!s.clipboard_history, "clipboard history requires opt-in");
        assert!(!s.lyrics_online, "online lyrics require opt-in");
        assert!(!s.notch_send, "LAN sharing requires opt-in");
        assert!(
            !s.autostart && !s.takeover,
            "first run must preserve the Windows desktop"
        );
        assert!(s.dock_enabled && s.notch_enabled && s.menubar);
        let enabled = super::Settings::parse(
            "clipboard_history=true\nlyrics_online=true\nnotch_send=true\ntakeover=true\n",
        );
        assert!(
            enabled.clipboard_history
                && enabled.lyrics_online
                && enabled.notch_send
                && enabled.takeover
        );
    }
    use super::*;

    #[test]
    fn bar_styles_force_theme_and_are_denser_than_glass() {
        let mut s = Settings::default();
        s.menubar_style = BarStyle::Light;
        let light = bar_look(&s, true);
        s.menubar_style = BarStyle::Dark;
        let dark = bar_look(&s, false);
        assert!(!light.dark && dark.dark);
        assert!(light.tint[0] >= 230 && dark.tint[0] >= 230);
        assert_eq!(BarStyle::parse("terang"), Some(BarStyle::Light));
        let again = Settings::parse(&s.serialize());
        assert_eq!(again.menubar_style, BarStyle::Dark);
    }

    #[test]
    fn legacy_glass_bar_becomes_transparent_and_light_glass_is_brighter() {
        let s = Settings::parse(
            "menubar_glass=true
menubar_style=glass
",
        );
        assert!(!s.menubar_glass, "latar kaca lama menjadi transparan");
        let mut st = Settings::default();
        st.theme = Theme::Light;
        let light = look(&st, false, Material::Glass);
        st.theme = Theme::Dark;
        let dark = look(&st, false, Material::Glass);
        assert!(
            light.tint[0] >= 40 && light.tint[0] <= 60,
            "kaca terang cukup terang: {}",
            light.tint[0]
        );
        assert!(dark.tint[0] >= 60);
    }

    #[test]
    fn roundtrip() {
        let s = Settings {
            takeover: false,
            dock: Behavior::Smart,
            notch: Behavior::Overlay,
            blur: 12,
            style: BlurStyle::Clear,
            transparency: 90,
            theme: Theme::Light,
            lang: Lang::En,
            dock_material: Material::Black,
            dock_round: 80,
            notch_material: Material::Glass,
            notch_round: 10,
            autostart: true,
            dock_hide_delay: 10,
            dock_size: 60,
            dock_gap: 10,
            dock_zoom: 200,
            dock_margin: 30,
            anim: false,
            refraction: false,
            dock_enabled: false,
            notch_enabled: false,
            notch_hover_open: false,
            win_shadow: false,
            menubar: true,
            clock_24h: false,
            menubar_glass: true,
            hot: [
                HotAction::Mission,
                HotAction::Launchpad,
                HotAction::Lock,
                HotAction::Stage,
            ],
            stage: true,
            switcher: false,
            ..Default::default()
        };
        assert_eq!(Settings::parse(&s.serialize()), s);
    }

    #[test]
    fn defaults_show_rail_visor_and_dock() {
        assert_eq!(Settings::parse("dock=smart").dock_hide_delay, 3);
        assert_eq!(Settings::parse("dock_hide_delay=8").dock_hide_delay, 3);
        let fast = Settings::parse("dock_hide_delay=1");
        assert_eq!(Settings::parse(&fast.serialize()).dock_hide_delay, 1);
        let d = Settings::default();
        assert!(
            !d.takeover && d.menubar && d.notch_enabled && d.dock_enabled && d.notch.reserves()
        );
        assert_eq!(
            (d.dock, d.menubar_style, d.autostart),
            (Behavior::Smart, BarStyle::Dark, false)
        );
    }

    #[test]
    fn dock_metrics_clamped() {
        let s = Settings::parse(
            "dock_size=500
dock_zoom=5
dock_margin=900",
        );
        assert_eq!((s.dock_size, s.dock_zoom, s.dock_margin), (72, 100, 60));
    }

    #[test]
    fn junk_is_ignored_and_clamped() {
        let s = Settings::parse(
            "\u{feff}blur=999\ntransparency=-5\ndock=banana\nwat\ntheme=gelap\n#x=1",
        );
        assert_eq!(s.blur, 100);
        assert_eq!(s.transparency, 0);
        assert_eq!(s.dock, Behavior::Smart);
        assert_eq!(s.theme, Theme::Dark);
    }

    #[test]
    fn behavior_maps_to_policy() {
        assert_eq!(Behavior::Fixed.mode(), Mode::Always);
        assert!(Behavior::Fixed.reserves());
        assert!(!Behavior::Overlay.reserves());
        assert_eq!(Behavior::Overlay.mode(), Mode::Always);
        assert_eq!(Behavior::Smart.mode(), Mode::AutoHide);
        assert!(!Behavior::Smart.reserves());
        for old in ["autohide", "peek", "smart"] {
            assert_eq!(Behavior::parse(old), Some(Behavior::Smart));
        }
    }

    #[test]
    fn materials_differ() {
        let s = Settings::default();
        let g = look(&s, false, Material::Glass);
        let k = look(&s, false, Material::Black);
        assert!(!g.dark && k.dark, "hitam selalu gelap");
        assert!(g.tint[0] < k.tint[0], "alfa: glass < black");
        assert_eq!(Material::parse("clear"), Some(Material::Glass));
    }

    #[test]
    fn round_factor_scales() {
        assert!((round_factor(50) - 1.0).abs() < 1e-6);
        assert!(round_factor(0) < 0.5 && round_factor(100) > 1.5);
    }

    #[test]
    fn blur_material_is_foggier_than_glass_and_follows_theme() {
        let s = Settings::default();
        let glass = look(&s, true, Material::Glass);
        let blur = look(&s, true, Material::Blur);
        assert!(
            blur.blur_sigma > glass.blur_sigma * 1.5,
            "blur {} vs glass {}",
            blur.blur_sigma,
            glass.blur_sigma
        );
        assert!(glass.liquify && !blur.liquify, "Crystal = gaya Liquify");
        assert!(
            glass.blur_sigma <= 7.0 && glass.rim[0] == 140,
            "Liquify: blur tipis, kilau atas 55%"
        );
        let no_refr = Settings {
            refraction: false,
            ..Settings::default()
        };
        assert!(
            !look(&no_refr, true, Material::Glass).liquify,
            "refraksi dimatikan: kaca biasa"
        );
        assert!(blur.dark && !look(&s, false, Material::Blur).dark);
        assert!(
            blur.tint[0] >= 60 && blur.rim[0] > 0 && blur.rim[0] < 60,
            "rim Blur sangat tipis"
        );
        assert_eq!(Material::parse("blur"), Some(Material::Blur));
        assert_eq!(Material::Blur.key(), "blur");
        assert_eq!(Material::ALL.len(), 3);
    }

    #[test]
    fn notch_greeting_settings_round_trip() {
        let s = Settings::parse(
            "notch_idle=1\ngreet_name=  Rani =)  \ngreet_text=Semangat, \u{1F680}!\n",
        );
        assert_eq!(s.notch_idle, 1);
        assert_eq!(s.greet_name.as_str(), "Rani =)");
        let again = Settings::parse(&s.serialize());
        assert_eq!(
            (again.notch_idle, again.greet_name, again.greet_text),
            (1, s.greet_name, s.greet_text)
        );
        assert_eq!(Settings::default().notch_idle, 0);
        assert_eq!(
            Settings::parse(&Settings::parse("notch_idle=2\n").serialize()).notch_idle,
            2,
            "musik & lirik"
        );
        assert_eq!(Settings::parse("notch_idle=9\n").notch_idle, 2);
        let d = Settings::default();
        assert!(
            d.lyrics_compact && !d.lyrics_online,
            "online lyrics require opt-in"
        );
        let off = Settings::parse(
            &Settings::parse("lyrics_online=false\nlyrics_compact=0\nnotch_downloads=0\n")
                .serialize(),
        );
        assert!(!off.lyrics_online && !off.lyrics_compact && !off.notch_downloads);
        assert!(d.notch_downloads, "unduhan di notch aktif bawaan");
        assert!(!d.notch_send, "LAN sharing requires opt-in");
        assert!(!Settings::parse(&Settings::parse("notch_send=0\n").serialize()).notch_send);
        assert!(Settings::default().greet_name.is_empty());
        assert_eq!(ShortText::new("a\nb").as_str(), "ab");
        let long = "é".repeat(80);
        let t = ShortText::new(&long);
        assert!(t.as_str().len() <= 96 && t.as_str().chars().all(|c| c == 'é'));
    }

    #[test]
    fn multicolor_accent_and_icon_variant_round_trip() {
        let s = Settings::parse("accent=255\nicon_variant=2\n");
        assert_eq!(s.accent, ACCENT_MULTI);
        assert_eq!(s.icon_variant, 2);
        let again = Settings::parse(&s.serialize());
        assert_eq!((again.accent, again.icon_variant), (ACCENT_MULTI, 2));
        assert_eq!(Settings::parse("accent=9\n").accent, 8);
    }

    #[test]
    fn brand_red_can_be_picked_as_the_accent_and_survives_a_restart() {
        let s = Settings::parse("accent=8\n");
        assert_eq!(ACCENTS[s.accent as usize], BRAND_RED);
        assert_eq!(BRAND_RED, [0xCC, 0x2C, 0x2C]);
        assert_eq!(Settings::parse(&s.serialize()).accent, 8);
    }

    #[test]
    fn blur_style_option_is_gone_and_always_clear() {
        let s = Settings::parse(
            "style=vivid
menubar_material=true
",
        );
        assert_eq!(s.style, BlurStyle::Clear);
        assert!(s.menubar_material);
        assert!(Settings::default().style == BlurStyle::Clear);
    }

    #[test]
    fn look_responds_to_controls() {
        let mut s = Settings::default();
        let base = look(&s, true, Material::Glass);
        s.blur = 20;
        assert!(look(&s, true, Material::Glass).blur_sigma < base.blur_sigma);
        s = Settings::default();
        s.transparency = 100;
        assert!(look(&s, true, Material::Glass).tint[0] < base.tint[0]);
        s = Settings::default();
        s.theme = Theme::Light;
        assert!(!look(&s, true, Material::Glass).dark);
        s.theme = Theme::Auto;
        assert!(look(&s, true, Material::Glass).dark && !look(&s, false, Material::Glass).dark);
    }

    #[test]
    fn scale_island_and_widget_style_round_trip() {
        let s = Settings::parse("ui_scale=125%\nnotch_island=1\nwidget_style=1\n");
        assert_eq!((s.ui_scale, s.notch_island, s.widget_style), (125, true, 1));
        let again = Settings::parse(&s.serialize());
        assert_eq!(
            (again.ui_scale, again.notch_island, again.widget_style),
            (125, true, 1)
        );
        assert_eq!(Settings::parse("ui_scale=999").ui_scale, 200);
        assert_eq!(Settings::default().ui_scale, 100);
        assert_eq!(
            Settings::parse(&Settings::parse("battery_pct=2").serialize()).battery_pct,
            2
        );
        assert_eq!(Settings::parse("battery_pct=9").battery_pct, 2);
        assert_eq!(Settings::default().battery_pct, 2);
    }
}

/// Independent Dock surface, including alpha-correct remote rendering fallback.
pub fn dock_look(s: &Settings, system_dark: bool) -> Look {
    let mut look = look(s, system_dark, s.dock_material);
    let opacity = (s.dock_opacity.min(100) as f32 * 2.55).round() as u8;
    let blur = s.dock_blur.min(100) as f32 / 100.0;
    // Ease the tint on glass and blur, while preserving the fully opaque endpoint.
    look.tint[0] = if opacity == 255 {
        opacity
    } else {
        opacity - opacity / 12
    };
    look.solid[0] = opacity;
    match s.dock_surface.min(3) {
        0 => {
            look.blur_sigma = 1.5 + 26.5 * blur;
            look.saturation = 1.45;
            look.rim = [150, 255, 255, 255];
            look.highlight = 0.7;
            look.liquify = s.refraction;
        }
        1 => {
            look.blur_sigma = 8.0 + 28.0 * blur;
            look.saturation = 1.1;
            look.rim = [82, 255, 255, 255];
            look.highlight = 0.2;
            look.liquify = false;
        }
        2 => {
            look.tint[0] = 0;
            look.solid[0] = 0;
            look.blur_sigma = 0.0;
            look.saturation = 1.0;
            look.rim[0] = 0;
            look.highlight = 0.0;
            look.liquify = false;
        }
        _ => {
            look.tint[0] = 255;
            look.solid[0] = 255;
            look.rim[0] = 60;
            look.highlight = 0.0;
            look.liquify = false;
        }
    }
    look
}

#[cfg(test)]
mod launchpad_pref_tests {
    use super::*;

    #[test]
    fn custom_shortcuts_round_trip_without_changing_legacy_presets() {
        use crate::shortcuts::{Chord, ALT, CTRL, SHIFT};
        let settings = Settings {
            launchpad_key: 2,
            shortcuts: [
                Chord::new(ALT, 0x20),
                Chord::new(CTRL | SHIFT, b'L' as u16),
                Chord::new(CTRL | ALT, b'O' as u16),
            ],
            ..Settings::default()
        };
        let restored = Settings::parse(&settings.serialize());
        assert_eq!(restored.shortcuts, settings.shortcuts);
        assert_eq!(restored.launchpad_key, 2);
        assert_eq!(Settings::parse("launchpad_key=2").shortcuts, [None; 3]);
    }

    #[test]
    fn overview_alt_tab_defaults_to_azr_and_honors_explicit_opt_out() {
        assert!(Settings::parse("switcher=true\n").overview_alt_tab);
        assert!(!Settings::parse("overview_alt_tab=false\n").overview_alt_tab);
        let selected = Settings::parse("overview_alt_tab=true\n");
        assert!(Settings::parse(&selected.serialize()).overview_alt_tab);
    }

    #[test]
    fn launchpad_defaults_and_changes_survive_reload() {
        let defaults = Settings::parse("");
        assert_eq!(defaults.launchpad_key, 0);
        assert_eq!(defaults.launchpad_icon, 0);
        let settings = Settings::parse("launchpad_key=2\nlaunchpad_icon=3\n");
        let restored = Settings::parse(&settings.serialize());
        assert_eq!(restored.launchpad_key, 2);
        assert_eq!(restored.launchpad_icon, 3);
    }
}

#[cfg(test)]
mod operation_option_tests {
    use super::*;

    #[test]
    fn window_management_uses_the_owner_selected_behavior() {
        for s in [
            Settings::default(),
            Settings::first_launch(),
            Settings::parse(""),
        ] {
            assert_eq!(s.stage_screen_apps, 1, "one app on the main screen");
            assert!(
                s.stage_minimize_to_queue,
                "minimize goes to the right queue"
            );
            assert!(
                s.stage_minimize_window_alone,
                "only the selected window moves"
            );
            assert!(s.stage_sequential && s.stage_desktop_click && s.game_mode_pause_stage);
            assert_ne!(s.notch, Behavior::Maximized, "top bar mode is unchanged");
        }
        for s in [Settings::default(), Settings::parse("")] {
            assert!(
                !s.stage_overflow_to_dock,
                "full queue still returns to screen"
            );
            assert!(
                !s.notch_glance_media,
                "greeting mode keeps the small music tile"
            );
        }
    }

    #[test]
    fn new_install_gets_the_owner_look_and_feel() {
        let s = Settings::first_launch();
        assert!(s.takeover && s.autostart && s.quick_power_actions);
        assert_eq!(s.notch, Behavior::Fixed);
        assert_eq!(s.lang, Lang::Vi);
        assert_eq!((s.dock_size, s.dock_gap, s.notch_round), (45, 4, 60));
        assert!(!s.downloads_stack && s.menubar_tray && s.notch_glance_media);
        assert_eq!((s.menu_logo, s.launchpad_key, s.launchpad_icon), (2, 1, 3));
        assert_eq!(s.shortcuts[0], crate::shortcuts::Chord::parse("2,32"));
    }

    #[test]
    fn updating_azr_does_not_change_the_users_look_until_a_theme_is_picked() {
        for s in [
            Settings::parse(""),
            Settings::first_launch(),
            Settings::parse("glass_theme=neon"),
        ] {
            assert_eq!(s.glass_theme, GlassTheme::Custom);
            assert!(!s.island_theme);
            assert_eq!(s.control_center_style(), s.cc_style);
        }
        let on = Settings::parse("glass_theme=crystal\nisland_theme=true");
        let again = Settings::parse(&on.serialize());
        assert_eq!(again.glass_theme, GlassTheme::Crystal);
        assert!(again.island_theme);
    }

    #[test]
    fn the_island_gets_the_docks_edge_only_when_asked_and_keeps_its_own_look() {
        for s in [Settings::parse(""), Settings::first_launch()] {
            assert!(!s.island_edge);
        }
        let on = Settings::parse("island_edge=true\nnotch_material=blur");
        let again = Settings::parse(&on.serialize());
        assert!(again.island_edge && !again.island_theme);
        assert_eq!(again.notch_material, Material::Blur);
        assert!(!Settings::parse("island_edge=maybe").island_edge);
    }

    #[test]
    fn a_new_user_gets_the_good_parts_without_looking_for_switches() {
        let s = Settings::first_launch();
        assert!(s.window_dots && s.dock_mac && s.game_english);
        assert!(s.win_a_cc && s.cc_pages && s.win_v_azr && s.clipboard_history);
        assert!(s.win_x_azr && s.win_p_azr && s.clock_panel_azr && s.hud_custom && s.hide_snap_bar);
        assert!(s.stage_overflow_to_dock && s.stage_strip_pinned);
        // Leaves the PC, or shares files over the network: still asks first.
        assert!(!s.lyrics_online && !s.notch_send);
    }

    #[test]
    fn turning_on_stage_brings_the_separate_screens_and_zalo_goes_up_by_itself() {
        for s in [
            Settings::parse(""),
            Settings::parse("stage=true"),
            Settings::first_launch(),
        ] {
            assert!(s.stage_per_screen && s.app_notices_top);
        }
        let off = Settings::parse("stage_per_screen=false\napp_notices_top=false");
        let off = Settings::parse(&off.serialize());
        assert!(
            !off.stage_per_screen && !off.app_notices_top,
            "a choice stays"
        );
    }

    #[test]
    fn an_update_leaves_the_windows_buttons_of_someone_who_uses_azr_already() {
        assert!(!Settings::parse("").window_dots);
        let on = Settings::parse(&Settings::parse("window_dots=true").serialize());
        assert!(on.window_dots);
    }

    #[test]
    fn a_match_folds_windows_by_itself_but_closes_apps_only_when_asked() {
        for s in [Settings::parse(""), Settings::first_launch()] {
            assert!(s.game_fold && !s.game_close_apps);
        }
        let set = Settings::parse("game_fold=false\ngame_close_apps=true");
        let again = Settings::parse(&set.serialize());
        assert!(!again.game_fold && again.game_close_apps);
    }

    #[test]
    fn azr_closes_itself_in_games_unless_the_user_switched_that_off() {
        assert!(Settings::parse("").game_sleep && Settings::first_launch().game_sleep);
        let off = Settings::parse(&Settings::parse("game_sleep=false").serialize());
        assert!(!off.game_sleep);
    }

    #[test]
    fn an_update_leaves_unikey_alone_in_games_until_the_switch_is_on() {
        assert!(!Settings::parse("").game_english);
        let on = Settings::parse(&Settings::parse("game_english=true").serialize());
        assert!(on.game_english);
    }

    #[test]
    fn an_update_leaves_the_dock_as_before_until_its_extras_are_switched_on() {
        assert!(!Settings::parse("").dock_mac);
        let on = Settings::parse("dock_mac=true");
        let again = Settings::parse(&on.serialize());
        assert!(again.dock_mac);
    }

    #[test]
    fn the_three_old_dock_switches_carry_over_to_the_single_one() {
        let old = "dock_even_icons=true\ndock_hop=true\ndock_badges=true";
        assert!(Settings::parse(old).dock_mac);
        assert!(!Settings::parse("dock_even_icons=false\ndock_hop=false").dock_mac);
    }

    #[test]
    fn picking_a_theme_and_going_back_keeps_the_old_choices() {
        let mut s = Settings::parse("cc_style=3\ndock_surface=2\nnotch_material=blur");
        s.glass_theme = GlassTheme::Raised;
        assert_eq!(s.control_center_style(), 1);
        assert!(
            !s.island_follows_theme(),
            "the island changes only when asked"
        );
        s.island_theme = true;
        assert!(s.island_follows_theme());
        s.glass_theme = GlassTheme::Custom;
        assert!(!s.island_follows_theme());
        assert_eq!((s.control_center_style(), s.dock_surface), (3, 2));
        assert_eq!(s.notch_material, Material::Blur);
    }

    #[test]
    fn background_controls_show_only_while_they_change_something() {
        assert!(Settings::parse("").own_background());
        for t in GlassTheme::ALL {
            let s = Settings::parse(&format!("glass_theme={}\ncc_style=3", t.key()));
            assert_eq!(s.own_background(), s.control_center_style() == s.cc_style);
        }
    }

    #[test]
    fn an_update_leaves_win_x_with_windows_until_the_user_asks() {
        assert!(!Settings::parse("").win_x_azr);
        let on = Settings::parse("win_x_azr=true");
        assert!(on.win_x_azr && Settings::parse(&on.serialize()).win_x_azr);
    }

    #[test]
    fn an_update_leaves_win_p_with_windows_until_the_user_asks() {
        assert!(!Settings::parse("").win_p_azr);
        let on = Settings::parse("win_p_azr=true");
        assert!(on.win_p_azr && Settings::parse(&on.serialize()).win_p_azr);
    }

    #[test]
    fn an_update_leaves_the_clock_with_windows_panel_until_the_option_is_on() {
        assert!(!Settings::parse("").clock_panel_azr);
        let on = Settings::parse("clock_panel_azr=true");
        assert!(on.clock_panel_azr && Settings::parse(&on.serialize()).clock_panel_azr);
    }

    #[test]
    fn an_update_leaves_control_center_pages_off_until_the_user_asks() {
        assert!(!Settings::parse("").cc_pages);
        let on = Settings::parse("cc_pages=true");
        assert!(on.cc_pages && Settings::parse(&on.serialize()).cc_pages);
    }

    #[test]
    fn new_install_gets_azr_volume_popup_win_a_and_glass_control_center() {
        let s = Settings::first_launch();
        assert!(s.hud_custom && s.win_a_cc && s.win_v_azr && s.clipboard_history);
        assert!(s.azr_update_notice);
        assert!(
            s.hide_snap_bar,
            "drag-to-top snap bar hidden for new installs"
        );
        assert!(
            !Settings::parse("").hide_snap_bar,
            "existing users keep Windows' bar"
        );
        assert!(Settings::parse(&s.serialize()).hide_snap_bar);
        assert_eq!(s.cc_style, 1);
        assert!(!s.stage_tilt, "the queue tilt remains configurable");
        let old = Settings::parse("");
        assert!(!old.hud_custom && !old.win_a_cc && !old.win_v_azr && !old.stage_tilt);
        assert!(
            old.azr_update_notice,
            "update notices stay enabled by default"
        );
        assert_eq!(old.cc_style, 0, "existing users keep today's look");
        let t = Settings::parse(
            "hud_custom=true
azr_update_notice=false
win_a_cc=true
cc_style=3
stage_tilt=true
",
        );
        assert!(t.hud_custom && t.win_a_cc && t.stage_tilt);
        assert!(!t.azr_update_notice);

        assert_eq!(t.cc_style, 3);
        assert_eq!(Settings::parse("cc_style=9").cc_style, 3, "clamped");
        assert_eq!(Settings::parse(&t.serialize()), t);
    }

    #[test]
    fn control_center_in_crystal_is_dark_but_lighter_than_the_sound_panel() {
        let glass = look(&Settings::default(), true, Material::Glass);
        let cc = control_center_panel(glass, Material::Glass);
        assert!(cc.tint[0] >= CC_CRYSTAL_ALPHA);
        assert!(
            CC_CRYSTAL_ALPHA < READABLE_PANEL_ALPHA,
            "a bit more see-through"
        );
        let blur = look(&Settings::default(), true, Material::Blur);
        assert_eq!(
            control_center_panel(blur, Material::Blur),
            blur,
            "other materials unchanged"
        );
    }

    #[test]
    fn pages_have_the_background_of_the_control_center_they_belong_to() {
        let light = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        let themed = look(&light, false, Material::Blur);
        let panel = look(&Settings::default(), true, Material::Blur);
        let dark_glass = page_look(1, themed, panel);
        assert!(dark_glass.dark, "white text even in the light theme");
        assert_eq!(&dark_glass.tint[1..], &panel.tint[1..]);
        assert_eq!(dark_glass.blur_sigma, panel.blur_sigma);
        assert!(
            dark_glass.tint[0] >= CC_CRYSTAL_ALPHA,
            "text stays readable"
        );
        for style in [2, 3] {
            let cl = crate::controls::cc_look(style);
            let page = page_look(style, themed, panel);
            assert_eq!((page.tint, page.solid), (cl.bg, cl.bg));
            assert_eq!(page.dark, !cl.light_text);
        }
    }

    #[test]
    fn with_the_classic_control_center_pages_keep_the_theme_colours() {
        let themed = look(&Settings::default(), false, Material::Blur);
        let panel = look(&Settings::default(), true, Material::Blur);
        assert_eq!(page_look(0, themed, panel), readable_panel(themed));
    }

    #[test]
    fn menus_and_clipboard_stay_readable_over_any_app() {
        let glass = look(&Settings::default(), true, Material::Glass);
        let r = readable_panel(glass);
        assert!(
            r.tint[0] >= READABLE_PANEL_ALPHA,
            "almost opaque behind text"
        );
        assert_eq!(&r.tint[1..], &glass.tint[1..], "theme colour kept");
        assert_eq!(r.fg, glass.fg, "text colour kept");
        let mut solid = glass;
        solid.tint[0] = 250;
        assert_eq!(readable_panel(solid).tint[0], 250, "never made thinner");
    }

    #[test]
    fn stage_preview_mode_has_three_options_and_migrates_old_settings() {
        assert_eq!(
            Settings::parse("").stage_preview_mode,
            StagePreviewMode::HoverLive
        );
        assert_eq!(
            Settings::parse("stage_live=false").stage_preview_mode,
            StagePreviewMode::Static
        );
        assert_eq!(
            Settings::parse("stage_live=true").stage_preview_mode,
            StagePreviewMode::HoverLive
        );
        assert_eq!(
            Settings::parse("stage_live=true\nstage_preview_mode=none").stage_preview_mode,
            StagePreviewMode::None
        );
        for mode in [
            StagePreviewMode::None,
            StagePreviewMode::Static,
            StagePreviewMode::HoverLive,
        ] {
            let mut s = Settings::default();
            s.stage_preview_mode = mode;
            assert_eq!(Settings::parse(&s.serialize()).stage_preview_mode, mode);
        }
        assert!(
            !Settings::default().serialize().contains("admin_games="),
            "admin helper is always managed by the Alt+Tab switcher, not a user setting"
        );
    }

    #[test]
    fn a_new_user_starts_with_stage_and_is_told_once_where_apps_go() {
        let mut s = Settings::first_launch();
        assert!(s.stage && s.stage_hint);
        s.stage_hint = false;
        assert!(!Settings::parse(&s.serialize()).stage_hint, "said once");
        // Someone who uses Azr already chose for themselves, and knows.
        for old in ["", "stage=true", "stage=false"] {
            assert!(!Settings::parse(old).stage_hint);
        }
        assert!(!Settings::parse("").stage);
    }

    #[test]
    fn new_install_uses_the_queue_and_nothing_personal() {
        let s = Settings::first_launch();
        assert!(s.stage_minimize_to_queue && s.stage_sequential);
        assert_eq!(s.stage_screen_apps, 1);
        assert!(
            s.greet_name.as_str().is_empty(),
            "greets with the Windows name"
        );
        assert_eq!(s.main_display, 0, "uses the primary screen");
    }

    #[test]
    fn an_existing_settings_file_keeps_every_old_choice() {
        let s = Settings::parse(
            "stage=true
notch=smart
launchpad_key=1
stage_media=true",
        );
        assert_eq!(s.stage_screen_apps, 1);
        assert!(s.stage_minimize_to_queue && !s.stage_overflow_to_dock);
        assert!(!s.notch_glance_media);
        assert_eq!(s.notch, Behavior::Smart);
        assert_eq!(s.launchpad_key, 1);
        assert!(s.stage && s.stage_media);
    }

    #[test]
    fn game_mode_pause_is_fixed_on_and_legacy_values_are_ignored() {
        assert!(Settings::parse("stage=true\ngame_mode_pause_stage=false").game_mode_pause_stage);
        assert!(Settings::first_launch().game_mode_pause_stage);
        let mut s = Settings::default();
        s.game_mode_pause_stage = false;
        assert!(Settings::parse(&s.serialize()).game_mode_pause_stage);
    }

    #[test]
    fn queue_options_are_saved_and_read_back() {
        let s = Settings::parse(
            "stage_screen_apps=3
stage_minimize_to_queue=true
stage_overflow_to_dock=true
notch_glance_media=true",
        );
        assert_eq!(s.stage_screen_apps, 3);
        assert!(s.stage_minimize_to_queue && s.stage_overflow_to_dock && s.notch_glance_media);
        let back = Settings::parse(&s.serialize());
        assert_eq!(back.stage_screen_apps, 3);
        assert!(back.stage_minimize_to_queue && back.stage_overflow_to_dock);
        assert!(back.notch_glance_media);
    }

    #[test]
    fn screen_app_count_stays_between_one_and_three() {
        for (v, want) in [
            ("0", 1),
            ("1", 1),
            ("2", 2),
            ("3", 3),
            ("4", 1),
            ("x", 1),
            ("", 1),
        ] {
            let s = Settings::parse(&format!("stage_screen_apps={v}"));
            assert_eq!(s.stage_screen_apps, want, "value {v:?}");
        }
    }

    #[test]
    fn old_stage_trigger_key_from_the_first_draft_is_ignored() {
        let s = Settings::parse("stage_trigger=minimize");
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn strip_pinned_setting_round_trips() {
        assert!(!Settings::default().stage_strip_pinned);
        let s = Settings::parse("stage_strip_pinned=true");
        assert!(s.stage_strip_pinned);
        assert!(Settings::parse(&s.serialize()).stage_strip_pinned);
    }

    #[test]
    fn stage_slide_order_is_fixed_to_sequential() {
        assert!(Settings::default().stage_sequential);
        let s = Settings::parse("stage_sequential=false");
        assert!(s.stage_sequential);
        assert!(Settings::parse(&s.serialize()).stage_sequential);
    }

    #[test]
    fn top_bar_can_hide_when_a_window_is_maximized() {
        let s = Settings::parse("notch=maximized");
        assert_eq!(s.notch, Behavior::Maximized);
        assert_eq!(Settings::parse(&s.serialize()).notch, Behavior::Maximized);
        assert_eq!(Behavior::Maximized.mode(), Mode::HideWhenMaximized);
        assert!(
            Behavior::Maximized.reserves(),
            "keeps its space while nothing is maximized"
        );
    }

    #[test]
    fn the_mouse_pointer_stays_windows_own_until_chosen_and_the_choice_is_kept() {
        for s in [
            Settings::default(),
            Settings::first_launch(),
            Settings::parse("pointer_mode=neon"),
        ] {
            assert!(!s.pointer_mac);
        }
        let on =
            Settings::parse("pointer_mode=keep_in_game\npointer_color=white\npointer_size=140");
        let again = Settings::parse(&on.serialize());
        assert!(again.pointer_mac);
        assert_eq!(again.pointer_color, PointerColor::White);
        assert_eq!(again.pointer_size, 140);
        assert_eq!(Settings::default().pointer_size, 100);
        // The hand over apps is its own switch, with Windows' pointer too.
        assert!(!again.pointer_hand);
        let hand = Settings::parse(&Settings::parse("pointer_hand=true").serialize());
        assert!(hand.pointer_hand && !hand.pointer_mac);
        assert!(!Settings::parse("pointer_hand=maybe").pointer_hand);
        assert_eq!(Settings::parse("pointer_size=3").pointer_size, 50);
        assert_eq!(Settings::parse("pointer_size=big").pointer_size, 100);
    }

    #[test]
    fn a_stage_per_screen_turned_off_or_on_is_remembered() {
        let mut s = Settings::first_launch();
        for chosen in [false, true] {
            s.stage_per_screen = chosen;
            assert_eq!(Settings::parse(&s.serialize()).stage_per_screen, chosen);
        }
    }
}

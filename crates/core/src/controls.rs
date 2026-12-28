pub const COLS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Wifi,
    Bluetooth,
    Hotspot,
    Share,
    Airplane,
    NowPlaying,
    Stage,
    Mirror,
    Focus,
    DarkMode,
    Screenshot,
    Display,
    Sound,
    Battery,
    BatterySaver,
    Lock,
    Mission,
    Apps,
    Calculator,
    Timer,
}

pub const ALL: [Kind; 20] = [
    Kind::Wifi,
    Kind::Bluetooth,
    Kind::Hotspot,
    Kind::Share,
    Kind::Airplane,
    Kind::NowPlaying,
    Kind::Stage,
    Kind::Mirror,
    Kind::Focus,
    Kind::DarkMode,
    Kind::Screenshot,
    Kind::Display,
    Kind::Sound,
    Kind::Battery,
    Kind::BatterySaver,
    Kind::Lock,
    Kind::Mission,
    Kind::Apps,
    Kind::Calculator,
    Kind::Timer,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Connectivity,
    Display,
    Sound,
    Media,
    Battery,
    Utilities,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Connectivity,
        Category::Display,
        Category::Sound,
        Category::Media,
        Category::Battery,
        Category::Utilities,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Category::Connectivity => "Connectivity",
            Category::Display => "Display & Brightness",
            Category::Sound => "Sound",
            Category::Media => "Playing",
            Category::Battery => "Battery",
            Category::Utilities => "Utilities",
        }
    }
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Wifi => "wifi",
            Kind::Bluetooth => "bluetooth",
            Kind::Hotspot => "hotspot",
            Kind::Share => "share",
            Kind::Airplane => "airplane",
            Kind::NowPlaying => "nowplaying",
            Kind::Stage => "stage",
            Kind::Mirror => "mirror",
            Kind::Focus => "focus",
            Kind::DarkMode => "dark",
            Kind::Screenshot => "screenshot",
            Kind::Display => "display",
            Kind::Sound => "sound",
            Kind::Battery => "battery",
            Kind::BatterySaver => "battery-saver",
            Kind::Lock => "lock",
            Kind::Mission => "mission",
            Kind::Apps => "apps",
            Kind::Calculator => "calculator",
            Kind::Timer => "timer",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        ALL.into_iter().find(|k| k.key() == s.trim())
    }

    pub fn size(self) -> (usize, usize) {
        match self {
            Kind::Wifi
            | Kind::Bluetooth
            | Kind::Hotspot
            | Kind::Share
            | Kind::Focus
            | Kind::Battery
            | Kind::BatterySaver => (2, 1),
            Kind::NowPlaying => (2, 2),
            Kind::Display | Kind::Sound => (4, 1),
            _ => (1, 1),
        }
    }

    pub fn category(self) -> Category {
        match self {
            Kind::Wifi
            | Kind::Bluetooth
            | Kind::Hotspot
            | Kind::Share
            | Kind::Airplane
            | Kind::Mirror => Category::Connectivity,
            Kind::Display | Kind::DarkMode => Category::Display,
            Kind::Sound => Category::Sound,
            Kind::NowPlaying => Category::Media,
            Kind::Battery | Kind::BatterySaver => Category::Battery,
            _ => Category::Utilities,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Wifi => "Wi-Fi",
            Kind::Bluetooth => "Bluetooth",
            Kind::Hotspot => "Hotspot",
            Kind::Share => "Nearby",
            Kind::Airplane => "Airplane Mode",
            Kind::NowPlaying => "Playing",
            Kind::Stage => "Window manager",
            Kind::Mirror => "Screen Mirroring",
            Kind::Focus => "Focus",
            Kind::DarkMode => "Dark Mode",
            Kind::Screenshot => "Screenshot",
            Kind::Display => "Display",
            Kind::Sound => "Sound",
            Kind::Battery => "Battery",
            Kind::BatterySaver => "Battery Saver",
            Kind::Lock => "Lock Screen",
            Kind::Mission => "Overview",
            Kind::Apps => "Applications",
            Kind::Calculator => "Calculator",
            Kind::Timer => "Timer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Size {
    pub w: usize,
    pub h: usize,
}

impl Size {
    pub const S: Size = Size { w: 1, h: 1 };
    pub const M: Size = Size { w: 2, h: 1 };
    pub const L: Size = Size { w: 2, h: 2 };

    pub fn key(self) -> String {
        format!("{}x{}", self.w, self.h)
    }

    pub fn parse(s: &str) -> Option<Size> {
        match s.trim() {
            "s" => Some(Size::S),
            "m" => Some(Size::M),
            "l" => Some(Size::L),
            t => {
                let (a, b) = t.split_once('x')?;
                Some(Size {
                    w: a.trim().parse().ok()?,
                    h: b.trim().parse().ok()?,
                })
            }
        }
    }
}

impl Kind {
    pub fn resizable(self) -> bool {
        true
    }

    pub fn max_size(self) -> Size {
        match self {
            Kind::NowPlaying => Size { w: 4, h: 4 },
            _ => Size { w: 4, h: 2 },
        }
    }

    pub fn default_size(self) -> Size {
        let (w, h) = self.size();
        Size { w, h }
    }

    pub fn clamp(self, w: usize, h: usize) -> Size {
        let m = self.max_size();
        Size {
            w: w.clamp(1, m.w.min(COLS)),
            h: h.clamp(1, m.h),
        }
    }

    pub fn dims(self, s: Size) -> (usize, usize) {
        let c = self.clamp(s.w, s.h);
        (c.w, c.h)
    }
}

pub fn cells_for(span: f32, cell: f32, gap: f32) -> usize {
    (((span + gap) / (cell + gap)).round().max(1.0)) as usize
}

pub fn default_layout() -> Vec<Kind> {
    vec![
        Kind::Wifi,
        Kind::NowPlaying,
        Kind::Bluetooth,
        Kind::Share,
        Kind::Stage,
        Kind::Mission,
        Kind::DarkMode,
        Kind::Screenshot,
        Kind::Focus,
        Kind::Display,
        Kind::Sound,
        Kind::BatterySaver,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub kind: Kind,
    pub col: usize,
    pub row: usize,
    pub w: usize,
    pub h: usize,
}

pub fn layout(kinds: &[Kind]) -> (Vec<Placed>, usize) {
    layout_sized(kinds, &|k| k.default_size())
}

pub fn layout_sized(kinds: &[Kind], size_of: &dyn Fn(Kind) -> Size) -> (Vec<Placed>, usize) {
    let mut occ: Vec<[bool; COLS]> = Vec::new();
    let mut out = Vec::new();
    for &k in kinds {
        let (w, h) = k.dims(size_of(k));
        let mut row = 0;
        'find: loop {
            while occ.len() < row + h {
                occ.push([false; COLS]);
            }
            for col in 0..=(COLS - w) {
                let free = (0..h).all(|dy| (0..w).all(|dx| !occ[row + dy][col + dx]));
                if free {
                    for dy in 0..h {
                        for dx in 0..w {
                            occ[row + dy][col + dx] = true;
                        }
                    }
                    out.push(Placed {
                        kind: k,
                        col,
                        row,
                        w,
                        h,
                    });
                    break 'find;
                }
            }
            row += 1;
        }
    }
    (out, occ.len())
}

pub fn to_text(kinds: &[Kind]) -> String {
    kinds.iter().map(|k| k.key()).collect::<Vec<_>>().join(",")
}

pub fn from_text(s: &str) -> Vec<Kind> {
    let mut v: Vec<Kind> = Vec::new();
    for part in s.split(',') {
        if let Some(k) = Kind::parse(part.split(':').next().unwrap_or("")) {
            if !v.contains(&k) {
                v.push(k);
            }
        }
    }
    if v.is_empty() {
        default_layout()
    } else {
        v
    }
}

pub fn to_text_sized(kinds: &[Kind], sizes: &std::collections::HashMap<Kind, Size>) -> String {
    kinds
        .iter()
        .map(|k| match sizes.get(k) {
            Some(s) if *s != k.default_size() => format!("{}:{}", k.key(), s.key()),
            _ => k.key().to_string(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn from_text_sized(s: &str) -> (Vec<Kind>, std::collections::HashMap<Kind, Size>) {
    let kinds = from_text(s);
    let mut sizes = std::collections::HashMap::new();
    for part in s.split(',') {
        let mut it = part.split(':');
        if let (Some(k), Some(sz)) = (
            it.next().and_then(Kind::parse),
            it.next().and_then(Size::parse),
        ) {
            if k.resizable() {
                sizes.insert(k, sz);
            }
        }
    }
    (kinds, sizes)
}

/// Look of the Control Center panel for a `cc_style` setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CcLook {
    /// Draw one rounded container behind all tiles.
    pub panel: bool,
    /// Factor applied to tile sizes and spacing.
    pub scale: f32,
    /// Container fill, `[a, r, g, b]` (ignored when the container is glass).
    pub bg: [u8; 4],
    /// Container 1px border, `[a, r, g, b]`.
    pub border: [u8; 4],
    /// Text and icons are dark (light panel).
    pub light_text: bool,
}

/// 0 = classic (unchanged), 1 = dark glass, 2 = solid dark, 3 = light.
pub fn cc_look(style: u8) -> CcLook {
    let dark = |bg| CcLook {
        panel: true,
        scale: 0.85,
        bg,
        border: [26, 255, 255, 255],
        light_text: false,
    };
    match style {
        1 => dark([0, 0, 0, 0]),
        2 => dark([255, 31, 31, 31]),
        3 => CcLook {
            bg: [255, 243, 243, 243],
            border: [20, 0, 0, 0],
            light_text: true,
            ..dark([0; 4])
        },
        _ => CcLook {
            panel: false,
            scale: 1.0,
            bg: [0; 4],
            border: [0; 4],
            light_text: false,
        },
    }
}

/// Colour for text/icons on the Control Center: near-white becomes dark ink on the light
/// panel, except on accent-coloured active tiles where white must stay white.
pub fn cc_ink(light_text: bool, rgb: [u8; 3], on_accent: bool) -> [u8; 3] {
    if light_text && !on_accent && rgb.iter().all(|&c| c >= 200) {
        [28, 28, 30]
    } else {
        rgb
    }
}

/// Gap (dp) between the right screen edge and the visible edge of the Sound,
/// Wi-Fi/Bluetooth and Control Center popups: the widget column's inset, so
/// every right-side panel lines up.
pub const POPUP_EDGE_GAP: f32 = 20.0;
/// Shared minimum width for the Sound, Wi-Fi, and Bluetooth quick panels.
pub const QUICK_PANEL_WIDTH: f32 = 400.0;
pub const QUICK_PANEL_RADIUS: f32 = 28.0;

/// Window x of a right-aligned popup `width` px wide whose visible panel sits
/// `inner_pad` px inside the window (shadow margin), [`POPUP_EDGE_GAP`] from
/// `work_right`; never left of `work_left`.
pub fn popup_x(work_left: i32, work_right: i32, width: i32, inner_pad: i32, dpi: f32) -> i32 {
    let gap = (POPUP_EDGE_GAP * dpi).round() as i32;
    (work_right - gap + inner_pad - width).max(work_left)
}

/// Gap (dp) between the menu bar and the visible edge of Control Center.
pub const POPUP_BAR_GAP: f32 = 6.0;

/// Window y of a popup under the menu bar, whose lower edge is `bar_bottom`.
/// `work` is the usable area (top, bottom): Windows may have taken the bar off
/// it already, so the bar's height must not be added to it again.
pub fn popup_y(bar_bottom: i32, work: (i32, i32), height: i32, inner_pad: i32, dpi: f32) -> i32 {
    let gap = (POPUP_BAR_GAP * dpi).round() as i32;
    (bar_bottom + gap - inner_pad).clamp(work.0, (work.1 - height).max(work.0))
}

/// What an audio output device looks like, guessed from its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputIcon {
    Headphones,
    Speaker,
}

/// Headphone-like names (case-insensitive) get a headphone icon, everything
/// else (including an empty name) is drawn as a speaker.
pub fn output_icon(name: &str) -> OutputIcon {
    const HEADPHONE_WORDS: [&str; 8] = [
        "headphone",
        "headset",
        "earphone",
        "earbud",
        "tai nghe",
        "airpods",
        "buds",
        "hands-free",
    ];
    let lower = name.to_lowercase();
    if HEADPHONE_WORDS.iter().any(|w| lower.contains(w)) {
        OutputIcon::Headphones
    } else {
        OutputIcon::Speaker
    }
}

/// A page that replaces the Control Center panel, macOS style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Focus,
    Share,
    Display,
    /// Win+P: has no tile of its own.
    Projection,
    /// Opened from the Wi-Fi list.
    WifiPassword,
}

/// Which part of a tile was pressed. A 1x1 tile is all icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Icon,
    Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    /// Turn the feature on or off; the panel stays open.
    Toggle,
    Open(Page),
    /// Whatever the tile did before pages existed.
    AsBefore,
}

/// macOS rule: the icon switches, the name shows more choices.
/// `pages` is the "open tiles inside Azr" setting.
pub fn tap(kind: Kind, area: Area, pages: bool) -> Tap {
    if !pages {
        return Tap::AsBefore;
    }
    match (kind, area) {
        (Kind::Focus, Area::Icon) => Tap::Toggle,
        (Kind::Focus, Area::Name) => Tap::Open(Page::Focus),
        (Kind::Share, _) => Tap::Open(Page::Share),
        (Kind::Display, _) => Tap::Open(Page::Display),
        _ => Tap::AsBefore,
    }
}

/// The "57%" shown beside a volume or brightness slider.
pub fn percent_label(level: f32) -> String {
    let level = if level.is_nan() {
        0.0
    } else {
        level.clamp(0.0, 1.0)
    };
    format!("{}%", (level * 100.0).round() as u32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn dragging_a_volume_slider_changes_the_percent_shown() {
        use super::percent_label;
        assert_eq!(percent_label(0.05), "5%");
        assert_eq!(percent_label(0.574), "57%");
        assert_eq!(percent_label(1.0), "100%");
    }

    #[test]
    fn tapping_the_focus_moon_toggles_without_leaving_the_panel() {
        assert_eq!(tap(Kind::Focus, Area::Icon, true), Tap::Toggle);
    }

    #[test]
    fn tapping_the_focus_name_opens_its_page() {
        assert_eq!(tap(Kind::Focus, Area::Name, true), Tap::Open(Page::Focus));
    }

    #[test]
    fn share_and_display_open_their_page_wherever_they_are_tapped() {
        for area in [Area::Icon, Area::Name] {
            assert_eq!(tap(Kind::Share, area, true), Tap::Open(Page::Share));
            assert_eq!(tap(Kind::Display, area, true), Tap::Open(Page::Display));
        }
    }

    #[test]
    fn with_the_option_off_every_tile_acts_as_before() {
        for kind in ALL {
            for area in [Area::Icon, Area::Name] {
                assert_eq!(tap(kind, area, false), Tap::AsBefore);
            }
        }
    }

    #[test]
    fn percent_label_stays_in_range_for_odd_levels() {
        use super::percent_label;
        assert_eq!(percent_label(-0.2), "0%");
        assert_eq!(percent_label(1.7), "100%");
        assert_eq!(percent_label(f32::NAN), "0%");
    }

    use super::*;
    #[test]
    fn realtek_speakers_get_a_speaker_icon() {
        assert_eq!(output_icon("Speakers (Realtek Audio)"), OutputIcon::Speaker);
        assert_eq!(output_icon("FxSound Speakers"), OutputIcon::Speaker);
    }
    #[test]
    fn bluetooth_headphones_get_a_headphone_icon() {
        assert_eq!(
            output_icon("Headphones (WH-1000XM4 Hands-Free)"),
            OutputIcon::Headphones
        );
        assert_eq!(output_icon("AirPods Pro"), OutputIcon::Headphones);
        assert_eq!(output_icon("Galaxy Buds2"), OutputIcon::Headphones);
    }
    #[test]
    fn output_icon_edge_cases() {
        assert_eq!(output_icon(""), OutputIcon::Speaker);
        assert_eq!(output_icon("Tai nghe (Realtek)"), OutputIcon::Headphones);
        assert_eq!(output_icon("TAI NGHE USB"), OutputIcon::Headphones);
        assert_eq!(output_icon("USB HeadSet"), OutputIcon::Headphones);
        assert_eq!(output_icon("Loa ngoài"), OutputIcon::Speaker);
    }
    #[test]
    fn light_style_ink_keeps_white_on_accent_tiles() {
        assert_eq!(cc_ink(true, [255, 255, 255], false), [28, 28, 30]);
        assert_eq!(cc_ink(true, [255, 255, 255], true), [255, 255, 255]);
        assert_eq!(cc_ink(false, [255, 255, 255], false), [255, 255, 255]);
        assert_eq!(cc_ink(true, [10, 132, 255], false), [10, 132, 255]);
    }

    #[test]
    fn default_layout_matches_reference_rows() {
        let (p, rows) = layout(&default_layout());
        let at = |k: Kind| p.iter().find(|x| x.kind == k).copied().unwrap();
        assert_eq!((at(Kind::Wifi).col, at(Kind::Wifi).row), (0, 0));
        assert_eq!((at(Kind::NowPlaying).col, at(Kind::NowPlaying).row), (2, 0));
        assert_eq!((at(Kind::Bluetooth).col, at(Kind::Bluetooth).row), (0, 1));
        assert_eq!((at(Kind::Share).col, at(Kind::Share).row), (0, 2));
        assert_eq!((at(Kind::Stage).col, at(Kind::Stage).row), (2, 2));
        assert_eq!((at(Kind::Mission).col, at(Kind::Mission).row), (3, 2));
        assert_eq!(at(Kind::Display).w, 4);
        assert_eq!(at(Kind::Sound).row, at(Kind::Display).row + 1);
        assert_eq!(at(Kind::BatterySaver).row, at(Kind::Sound).row + 1);
        assert_eq!(Kind::parse("battery-saver"), Some(Kind::BatterySaver));
        assert_eq!(Kind::BatterySaver.category(), Category::Battery);
        assert!(rows >= 6);
    }

    #[test]
    fn sizes_change_dims_and_round_trip() {
        use std::collections::HashMap;
        assert_eq!(Kind::Focus.dims(Size::L), (2, 2));
        assert_eq!(Kind::Stage.dims(Size::M), (2, 1));
        assert_eq!(Kind::Sound.dims(Size::S), (1, 1));
        assert_eq!(Kind::Sound.dims(Size { w: 9, h: 9 }), (4, 2));
        assert_eq!(Kind::NowPlaying.dims(Size { w: 4, h: 4 }), (4, 4));
        assert_eq!(Size::parse("3x2"), Some(Size { w: 3, h: 2 }));
        assert_eq!(Size::parse("l"), Some(Size::L));
        assert_eq!(cells_for(82.0 * 2.0 + 14.0, 82.0, 14.0), 2);
        assert_eq!(cells_for(10.0, 82.0, 14.0), 1);
        let mut sizes = HashMap::new();
        sizes.insert(Kind::Focus, Size::L);
        sizes.insert(Kind::Stage, Size::M);
        sizes.insert(Kind::Sound, Size { w: 1, h: 2 });
        let kinds = vec![Kind::Wifi, Kind::Focus, Kind::Stage, Kind::Sound];
        let text = to_text_sized(&kinds, &sizes);
        assert_eq!(text, "wifi,focus:2x2,stage:2x1,sound:1x2");
        let (k2, s2) = from_text_sized(&text);
        assert_eq!(k2, kinds);
        assert_eq!(s2.get(&Kind::Focus), Some(&Size::L));
        let (p, _) = layout_sized(&kinds, &|k| *sizes.get(&k).unwrap_or(&k.default_size()));
        assert_eq!(
            p.iter().find(|x| x.kind == Kind::Focus).map(|x| (x.w, x.h)),
            Some((2, 2))
        );
    }

    #[test]
    fn no_overlap_and_inside_grid() {
        let (p, _) = layout(&ALL);
        for (i, a) in p.iter().enumerate() {
            assert!(a.col + a.w <= COLS);
            for b in &p[i + 1..] {
                let overlap = a.col < b.col + b.w
                    && b.col < a.col + a.w
                    && a.row < b.row + b.h
                    && b.row < a.row + a.h;
                assert!(!overlap, "{:?} tumpang tindih {:?}", a.kind, b.kind);
            }
        }
        assert_eq!(p.len(), ALL.len());
    }

    #[test]
    fn text_round_trip_and_fallback() {
        let l = default_layout();
        assert_eq!(from_text(&to_text(&l)), l);
        assert_eq!(from_text(""), default_layout());
        assert_eq!(
            from_text("wifi,wifi,nope,sound"),
            vec![Kind::Wifi, Kind::Sound]
        );
    }

    #[test]
    fn classic_style_keeps_todays_look() {
        let l = cc_look(0);
        assert!(!l.panel);
        assert_eq!(l.scale, 1.0);
        assert!(!l.light_text);
    }

    #[test]
    fn dark_glass_has_a_container_and_is_more_compact() {
        let l = cc_look(1);
        assert!(l.panel && l.scale < 1.0 && l.scale > 0.8);
        assert!(!l.light_text);
        assert_eq!(l.border[0], 26);
        assert_eq!(cc_look(2).bg, [255, 31, 31, 31]);
    }

    #[test]
    fn light_style_uses_dark_text() {
        let l = cc_look(3);
        assert!(l.panel && l.light_text);
        assert_eq!(l.bg, [255, 243, 243, 243]);
    }

    #[test]
    fn unknown_style_falls_back_to_classic() {
        assert_eq!(cc_look(9), cc_look(0));
    }
}

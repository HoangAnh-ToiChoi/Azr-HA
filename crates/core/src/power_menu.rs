//! Azr's own Win+X menu: what is in it, which key does what and where it sits.
//! The letters are the ones Windows uses, so Win+X, U, U still shuts down.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    InstalledApps,
    Mobility,
    PowerOptions,
    EventViewer,
    System,
    DeviceManager,
    Network,
    DiskManagement,
    ComputerManagement,
    Terminal,
    TerminalAdmin,
    TaskManager,
    Settings,
    Explorer,
    Search,
    Run,
    Desktop,
    AzrSettings,
    ShutDown,
    Restart,
    Sleep,
    SignOut,
    Lock,
}

pub struct Entry {
    pub letter: u8,
    pub label: &'static str,
    /// Segoe Fluent Icons.
    pub glyph: &'static str,
    pub does: Do,
}

const fn entry(letter: u8, label: &'static str, glyph: &'static str, does: Do) -> Entry {
    Entry {
        letter,
        label,
        glyph,
        does,
    }
}

/// How many entries come before the power row.
pub const TOOLS: usize = 18;
pub const COLUMNS: usize = 3;
pub const POWER: usize = 5;

/// The tools, row by row, then the power row.
pub const ENTRIES: [Entry; TOOLS + POWER] = [
    entry(b'T', "Task Manager", "\u{E9D9}", Do::TaskManager),
    entry(b'N', "Settings", "\u{E713}", Do::Settings),
    entry(b'E', "File Explorer", "\u{E8B7}", Do::Explorer),
    entry(b'I', "Terminal", "\u{E756}", Do::Terminal),
    entry(b'A', "Terminal (Admin)", "\u{E7EF}", Do::TerminalAdmin),
    entry(b'R', "Run command", "\u{E768}", Do::Run),
    entry(b'S', "Search", "\u{E721}", Do::Search),
    entry(b'P', "Installed apps", "\u{E71D}", Do::InstalledApps),
    entry(b'M', "Device Manager", "\u{E772}", Do::DeviceManager),
    entry(b'W', "Network Connections", "\u{E701}", Do::Network),
    entry(b'K', "Disk Management", "\u{EDA2}", Do::DiskManagement),
    entry(b'O', "Power Options", "\u{E83F}", Do::PowerOptions),
    entry(b'Y', "System", "\u{E977}", Do::System),
    entry(b'V', "Event Viewer", "\u{E7BA}", Do::EventViewer),
    entry(
        b'G',
        "Computer Management",
        "\u{E90F}",
        Do::ComputerManagement,
    ),
    entry(b'B', "Mobility Center", "\u{E7F8}", Do::Mobility),
    entry(b'D', "Show desktop", "\u{E8FC}", Do::Desktop),
    entry(b'Z', "Azr Settings", "\u{E771}", Do::AzrSettings),
    entry(b'U', "Shut Down", "\u{E7E8}", Do::ShutDown),
    entry(b'R', "Restart", "\u{E777}", Do::Restart),
    entry(b'S', "Sleep", "\u{E708}", Do::Sleep),
    entry(b'I', "Sign Out", "\u{F3B1}", Do::SignOut),
    entry(b'L', "Lock Screen", "\u{E72E}", Do::Lock),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Redraw,
    Close,
    /// Its letter was pressed: at once, as Windows does.
    Run(Do),
    /// Picked from what is highlighted: turning off asks first.
    Pick(Do),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// U was pressed: the letters now belong to the power row.
    pub power: bool,
    pub selected: Option<usize>,
}

impl Menu {
    /// `held`: the key repeats because it is kept down.
    pub fn key(&mut self, vk: u32, held: bool) -> Step {
        const ESC: u32 = 0x1B;
        const ENTER: u32 = 0x0D;
        const SPACE: u32 = 0x20;
        match vk {
            0x25..=0x28 => self.arrow(vk),
            // Keeping U down must never turn the computer off.
            _ if held => Step::Nothing,
            ESC if self.power => {
                *self = Self::default();
                Step::Redraw
            }
            ESC => Step::Close,
            ENTER | SPACE => self
                .selected
                .map_or(Step::Nothing, |i| Step::Pick(ENTRIES[i].does)),
            _ if !self.power && vk == u32::from(b'U') => {
                *self = Self {
                    power: true,
                    selected: Some(TOOLS),
                };
                Step::Redraw
            }
            _ => {
                let row = if self.power {
                    &ENTRIES[TOOLS..]
                } else {
                    &ENTRIES[..TOOLS]
                };
                row.iter()
                    .find(|e| u32::from(e.letter) == vk)
                    .map_or(Step::Nothing, |e| Step::Run(e.does))
            }
        }
    }

    fn arrow(&mut self, vk: u32) -> Step {
        let rows = TOOLS / COLUMNS;
        let next = match (self.selected, vk) {
            (None, 0x26) => TOOLS,
            (None, _) => 0,
            (Some(i), 0x25) => i.saturating_sub(1),
            (Some(i), 0x27) => (i + 1).min(ENTRIES.len() - 1),
            (Some(i), 0x26) if i >= TOOLS => {
                (rows - 1) * COLUMNS + (i - TOOLS) * (COLUMNS - 1) / (POWER - 1)
            }
            (Some(i), 0x26) => i.checked_sub(COLUMNS).unwrap_or(i),
            (Some(i), _) if i >= TOOLS => i,
            (Some(i), _) if i / COLUMNS == rows - 1 => {
                TOOLS + (i % COLUMNS) * (POWER - 1) / (COLUMNS - 1)
            }
            (Some(i), _) => i + COLUMNS,
        };
        self.power = self.power && next >= TOOLS;
        self.selected = Some(next);
        Step::Redraw
    }

    pub fn hover(&mut self, at: Option<usize>) -> Step {
        if at.is_none() || at == self.selected {
            return Step::Nothing;
        }
        self.selected = at;
        Step::Redraw
    }
}

pub type Rect = (f32, f32, f32, f32);

const PAD: f32 = 14.0;
const TOOL_H: f32 = 36.0;
const TILE_H: f32 = 88.0;
const TILE_GAP: f32 = 8.0;
/// Between the tools and the power row, with a thin line in the middle.
const SPLIT: f32 = 20.0;
pub const WIDTH: f32 = 620.0;

pub fn height() -> f32 {
    2.0 * PAD + (TOOLS / COLUMNS) as f32 * TOOL_H + SPLIT + TILE_H
}

/// Middle of the gap above the power row.
pub fn line_y() -> f32 {
    height() - PAD - TILE_H - SPLIT / 2.0
}

/// Entry `i` in the panel, unscaled.
pub fn place(i: usize) -> Rect {
    let inner = WIDTH - 2.0 * PAD;
    if i < TOOLS {
        let w = inner / COLUMNS as f32;
        let (col, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
        return (PAD + col * w, PAD + row * TOOL_H, w, TOOL_H);
    }
    let w = (inner - TILE_GAP * (POWER - 1) as f32) / POWER as f32;
    let x = PAD + (i - TOOLS) as f32 * (w + TILE_GAP);
    (x, height() - PAD - TILE_H, w, TILE_H)
}

pub fn hit(x: f32, y: f32) -> Option<usize> {
    (0..ENTRIES.len()).find(|&i| {
        let (l, t, w, h) = place(i);
        (l..l + w).contains(&x) && (t..t + h).contains(&y)
    })
}

/// Largest scale up to `wanted` at which the panel fits above the Dock.
pub fn fit(wanted: f32, room: (i32, i32)) -> f32 {
    wanted
        .min(room.0 as f32 / (WIDTH + 24.0))
        .min(room.1 as f32 / (height() + 24.0))
        .max(0.1)
}

/// The panel's spot: above the Dock's first icon (the user's own picture), its
/// left edge on that icon's. `icon`: the icon's left edge and the Dock's top,
/// `None` when the Dock is off or on another screen: then the middle of the
/// screen. All in pixels.
pub fn spot(
    work: (i32, i32, i32, i32),
    icon: Option<(i32, i32)>,
    size: (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let floor = icon.map_or(work.3, |(_, top)| top.min(work.3));
    let x = match icon {
        Some((left, _)) => left
            .min(work.2 - gap - size.0)
            .max((work.0 + gap).min(work.2 - size.0)),
        None => work.0 + (work.2 - work.0 - size.0) / 2,
    };
    (x, (floor - gap - size.1).max(work.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(m: &mut Menu, keys: &str) -> Step {
        keys.bytes()
            .map(|k| m.key(u32::from(k), false))
            .last()
            .unwrap()
    }

    #[test]
    fn win_x_then_u_u_shuts_down_as_the_hand_remembers() {
        assert_eq!(press(&mut Menu::default(), "UU"), Step::Run(Do::ShutDown));
        assert_eq!(press(&mut Menu::default(), "UR"), Step::Run(Do::Restart));
        assert_eq!(press(&mut Menu::default(), "US"), Step::Run(Do::Sleep));
        assert_eq!(press(&mut Menu::default(), "UI"), Step::Run(Do::SignOut));
    }

    #[test]
    fn keeping_u_down_never_shuts_down() {
        let mut m = Menu::default();
        assert_eq!(m.key(u32::from(b'U'), false), Step::Redraw);
        for _ in 0..50 {
            assert_eq!(m.key(u32::from(b'U'), true), Step::Nothing);
        }
        // Enter kept down from before must not either.
        assert_eq!(m.key(0x0D, true), Step::Nothing);
    }

    #[test]
    fn enter_on_a_highlighted_shut_down_asks_first() {
        // Up from nothing, or the pointer resting where the menu opened.
        let mut m = Menu::default();
        m.key(0x26, false);
        assert_eq!(m.key(0x0D, false), Step::Pick(Do::ShutDown));
        let mut m = Menu::default();
        m.hover(Some(TOOLS + 1));
        assert_eq!(m.key(0x20, false), Step::Pick(Do::Restart));
    }

    #[test]
    fn one_letter_opens_a_tool_and_never_touches_the_power() {
        for e in &ENTRIES[..TOOLS] {
            let mut m = Menu::default();
            assert_eq!(m.key(u32::from(e.letter), false), Step::Run(e.does));
        }
        assert_eq!(press(&mut Menu::default(), "R"), Step::Run(Do::Run));
        assert_eq!(press(&mut Menu::default(), "S"), Step::Run(Do::Search));
        // Enter right after opening: nothing is chosen yet.
        assert_eq!(Menu::default().key(0x0D, false), Step::Nothing);
    }

    #[test]
    fn a_letter_means_one_thing_in_each_step() {
        for part in [&ENTRIES[..TOOLS], &ENTRIES[TOOLS..]] {
            for (i, e) in part.iter().enumerate() {
                assert!(part[i + 1..].iter().all(|o| o.letter != e.letter));
            }
        }
        assert!(ENTRIES[..TOOLS].iter().all(|e| e.letter != b'U'));
    }

    #[test]
    fn esc_goes_one_step_back_then_closes() {
        let mut m = Menu::default();
        press(&mut m, "U");
        assert_eq!(m.key(0x1B, false), Step::Redraw);
        assert_eq!(m, Menu::default());
        assert_eq!(m.key(0x1B, false), Step::Close);
    }

    #[test]
    fn the_arrows_reach_every_row_and_stay_inside() {
        let mut m = Menu::default();
        for _ in 0..20 {
            m.key(0x28, false);
        }
        assert_eq!(m.selected, Some(TOOLS));
        m.key(0x26, false);
        assert_eq!(m.selected, Some(TOOLS - COLUMNS));
        for _ in 0..60 {
            m.key(0x27, true);
        }
        assert_eq!(m.selected, Some(ENTRIES.len() - 1));
        assert_eq!(m.key(0x0D, false), Step::Pick(Do::Lock));
        m.key(0x26, false);
        assert_eq!(m.selected, Some(TOOLS - 1));
    }

    #[test]
    fn a_click_lands_on_the_entry_under_the_pointer() {
        for i in 0..ENTRIES.len() {
            let (x, y, w, h) = place(i);
            assert_eq!(hit(x + w / 2.0, y + h / 2.0), Some(i));
            assert!(x >= PAD - 0.01 && x + w <= WIDTH - PAD + 0.01);
            assert!(y + h <= height() - PAD + 0.01);
        }
        assert_eq!(hit(2.0, 2.0), None);
        assert_eq!(hit(WIDTH / 2.0, line_y()), None);
    }

    #[test]
    fn the_menu_opens_above_the_users_picture_and_never_behind_the_dock() {
        let work = (0, 0, 2560, 1440);
        let (x, y) = spot(work, Some((340, 1270)), (1000, 600), 20);
        assert_eq!((x, y), (340, 650));
        // A Dock so short or so far right that the menu would leave the screen.
        assert_eq!(spot(work, Some((1900, 1270)), (1000, 600), 20).0, 1540);
        assert_eq!(spot(work, Some((-90, 1270)), (1000, 600), 20).0, 20);
        // Dock off; Dock slid out below the screen; a second screen left of the first.
        assert_eq!(spot(work, None, (1000, 600), 20).1, 820);
        assert_eq!(spot(work, Some((340, 1500)), (1000, 600), 20).1, 820);
        assert_eq!(spot((-1920, 0, 0, 1080), None, (1000, 600), 20).0, -1460);
        // A tiny screen: smaller, and not above its top edge.
        let k = fit(1.75, (800, 500));
        assert!(k * WIDTH <= 800.0 && k * height() <= 500.0);
        assert_eq!(spot((0, 0, 800, 500), Some((90, 450)), (700, 480), 20).1, 0);
    }
}

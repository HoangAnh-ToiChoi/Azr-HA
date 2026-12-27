use crate::paths;
use azr_core::glass_theme::{self, Part};
use azr_core::settings::{self, Look, Settings};
use azr_platform::{log, sys};
use azr_ui::glass::{GlassParams, Tier};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::UI::Color;

pub const WM_PREFS: u32 = WM_APP + 40;

static CUR: Mutex<Option<Settings>> = Mutex::new(None);
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LISTENERS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn file() -> std::path::PathBuf {
    paths::config_dir().join("settings.cfg")
}

pub fn init() -> bool {
    let (s, fresh) = match std::fs::read_to_string(file()) {
        Ok(text) => (Settings::parse(&text), false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::first_launch(), true),
        Err(e) => {
            log::line("prefs", &format!("Could not read settings: {e}"));
            (Settings::default(), false)
        }
    };
    log::line("prefs", "Azr Hardened settings loaded");
    *CUR.lock().unwrap() = Some(s);
    fresh
}

pub fn get() -> Settings {
    let mut g = CUR.lock().unwrap();
    *g.get_or_insert_with(Settings::default)
}

pub fn listen(h: HWND) {
    LISTENERS.lock().unwrap().push(h.0 as isize);
}

pub fn unlisten(h: HWND) {
    LISTENERS.lock().unwrap().retain(|x| *x != h.0 as isize);
}

pub fn update(f: impl FnOnce(&mut Settings)) {
    update_with(true, f);
}

pub fn update_with(save: bool, f: impl FnOnce(&mut Settings)) {
    let before = get();
    let mut s = before;
    f(&mut s);
    let dirty = DIRTY.load(std::sync::atomic::Ordering::Relaxed);
    if s == before && !(save && dirty) {
        return;
    }
    *CUR.lock().unwrap() = Some(s);
    DIRTY.store(!save, std::sync::atomic::Ordering::Relaxed);
    if save {
        let _ = std::fs::create_dir_all(paths::config_dir());
        if let Err(e) = std::fs::write(file(), s.serialize()) {
            log::line("prefs", &format!("simpan gagal: {e}"));
        }
    }
    broadcast();
}

pub fn broadcast() {
    broadcast_message(WM_PREFS);
}

pub fn broadcast_message(message: u32) {
    for h in LISTENERS.lock().unwrap().iter() {
        unsafe {
            let _ = PostMessageW(Some(HWND(*h as *mut _)), message, WPARAM(0), LPARAM(0));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Dock,
    Notch,
    Themed,
    Dark,
    /// Dock popups of the shared glass theme; `Dark` while the user has none.
    Panel,
    /// Launchpad and Overview: the Dock look the user set, never the shared one.
    OwnDock,
}

/// Brightness behind the panel being opened, in percent; `UNKNOWN` counts as bright.
static BEHIND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(UNKNOWN);
const UNKNOWN: u8 = 255;

/// Reads how bright the screen is where a panel is about to open, so its glass
/// gets denser over a white window. Azr's own panels are skipped: a page that
/// replaces Control Center keeps what was read behind it.
pub fn sense_behind(x: i32, y: i32, w: i32, h: i32) {
    if !get().glass_theme.adapts() {
        return;
    }
    let _span = crate::stall::Span::new("theme.sense");
    let points = [
        (x + w / 4, y + h / 4),
        (x + 3 * w / 4, y + h / 2),
        (x + w / 3, y + 3 * h / 4),
    ];
    if points
        .iter()
        .any(|p| azr_platform::wins::focus::is_own_at(p.0, p.1))
    {
        return;
    }
    let v = sys::screen_luma(&points).map_or(UNKNOWN, |l| (l * 100.0).round() as u8);
    BEHIND.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// Glass or flat colour, the same answer for the Dock, widgets and Win+A pages.
pub fn shared_tier() -> Tier {
    let c = sys::conditions();
    if glass_theme::keeps_glass(c.transparency, c.remote_session, c.battery_saver) {
        Tier::Full
    } else {
        Tier::Solid
    }
}

/// The panel glass of the shared theme, `None` while the user has none.
pub fn theme_panel() -> Option<Look> {
    let v = BEHIND.load(std::sync::atomic::Ordering::Relaxed);
    let luma = (v != UNKNOWN).then_some(v as f32 / 100.0);
    glass_theme::look(get().glass_theme, Part::Panel, luma)
}

/// Theme glass where nobody looked at what is behind: readable over anything.
pub fn theme_popup() -> Option<Look> {
    glass_theme::look(get().glass_theme, Part::Panel, None)
}

pub fn bar_look() -> Look {
    settings::bar_look(&get(), sys::apps_dark())
}

pub fn look(role: Role) -> Look {
    let mut s = get();
    let dark_sys = sys::apps_dark();
    match role {
        Role::Dock | Role::OwnDock => {
            let theme = glass_theme::look(s.glass_theme, Part::Dock, None);
            let mut look = theme
                .filter(|_| role == Role::Dock)
                .unwrap_or_else(|| settings::dock_look(&s, dark_sys));
            let conditions = sys::conditions();
            if !conditions.transparency {
                look.solid[0] = 255;
                look.tint[0] = 255;
                look.liquify = false;
            }
            look
        }
        Role::Notch if s.island_follows_theme() => {
            theme_popup().unwrap_or_else(|| settings::look(&s, dark_sys, s.notch_material))
        }
        Role::Panel => theme_popup().unwrap_or_else(|| look(Role::Dark)),
        Role::Notch => {
            s.theme = settings::Theme::Dark;
            settings::look(&s, dark_sys, s.notch_material)
        }
        Role::Themed => settings::look(&s, dark_sys, s.dock_material),
        Role::Dark => {
            s.theme = settings::Theme::Dark;
            settings::look(&s, dark_sys, s.dock_material)
        }
    }
}

/// The shared charcoal surface used by clipboard history and compact network menus.
pub fn clipboard_panel_look(mut look: Look) -> Look {
    look.dark = true;
    look.tint = [236, 30, 32, 38];
    look.fg = [242, 244, 248];
    look
}

fn c(a: [u8; 4]) -> Color {
    Color {
        A: a[0],
        R: a[1],
        G: a[2],
        B: a[3],
    }
}

pub fn apply(base: GlassParams, l: &Look) -> GlassParams {
    GlassParams {
        blur_sigma: l.blur_sigma,
        saturation: l.saturation,
        tint: c(l.tint),
        rim: c(l.rim),
        solid: c(l.solid),
        highlight: l.highlight,
        liquify: l.liquify,
        ..base
    }
}

pub fn ui_scale() -> f32 {
    get().ui_scale.clamp(75, 200) as f32 / 100.0
}

pub fn round(role: Role) -> f32 {
    let s = get();
    settings::round_factor(if role == Role::Notch {
        s.notch_round
    } else {
        s.dock_round
    })
}

pub fn glass(size: (f32, f32), radius: f32, role: Role) -> GlassParams {
    apply(GlassParams::dark(size, radius), &look(role))
}

pub fn tr(src: &'static str) -> &'static str {
    let lang = get().lang;
    if lang == azr_core::i18n::Lang::Vi && !azr_core::i18n::is_known(src) {
        note_missing(src);
    }
    azr_core::i18n::tr(lang, src)
}

fn note_missing(src: &'static str) {
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !g.contains(&src) && g.len() < 400 {
        g.push(src);
        azr_platform::log::line("i18n", &format!("Missing translation: {src:?}"));
    }
}

pub fn accent() -> [u8; 3] {
    let a = get().accent;
    if a == settings::ACCENT_MULTI {
        return azr_platform::sys::accent_color().unwrap_or(settings::ACCENTS[0]);
    }
    settings::ACCENTS[(a as usize).min(settings::ACCENTS.len() - 1)]
}

pub fn icon_dark() -> bool {
    match get().icon_variant {
        1 => false,
        2 => true,
        _ => look(Role::Themed).dark,
    }
}

pub fn accent_c(a: u8) -> Color {
    let c = accent();
    Color {
        A: a,
        R: c[0],
        G: c[1],
        B: c[2],
    }
}

pub fn fg(a: u8) -> Color {
    let l = look(Role::Themed);
    Color {
        A: a,
        R: l.fg[0],
        G: l.fg[1],
        B: l.fg[2],
    }
}

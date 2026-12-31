//! Win+X as Azr draws it: the tools and the power row in one panel above the
//! Dock. Rules, letters and layout: `azr_core::power_menu`.
use crate::page_draw::{self, Paint};
use crate::popup::Popup;
use crate::{motion, power, prefs};
use azr_core::power_menu::{self as rules, Do, Menu, Step, ENTRIES, TOOLS};
use azr_platform::icons::Bitmap;
use azr_platform::text::{measure, render, render_icon, Style};
use azr_platform::{input, launch, log};
use azr_ui::gfx::Gfx;
use azr_ui::glass::GlassParams;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_numerics::Vector3;

const WM_DISMISS: u32 = WM_APP + 41;
const WM_SENSED: u32 = WM_APP + 42;
const T_CLOSE: usize = 1;
const T_FOCUS: usize = 2;
/// A busy app gives the keyboard up a moment late.
const FOCUS_MS: u32 = 150;
const RADIUS: f32 = 24.0;
const GAP: f32 = 6.0;
const DOCK_STAYS_MS: u32 = 10 * 60_000;
/// Once the menu closes.
const DOCK_LEAVES_MS: u32 = 400;

struct Panel {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    scale: f32,
    ink: [u8; 3],
    dim: [u8; 3],
    menu: Menu,
    base: ContainerVisual,
    top: ContainerVisual,
    /// The step the base was drawn for.
    drawn: Option<bool>,
    /// Where on its lower edge it grows from: above the Dock's first icon.
    from: f32,
    /// Where it opens: left, top, width, height.
    spot: (i32, i32, i32, i32),
    closing: bool,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    PANEL.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Win+X: opens the menu, or closes it when it is open.
pub fn toggle(comp: &Compositor) {
    if with(|p| p.popup.is_visible() && !p.closing).unwrap_or(false) {
        return close();
    }
    if let Err(e) = open(comp) {
        crate::dock::reveal_for(DOCK_LEAVES_MS);
        log::line("winx", &format!("could not open: {e}"));
    }
}

/// The Dock's first icon when the Dock is on this screen: its left edge, its
/// width and the Dock's top.
fn first_icon(work: RECT) -> Option<(i32, i32, i32)> {
    let (left, top, width) = crate::dock::first_icon()?;
    ((work.left..work.right).contains(&left) && top > (work.top + work.bottom) / 2)
        .then_some((left, width, top))
}

fn open(comp: &Compositor) -> windows::core::Result<()> {
    let display = crate::display::selected();
    let (left, top, right, bottom) = display.edges();
    let work = crate::popup::work_area_at(windows::Win32::Foundation::POINT {
        x: (left + right) / 2,
        y: (top + bottom) / 2,
    });
    // Up before it is measured, and it stays up under its menu.
    crate::dock::reveal_for(DOCK_STAYS_MS);
    let icon = first_icon(work);
    let floor = icon.map_or(work.bottom, |(_, _, top)| top.min(work.bottom));
    let scale = rules::fit(display.dpi(), (work.right - work.left, floor - work.top));
    let size = (
        (rules::WIDTH * scale).round() as i32,
        (rules::height() * scale).round() as i32,
    );
    let gap = (GAP * scale).round() as i32;
    let (x, y) = rules::spot(
        (work.left, work.top, work.right, work.bottom),
        icon.map(|(left, _, top)| (left, top)),
        size,
        gap,
    );
    let from = icon.map_or(size.0 / 2, |(left, width, _)| left + width / 2 - x);
    if !PANEL.with(|c| c.borrow().is_some()) {
        let popup = Popup::new_with(
            comp,
            w!("AzrPowerMenu"),
            Some(proc),
            WINDOW_EX_STYLE(0),
            prefs::glass((10.0, 10.0), RADIUS * scale, prefs::Role::Themed),
            true,
        )?;
        let (base, top) = (comp.CreateContainerVisual()?, comp.CreateContainerVisual()?);
        popup.content.Children()?.InsertAtTop(&base)?;
        popup.content.Children()?.InsertAtTop(&top)?;
        let panel = Panel {
            base,
            top,
            drawn: None,
            popup,
            comp: comp.clone(),
            gfx: Gfx::shared(comp)?,
            scale,
            ink: [255; 3],
            dim: [200; 3],
            menu: Menu::default(),
            from: 0.0,
            spot: (0, 0, 0, 0),
            closing: false,
        };
        PANEL.with(|c| *c.borrow_mut() = Some(panel));
    }
    let Some(hwnd) = with(|p| {
        (p.scale, p.from, p.spot) = (scale, from as f32, (x, y, size.0, size.1));
        // Opened again while it was closing.
        unsafe {
            let _ = KillTimer(Some(p.popup.hwnd), T_CLOSE);
        }
        p.popup.hwnd.0 as isize
    }) else {
        return Ok(());
    };
    // Reading the screen's brightness waits for the screen (14-19 ms, measured).
    let sensed = std::thread::Builder::new()
        .name("azr-winx-sense".into())
        .spawn(move || {
            prefs::sense_behind(x, y, size.0, size.1);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_SENSED, WPARAM(0), LPARAM(0));
            }
        });
    if sensed.is_err() {
        reveal()?;
    }
    Ok(())
}

/// The second half of opening, once it is known how bright it is behind.
fn reveal() -> windows::core::Result<()> {
    let (x, y, w, h) = with(|p| p.spot).unwrap_or_default();
    let size = (w, h);
    with(|p| {
        let scale = p.scale;
        unsafe {
            let _ = KillTimer(Some(p.popup.hwnd), T_CLOSE);
        }
        (p.closing, p.menu, p.drawn) = (false, Menu::default(), None);
        let look = azr_core::settings::readable_panel(page_draw::background().0);
        p.ink = azr_core::settings::panel_ink(look.dark);
        p.dim = azr_core::settings::panel_muted_ink(look.dark);
        let glass = GlassParams::dark((size.0 as f32, size.1 as f32), RADIUS * scale);
        let _ = p.popup.panel.set_params(prefs::apply(glass, &look));
        let _ = p.popup.panel.set_tier(prefs::shared_tier());
        let _ = p.popup.panel.set_radius(RADIUS * scale);
        p.popup.set_rect(x, y, size.0, size.1)?;
        p.draw();
        let _ = motion::pop_in(
            &p.comp,
            p.popup.root(),
            p.grows_from(),
            0.94,
            1.0,
            0,
            motion::CC_OPEN_MS,
        );
        windows::core::Result::Ok(())
    })
    .unwrap_or(Ok(()))?;
    // Outside the borrow: showing sends messages to the panel at once.
    let Some(hwnd) = with(|p| p.popup.hwnd) else {
        return Ok(());
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    // Without the keyboard, U U would be typed into the app underneath.
    if !azr_platform::wins::focus::force_foreground(hwnd.0 as isize) {
        unsafe {
            SetTimer(Some(hwnd), T_FOCUS, FOCUS_MS, None);
        }
    }
    with(|p| {
        p.popup.raise();
        crate::panel_shadow::show(&p.comp, hwnd, 0, RADIUS * p.scale, p.scale);
    });
    input::begin_dismiss((x, y, x + size.0, y + size.1), hwnd.0 as isize, WM_DISMISS);
    log::line("winx", "opened");
    Ok(())
}

fn close() {
    let now = with(|p| {
        if p.closing || !p.popup.is_visible() {
            return None;
        }
        p.closing = true;
        let hwnd = p.popup.hwnd;
        input::end_dismiss_for(hwnd.0 as isize, WM_DISMISS);
        crate::panel_shadow::fade(hwnd);
        let ms = motion::CC_CLOSE_MS;
        let fades = motion::pop_out(&p.comp, p.popup.root(), p.grows_from(), 0.96, ms).is_ok()
            && unsafe { SetTimer(Some(hwnd), T_CLOSE, ms + 20, None) } != 0;
        (!fades).then_some(hwnd)
    })
    .flatten();
    if let Some(hwnd) = now {
        hide(hwnd);
    }
}

/// Hides at once, so that what opens next gets the focus.
fn hide(hwnd: HWND) {
    input::end_dismiss_for(hwnd.0 as isize, WM_DISMISS);
    crate::panel_shadow::hide(hwnd);
    crate::dock::reveal_for(DOCK_LEAVES_MS);
    unsafe {
        let _ = KillTimer(Some(hwnd), T_CLOSE);
        let _ = KillTimer(Some(hwnd), T_FOCUS);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn step(hwnd: HWND, step: Step) {
    match step {
        Step::Nothing => {}
        Step::Redraw => {
            with(|p| p.draw());
        }
        Step::Close => close(),
        Step::Run(what) | Step::Pick(what) => {
            let Some(comp) = with(|p| p.comp.clone()) else {
                return;
            };
            hide(hwnd);
            log::line("winx", &format!("{what:?}"));
            run(&comp, what, matches!(step, Step::Run(_)));
        }
    }
}

fn run(comp: &Compositor, what: Do, by_letter: bool) {
    // Two letters in a row are the confirmation, as with Windows' own menu; a
    // click or Enter asks like the rest of Azr.
    let power = |action| {
        if by_letter {
            power::now(action)
        } else {
            power::request(comp, action)
        }
    };
    match what {
        Do::ShutDown => power(power::Action::ShutDown),
        Do::Restart => power(power::Action::Restart),
        Do::Sleep => power(power::Action::Sleep),
        Do::SignOut => power(power::Action::SignOut),
        Do::Lock => launch::run("rundll32.exe", "user32.dll,LockWorkStation"),
        Do::TaskManager => launch::task_manager(),
        Do::Settings => launch::open("ms-settings:"),
        Do::InstalledApps => launch::open("ms-settings:appsfeatures"),
        Do::PowerOptions => launch::open("ms-settings:powersleep"),
        Do::System => launch::open("ms-settings:about"),
        Do::Network => launch::open("ms-settings:network"),
        Do::Explorer => launch::run("explorer.exe", ""),
        Do::Run => launch::run(
            "explorer.exe",
            "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}",
        ),
        Do::Terminal => launch::run("wt.exe", ""),
        Do::TerminalAdmin => launch::run_as_administrator("wt.exe"),
        Do::DeviceManager => launch::run("devmgmt.msc", ""),
        Do::DiskManagement => launch::run("diskmgmt.msc", ""),
        Do::ComputerManagement => launch::run("compmgmt.msc", ""),
        Do::EventViewer => launch::run("eventvwr.msc", ""),
        Do::Mobility => launch::run("mblctr.exe", ""),
        Do::Search => crate::spotlight::toggle(),
        Do::Desktop => crate::showdesktop::toggle(),
        Do::AzrSettings => crate::settings_win::open(comp),
    }
}

impl Paint for Panel {
    fn comp(&self) -> &Compositor {
        &self.comp
    }
    fn gfx(&self) -> &Gfx {
        &self.gfx
    }
    fn scale(&self) -> f32 {
        self.scale
    }
    fn ink(&self) -> [u8; 3] {
        self.ink
    }
}

impl Panel {
    /// Out of the icon below it.
    fn grows_from(&self) -> Vector3 {
        Vector3 {
            X: self.from,
            Y: self.popup.rect.3 as f32,
            Z: 0.0,
        }
    }

    /// Everything but the highlight: drawn once per opening and per step.
    fn draw(&mut self) {
        let _span = crate::stall::Span::new("winx.draw");
        let ink = Ink::of(self.scale);
        if self.drawn != Some(self.menu.power) {
            self.drawn = Some(self.menu.power);
            self.draw_base(&ink);
        }
        self.draw_highlight(&ink);
    }

    fn draw_base(&self, ink: &Ink) {
        let on = &self.base;
        if let Ok(c) = on.Children() {
            let _ = c.RemoveAll();
        }
        let k = self.scale;
        let line_w = (rules::WIDTH - 40.0) * k;
        let line = (20.0 * k, (rules::line_y() * k).round(), line_w, k.max(1.0));
        self.shape(on, line, 0.0, 40, self.ink);
        for i in TOOLS..ENTRIES.len() {
            self.shape(on, scaled(i, k), 18.0 * k, 26, self.ink);
        }
        // One picture for all the letters: 45 of their own took 14-100 ms.
        let (w, h) = (self.popup.rect.2.max(1), self.popup.rect.3.max(1));
        let mut sheet = vec![0u8; (w * h * 4) as usize];
        for i in 0..ENTRIES.len() {
            // After U the letters belong to the power row: the tools step back.
            let quiet = i < TOOLS && self.menu.power;
            let rgb = if quiet {
                self.dim.map(|c| c / 2 + 64)
            } else {
                self.ink
            };
            let letter = if i < TOOLS {
                !quiet
            } else {
                self.menu.power || i == TOOLS
            };
            for m in ink.entry(i) {
                if m.letter && !letter {
                    continue;
                }
                m.stamp(
                    &mut sheet,
                    (w, h),
                    (0, 0),
                    if m.letter { self.dim } else { rgb },
                );
            }
        }
        self.picture(on, (0, 0, w, h), &sheet);
    }

    fn draw_highlight(&self, ink: &Ink) {
        let on = &self.top;
        if let Ok(c) = on.Children() {
            let _ = c.RemoveAll();
        }
        let Some(i) = self.menu.selected else { return };
        let k = self.scale;
        let r = scaled(i, k);
        let radius = if i < TOOLS { 10.0 } else { 18.0 } * k;
        self.shape(on, r, radius, 255, prefs::accent());
        let (x, y) = (r.0.floor() as i32, r.1.floor() as i32);
        let (w, h) = (r.2.ceil() as i32 + 1, r.3.ceil() as i32 + 1);
        let mut sheet = vec![0u8; (w * h * 4) as usize];
        let letter = if i < TOOLS {
            !self.menu.power
        } else {
            self.menu.power || i == TOOLS
        };
        for m in ink.entry(i).filter(|m| letter || !m.letter) {
            m.stamp(&mut sheet, (w, h), (x, y), [255; 3]);
        }
        self.picture(on, (x, y, w, h), &sheet);
    }

    fn picture(&self, on: &ContainerVisual, (x, y, w, h): (i32, i32, i32, i32), bgra: &[u8]) {
        if let Ok(s) = self.gfx.surface_from_bgra(w as u32, h as u32, bgra) {
            self.image(on, &s, (x as f32, y as f32, w as f32, h as f32));
        }
    }

    fn at(&self, l: LPARAM) -> Option<usize> {
        let x = f32::from(l.0 as i16) / self.scale;
        let y = f32::from((l.0 >> 16) as i16) / self.scale;
        rules::hit(x, y)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let held = l.0 & (1 << 30) != 0;
            let next = with(|p| {
                if p.closing {
                    Step::Nothing
                } else {
                    p.menu.key(w.0 as u32, held)
                }
            });
            step(h, next.unwrap_or(Step::Nothing));
        }
        WM_MOUSEMOVE => {
            let next = with(|p| {
                let at = p.at(l);
                p.menu.hover(at)
            });
            step(h, next.unwrap_or(Step::Nothing));
        }
        WM_LBUTTONUP => {
            let hit = with(|p| p.at(l).filter(|_| !p.closing)).flatten();
            if let Some(i) = hit {
                step(h, Step::Pick(ENTRIES[i].does));
            }
        }
        WM_SENSED => {
            if let Err(e) = reveal() {
                crate::dock::reveal_for(DOCK_LEAVES_MS);
                log::line("winx", &format!("could not open: {e}"));
            }
        }
        WM_DISMISS | WM_CLOSE => close(),
        WM_ACTIVATE if (w.0 & 0xFFFF) as u32 == WA_INACTIVE => close(),
        WM_TIMER if w.0 == T_CLOSE => hide(h),
        WM_TIMER if w.0 == T_FOCUS => {
            let _ = KillTimer(Some(h), T_FOCUS);
            if GetForegroundWindow() != h {
                hide(h);
                log::line("winx", "closed: Windows kept the keyboard elsewhere");
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

fn scaled(i: usize, k: f32) -> rules::Rect {
    let (x, y, w, h) = rules::place(i);
    (x * k, y * k, w * k, h * k)
}

/// One sign or word, as coverage, at its place in the panel.
struct Mark {
    entry: usize,
    letter: bool,
    at: (i32, i32),
    size: (i32, i32),
    cover: Vec<u8>,
}

impl Mark {
    /// Adds it to a premultiplied `sheet` whose corner is at `origin`.
    fn stamp(&self, sheet: &mut [u8], size: (i32, i32), origin: (i32, i32), rgb: [u8; 3]) {
        for row in 0..self.size.1 {
            for col in 0..self.size.0 {
                let a = u32::from(self.cover[(row * self.size.0 + col) as usize]);
                let (x, y) = (self.at.0 + col - origin.0, self.at.1 + row - origin.1);
                if a == 0 || x < 0 || y < 0 || x >= size.0 || y >= size.1 {
                    continue;
                }
                let d = ((y * size.0 + x) * 4) as usize;
                let own = [rgb[2], rgb[1], rgb[0], 255];
                for c in 0..4 {
                    let under = u32::from(sheet[d + c]) * (255 - a);
                    sheet[d + c] = ((u32::from(own[c]) * a + under) / 255) as u8;
                }
            }
        }
    }
}

/// The menu's signs and words for one scale and language, without color.
struct Ink {
    scale: f32,
    words: Vec<&'static str>,
    marks: Vec<Mark>,
}

static INK: Mutex<Option<Arc<Ink>>> = Mutex::new(None);

impl Ink {
    fn words() -> Vec<&'static str> {
        ENTRIES.iter().map(|e| prefs::tr(e.label)).collect()
    }

    fn ready(scale: f32, words: &[&'static str]) -> Option<Arc<Ink>> {
        let ink = INK.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ink.filter(|i| i.scale == scale && i.words == words)
    }

    fn of(scale: f32) -> Arc<Ink> {
        let words = Ink::words();
        if let Some(ink) = Ink::ready(scale, &words) {
            return ink;
        }
        let ink = Arc::new(Ink::make(scale, words));
        *INK.lock().unwrap_or_else(|e| e.into_inner()) = Some(ink.clone());
        ink
    }

    fn entry(&self, i: usize) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(move |m| m.entry == i)
    }

    fn make(scale: f32, words: Vec<&'static str>) -> Ink {
        let k = scale;
        let mut marks = Vec::new();
        let mut put =
            |entry, letter, b: Option<Bitmap>, left: Option<f32>, (cx, cy): (f32, f32)| {
                let Some(b) = b else { return };
                // Placed by what is drawn, not by the letter box.
                let Some((ink, w, h)) = azr_core::symbols::crop_ink(&b.bgra, b.w, b.h) else {
                    return;
                };
                let x = left.unwrap_or(cx - w as f32 / 2.0);
                marks.push(Mark {
                    entry,
                    letter,
                    at: (x.round() as i32, (cy - h as f32 / 2.0).round() as i32),
                    size: (w as i32, h as i32),
                    cover: ink.chunks_exact(4).map(|p| p[3]).collect(),
                });
            };
        let style = |size: f32, weight| Style {
            px: (size * k).round().max(1.0) as i32,
            weight,
        };
        let sign = |g: &str, size| {
            let s = style(size, 400);
            let side = s.px * 2;
            render_icon(g, &s, side, side)
        };
        let word = |t: &str, size, weight| {
            let s = style(size, weight);
            let (w, h) = measure(t, &s);
            render(t, &s, w + 2, h)
        };
        for (i, e) in ENTRIES.iter().enumerate() {
            let (x, y, w, h) = scaled(i, k);
            let letter = char::from(e.letter).to_string();
            let corner = x + w - 14.0 * k;
            if i < TOOLS {
                let cy = y + h / 2.0;
                put(i, false, sign(e.glyph, 15.0), None, (x + 20.0 * k, cy));
                put(
                    i,
                    false,
                    word(words[i], 13.5, 500),
                    Some(x + 38.0 * k),
                    (0.0, cy),
                );
                put(i, true, word(&letter, 11.5, 600), None, (corner, cy));
            } else {
                let cx = x + w / 2.0;
                put(i, false, sign(e.glyph, 24.0), None, (cx, y + 32.0 * k));
                put(
                    i,
                    false,
                    word(words[i], 12.5, 600),
                    None,
                    (cx, y + 66.0 * k),
                );
                put(
                    i,
                    true,
                    word(&letter, 11.5, 700),
                    None,
                    (corner, y + 14.0 * k),
                );
            }
        }
        Ink {
            scale,
            words,
            marks,
        }
    }
}

/// Draws the letters ahead, off the interface thread: the first opening would
/// wait 100 ms for them.
pub fn warm() {
    if !prefs::get().win_x_azr {
        return;
    }
    let scale = crate::display::selected().dpi();
    if Ink::ready(scale, &Ink::words()).is_some() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("azr-winx-text".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            Ink::of(scale);
        });
}

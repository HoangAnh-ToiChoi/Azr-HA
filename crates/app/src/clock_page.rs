//! The panel behind the clock: waiting notifications, the month, the events of
//! the picked day and the way to Focus, on the glass of the Control Center pages.

use crate::page_draw::{self, Paint, Rect};
use crate::popup::{pointer_work_area, Popup};
use crate::{focus_mode, motion, prefs};
use azr_core::controls::Page;
use azr_core::island::calendar::{grid, weekday_short};
use azr_core::notice_center::{age, cards, scroll, stacks, taken_by_x, Day, Toast};
use azr_core::symbols::Sym;
use azr_platform::agenda::{self, Agenda};
use azr_platform::toasts::{self, Ask, News, Reader};
use azr_platform::{icons, input, launch, log, notices, time};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_LEFT, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{CompositionDrawingSurface, Compositor, ContainerVisual};
use windows_numerics::Vector3;

const WM_CLOSE_PAGE: u32 = WM_APP + 170;
const WM_NEWS: u32 = WM_APP + 171;
const WM_ICON: u32 = WM_APP + 172;
const WM_EVENTS: u32 = WM_APP + 173;
const WM_FILL: u32 = WM_APP + 174;
const WM_MOUSELEAVE: u32 = 0x02A3;
const T_CLOSE: usize = 1;
const T_REVEAL: usize = 2;
/// Only the first time, while the number of cards is not known yet: later the
/// panel opens at once with room for them, so nothing jumps when they arrive.
const WAIT_MS: u32 = 400;
/// The click on the clock that closed the panel must not open it again.
const REOPEN_MS: u128 = 350;

const PAD: f32 = 12.0;
const GAP: f32 = 6.0;
const CARD: f32 = 66.0;
const HEAD: f32 = 44.0;
const DAY: f32 = 34.0;
const MOST_CARDS: usize = 4;
const MOST_EVENTS: usize = 3;
/// One card, a month of six weeks, every event line and the last row.
const LEAST_HEIGHT: f32 =
    HEAD + CARD + 2.0 * GAP + (78.0 + 6.0 * DAY + GAP) + (MOST_EVENTS as f32 * 28.0 + 46.0 + PAD);
const NOTES: usize = 0;
const MONTH: usize = 1;
const TAIL: usize = 2;

#[derive(Clone, PartialEq)]
enum Action {
    Open(u32),
    Remove(Vec<u32>, Option<String>),
    Stack(String),
    ClearAll,
    Allow,
    Months(i32),
    Today,
    Pick(u32),
    Focus,
    ToggleFocus,
}

enum Notes {
    Waiting,
    Denied,
    List(Vec<Toast>),
}

/// One of the three parts, redrawn on its own.
struct Part {
    root: ContainerVisual,
    y: f32,
    height: f32,
    /// Later ones lie on top.
    actions: Vec<(Rect, Action)>,
}

/// A line of private text.
struct Line {
    value: String,
    size: f32,
    weight: i32,
    color: [u8; 3],
    r: Rect,
}

type LineKey = (String, u32, i32, [u8; 3], i32);

impl Line {
    fn key(&self) -> LineKey {
        let size = (self.size * 10.0) as u32;
        (
            self.value.clone(),
            size,
            self.weight,
            self.color,
            self.r.2 as i32,
        )
    }
}

struct Live {
    reader: Reader,
    icons: icons::Worker,
    agenda: Agenda,
}

struct ClockPage {
    comp: Compositor,
    gfx: Gfx,
    popup: Popup,
    parts: [Part; 3],
    live: Option<Live>,
    notes: Notes,
    stacks: HashSet<String>,
    first: usize,
    /// The remove button of each card on screen, shown under the mouse.
    removers: Vec<(Rect, ContainerVisual)>,
    hover: Option<usize>,
    /// Wheel movement not yet worth a step: touchpads send crumbs.
    wheel: i32,
    pictures: HashMap<String, Option<CompositionDrawingSurface>>,
    texts: HashMap<LineKey, Option<CompositionDrawingSurface>>,
    unfilled: VecDeque<Vec<Line>>,
    /// Cards the last time the panel was open.
    expected: Option<usize>,
    today: Day,
    picked: Day,
    events: Vec<agenda::Event>,
    ink: [u8; 3],
    dim_ink: [u8; 3],
    scale: f32,
    height_limit: i32,
    work: RECT,
    top: i32,
    dpi: f32,
    revealed: bool,
    closing: bool,
    closed: Option<Instant>,
}

thread_local! {
    static CLOCK: RefCell<Option<ClockPage>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut ClockPage) -> R) -> Option<R> {
    CLOCK.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.as_mut().map(f)))
}

fn hit(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

fn en() -> bool {
    prefs::get().lang == azr_core::i18n::Lang::En
}

fn today() -> Day {
    let n = time::local_now();
    Day {
        year: n.year,
        month: n.month,
        day: n.day,
    }
}

fn prepare(comp: &Compositor, dpi: f32) -> windows::core::Result<()> {
    if CLOCK.with(|p| p.borrow().is_some()) {
        return Ok(());
    }
    let gfx = Gfx::shared(comp)?;
    let popup = Popup::new_with(
        comp,
        w!("AzrClockPage"),
        Some(proc),
        WINDOW_EX_STYLE(0),
        prefs::glass((10.0, 10.0), 28.0 * dpi, prefs::Role::Themed),
        true,
    )?;
    let part = || -> windows::core::Result<Part> {
        let root = comp.CreateContainerVisual()?;
        popup.content.Children()?.InsertAtTop(&root)?;
        Ok(Part {
            root,
            y: 0.0,
            height: 0.0,
            actions: Vec::new(),
        })
    };
    let parts = [part()?, part()?, part()?];
    let page = ClockPage {
        comp: comp.clone(),
        gfx,
        popup,
        parts,
        live: None,
        notes: Notes::Waiting,
        stacks: HashSet::new(),
        first: 0,
        removers: Vec::new(),
        hover: None,
        wheel: 0,
        pictures: HashMap::new(),
        texts: HashMap::new(),
        unfilled: VecDeque::new(),
        expected: None,
        today: today(),
        picked: today(),
        events: Vec::new(),
        ink: [255; 3],
        dim_ink: [201, 208, 219],
        scale: 1.0,
        height_limit: 1,
        work: RECT::default(),
        top: 0,
        dpi,
        revealed: false,
        closing: false,
        closed: None,
    };
    CLOCK.with(|p| *p.borrow_mut() = Some(page));
    Ok(())
}

/// Azr started: get ready for the first click when the option is on.
pub fn init() {
    if prefs::get().clock_panel_azr {
        toasts::warm();
    }
}

/// The clock was clicked. `top` is the height of the menu bar.
pub fn toggle(comp: &Compositor, top: i32) {
    if crate::fullscreen::on_pointer() {
        return;
    }
    let dpi = crate::display::for_pointer(0).dpi() * prefs::ui_scale();
    if let Err(e) = prepare(comp, dpi) {
        return log::line("clock", &format!("window: {e}"));
    }
    let busy = with(|p| {
        p.live.is_some()
            || p.closing
            || p.closed
                .is_some_and(|t| t.elapsed().as_millis() < REOPEN_MS)
    });
    if busy != Some(false) {
        return close();
    }
    with(|p| p.open(pointer_work_area(), top, dpi));
}

pub fn close() {
    let hide_now = with(|p| {
        if p.closing || p.live.is_none() {
            return None;
        }
        // Ends the three workers: a closed panel reads nothing.
        p.live = None;
        p.closing = true;
        p.closed = Some(Instant::now());
        let hwnd = p.popup.hwnd;
        input::end_dismiss_for(hwnd.0 as isize, WM_CLOSE_PAGE);
        crate::panel_shadow::fade(hwnd);
        let (center, small, _) = page_draw::motion_of(p.popup.rect.2 as f32, prefs::ui_scale());
        let animated = p.revealed
            && motion::pop_out(&p.comp, p.popup.root(), center, small, motion::CC_CLOSE_MS).is_ok()
            && unsafe { SetTimer(Some(hwnd), T_CLOSE, motion::CC_CLOSE_MS + 20, None) } != 0;
        (!animated).then_some(hwnd)
    })
    .flatten();
    if let Some(hwnd) = hide_now {
        finish_close(hwnd);
    }
}

fn finish_close(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), T_CLOSE);
        let _ = KillTimer(Some(hwnd), T_REVEAL);
    }
    with(|p| {
        p.popup.hide();
        p.closing = false;
        p.revealed = false;
        // Nothing of a notification stays behind.
        p.notes = Notes::Waiting;
        p.events.clear();
        p.stacks.clear();
        p.removers.clear();
        p.pictures.clear();
        p.texts.clear();
        p.unfilled.clear();
        p.hover = None;
        for part in &mut p.parts {
            part.actions.clear();
            if let Ok(children) = part.root.Children() {
                let _ = children.RemoveAll();
            }
        }
    });
}

/// Do Not Disturb changed.
pub fn refresh() {
    with(|p| {
        if p.live.is_some() {
            p.draw_tail();
            p.arrange();
        }
    });
}

impl Paint for ClockPage {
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

impl ClockPage {
    fn open(&mut self, work: RECT, top: i32, dpi: f32) {
        let _s = crate::stall::Span::new("clock.open");
        (self.work, self.top, self.dpi) = (work, top, dpi);
        let size = (430.0, LEAST_HEIGHT);
        let Some(f) = page_draw::place(&mut self.popup, work, top, dpi, size) else {
            return;
        };
        (self.scale, self.height_limit) = (f.scale, f.height_limit);
        (self.ink, self.dim_ink) = (f.ink, f.dim_ink);
        (self.today, self.picked, self.first) = (today(), today(), 0);
        let target = self.popup.hwnd.0 as isize;
        let live = Live {
            reader: toasts::open(move || post(target, WM_NEWS)),
            icons: icons::spawn_worker((32.0 * self.scale).round() as i32, move || {
                post(target, WM_ICON)
            }),
            agenda: agenda::spawn(move || post(target, WM_EVENTS)),
        };
        self.live = Some(live);
        self.ask_events();
        self.draw_month();
        self.draw_tail();
        if self.expected.is_some() {
            return self.reveal();
        }
        unsafe {
            SetTimer(Some(self.popup.hwnd), T_REVEAL, WAIT_MS, None);
        }
    }

    fn reveal(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.popup.hwnd), T_REVEAL);
        }
        if self.revealed || self.live.is_none() {
            return;
        }
        self.draw_notes();
        self.arrange();
        self.revealed = true;
        page_draw::reveal(&self.comp, &self.popup, WM_CLOSE_PAGE);
        log::line("clock", "panel opened");
    }

    fn ask_events(&mut self) {
        self.events.clear();
        if let Some(l) = &self.live {
            let d = self.picked;
            let _ = l.agenda.requests.send((d.year, d.month, d.day));
        }
    }

    fn inner(&self) -> f32 {
        self.popup.rect.2 as f32 - 2.0 * PAD * self.scale
    }

    /// Empties a part to draw it again.
    fn clean(&mut self, part: usize) -> ContainerVisual {
        self.parts[part].actions.clear();
        let root = self.parts[part].root.clone();
        if let Ok(children) = root.Children() {
            let _ = children.RemoveAll();
        }
        root
    }

    /// Stacks the parts and fits the window to them.
    fn arrange(&mut self) {
        let mut y = 0.0;
        for part in &mut self.parts {
            part.y = y;
            let _ = part.root.SetOffset(Vector3 {
                X: 0.0,
                Y: y,
                Z: 0.0,
            });
            y += part.height;
        }
        let (x, top, w, old) = self.popup.rect;
        let h = (y.ceil() as i32).clamp(1, self.height_limit);
        if h != old && self.popup.set_rect(x, top, w, h).is_ok() {
            input::update_dismiss_for(
                (x, top, x + w, top + h),
                self.popup.hwnd.0 as isize,
                WM_CLOSE_PAGE,
            );
        }
    }

    /// How many cards fit above the month.
    fn fit(&self) -> usize {
        let rest = HEAD * self.scale + self.parts[MONTH].height + self.parts[TAIL].height;
        let room = (self.height_limit as f32 - rest) / ((CARD + GAP) * self.scale);
        (room.floor().max(1.0) as usize).min(MOST_CARDS)
    }

    /// Text from a notification or a calendar: kept only while the panel is open.
    fn private_text(&mut self, root: &ContainerVisual, t: &Line) {
        use azr_platform::text::{face_for_private, render_face, Style};
        let (w, h) = (t.r.2.max(1.0) as i32, t.r.3.max(1.0) as i32);
        if !self.texts.contains_key(&t.key()) {
            let style = Style {
                px: (t.size * self.scale).round().max(1.0) as i32,
                weight: t.weight,
            };
            let surface = render_face(&t.value, &style, face_for_private(&t.value), w, h)
                .and_then(|b| self.ink_surface(b, t.color));
            self.texts.insert(t.key(), surface);
        }
        if let Some(Some(surface)) = self.texts.get(&t.key()) {
            let _ = self.image(root, surface, (t.r.0, t.r.1, w as f32, h as f32));
        }
    }

    /// One card's text per message: all of them at once would hold the UI for
    /// 80 ms. What was drawn before is there at once.
    fn fill(&mut self) {
        let root = self.parts[NOTES].root.clone();
        while let Some(card) = self.unfilled.pop_front() {
            let ready = card.iter().all(|t| self.texts.contains_key(&t.key()));
            for t in &card {
                self.private_text(&root, t);
            }
            if !ready && !self.unfilled.is_empty() {
                return post(self.popup.hwnd.0 as isize, WM_FILL);
            }
        }
    }

    fn draw_notes(&mut self) {
        let root = self.clean(NOTES);
        self.removers.clear();
        self.unfilled.clear();
        self.hover = None;
        let s = self.scale;
        let (left, inner) = (PAD * s, self.inner());
        let title = (left + 4.0 * s, 13.0 * s, inner * 0.6, 24.0 * s);
        self.text(
            &root,
            prefs::tr("Notifications"),
            15.0,
            650,
            self.ink,
            title,
        );
        let mut actions = Vec::new();
        let mut y = HEAD * s;
        let list = match std::mem::replace(&mut self.notes, Notes::Waiting) {
            Notes::List(l) => l,
            other => {
                if matches!(other, Notes::Denied) {
                    let r = (left, y, inner, 40.0 * s);
                    let _ = self.shape(&root, r, r.3 / 2.0, 24, self.ink);
                    let label = prefs::tr("Let Azr read notifications");
                    self.centered(&root, label, 13.0, 600, self.ink, r);
                    actions.push((r, Action::Allow));
                    y += 40.0 * s;
                } else if let Some(n) = self.expected {
                    // Room for what is about to arrive.
                    for _ in 0..n.min(self.fit()) {
                        let r = (left, y, inner, CARD * s);
                        let _ = self.shape(&root, r, 16.0 * s, 16, self.ink);
                        self.outline(&root, r, 16.0 * s);
                        y += (CARD + GAP) * s;
                    }
                    if n == 0 {
                        y += 26.0 * s;
                    }
                }
                self.notes = other;
                (self.parts[NOTES].height, self.parts[NOTES].actions) = (y + GAP * s, actions);
                return;
            }
        };
        if list.is_empty() {
            let r = (left + 4.0 * s, y - 2.0 * s, inner, 24.0 * s);
            self.text(
                &root,
                prefs::tr("No notifications"),
                12.5,
                500,
                self.dim_ink,
                r,
            );
            y += 26.0 * s;
        } else {
            let label = prefs::tr("Clear all");
            let w = self.text_width(label, 12.0, 600) + 22.0 * s;
            let r = (left + inner - w, 11.0 * s, w, 26.0 * s);
            let _ = self.shape(&root, r, r.3 / 2.0, 36, self.ink);
            self.centered(&root, label, 12.0, 600, self.ink, r);
            actions.push((r, Action::ClearAll));
        }
        self.expected = Some(stacks(&list));
        let all = cards(&list, &self.stacks);
        let fit = self.fit();
        self.first = scroll(self.first, 0, all.len(), fit);
        let (now, en) = (notices::now(), en());
        let top = y;
        for card in all.iter().skip(self.first).take(fit) {
            let t = card.toast;
            let r = (left, y, inner, CARD * s);
            let _ = self.shape(&root, r, 16.0 * s, 16, self.ink);
            self.outline(&root, r, 16.0 * s);
            actions.push((r, Action::Open(t.id)));
            let icon = (r.0 + 12.0 * s, r.1 + 17.0 * s, 32.0 * s, 32.0 * s);
            match self.pictures.get(t.stack()) {
                Some(Some(p)) => {
                    let _ = self.image(&root, p, icon);
                }
                _ => {
                    let _ = self.shape(&root, icon, 9.0 * s, 30, self.ink);
                }
            }
            let x = r.0 + 56.0 * s;
            let w = r.0 + r.2 - x - 14.0 * s;
            let head = format!("{}  ·  {}", t.app, age(t.created, now, en));
            let (ink, dim) = (self.ink, self.dim_ink);
            let title = if t.title.is_empty() { &t.app } else { &t.title };
            let pill = if card.more > 0 { 44.0 * s } else { 0.0 };
            let line = |value: &str, size, weight, color, dy: f32, w: f32, h: f32| Line {
                value: value.to_owned(),
                size,
                weight,
                color,
                r: (x, r.1 + dy * s, w, h * s),
            };
            self.unfilled.push_back(vec![
                line(&head, 11.0, 500, dim, 7.0, w - 26.0 * s, 17.0),
                line(title, 13.0, 650, ink, 23.0, w - 26.0 * s, 20.0),
                line(&t.body, 12.0, 500, dim, 42.0, w - pill, 19.0),
            ]);
            if card.more > 0 {
                let p = (r.0 + r.2 - 48.0 * s, r.1 + 40.0 * s, 38.0 * s, 20.0 * s);
                let _ = self.shape(&root, p, p.3 / 2.0, 40, self.ink);
                self.centered(&root, &format!("+{}", card.more), 11.0, 650, self.ink, p);
                actions.push((p, Action::Stack(t.stack().to_owned())));
            }
            let x_rect = (r.0 + r.2 - 30.0 * s, r.1 + 6.0 * s, 22.0 * s, 22.0 * s);
            if let Ok(v) = self.comp.CreateContainerVisual() {
                let _ = self.shape(&v, x_rect, x_rect.3 / 2.0, 60, self.ink);
                let m = 4.0 * s;
                let mark = (
                    x_rect.0 + m,
                    x_rect.1 + m,
                    x_rect.2 - 2.0 * m,
                    x_rect.3 - 2.0 * m,
                );
                self.symbol(&v, Sym::XCircle, mark);
                let _ = v.SetOpacity(0.0);
                let _ = root.Children().and_then(|c| c.InsertAtTop(&v));
                self.removers.push((r, v));
            }
            let app = (card.more > 0).then(|| t.app_id.clone());
            actions.push((x_rect, Action::Remove(taken_by_x(&list, *card), app)));
            y += (CARD + GAP) * s;
        }
        if all.len() > fit {
            // Where the cards on screen stand among all of them.
            let track = y - top - GAP * s;
            let part = track / all.len() as f32;
            let r = (
                left + inner + 4.0 * s,
                top + part * self.first as f32,
                3.0 * s,
                part * fit as f32,
            );
            let _ = self.shape(&root, r, 1.5 * s, 90, self.ink);
        }
        self.notes = Notes::List(list);
        (self.parts[NOTES].height, self.parts[NOTES].actions) = (y + GAP * s, actions);
        self.fill();
    }

    fn centered(
        &self,
        root: &ContainerVisual,
        value: &str,
        size: f32,
        weight: i32,
        color: [u8; 3],
        r: Rect,
    ) {
        let w = self.text_width(value, size, weight).min(r.2);
        let h = (size * 1.5 * self.scale).ceil();
        let at = (r.0 + (r.2 - w) / 2.0, r.1 + (r.3 - h) / 2.0, w + 2.0, h);
        self.text(root, value, size, weight, color, at);
    }

    fn draw_month(&mut self) {
        let root = self.clean(MONTH);
        let s = self.scale;
        let (left, inner) = (PAD * s, self.inner());
        let (d, en) = (self.picked, en());
        let g = grid(d.year, d.month, true);
        let height = (46.0 + 24.0 + g.rows as f32 * DAY + 8.0) * s;
        let card = (left, 0.0, inner, height);
        let _ = self.shape(&root, card, 18.0 * s, 14, self.ink);
        self.outline(&root, card, 18.0 * s);
        let mut actions = Vec::new();
        let title = (left + 16.0 * s, 11.0 * s, inner - 110.0 * s, 26.0 * s);
        self.text(&root, &d.title(en), 15.0, 650, self.ink, title);
        actions.push((title, Action::Today));
        for (sym, by, back) in [(Sym::ChevronLeft, -1, 76.0), (Sym::ChevronRight, 1, 40.0)] {
            let r = (left + inner - back * s, 9.0 * s, 28.0 * s, 28.0 * s);
            self.button(&root, sym, r);
            actions.push((r, Action::Months(by)));
        }
        let cell = (inner - 16.0 * s) / 7.0;
        let at =
            |col: u32, y: f32, h: f32| (left + 8.0 * s + col as f32 * cell, y * s, cell, h * s);
        for col in 0..7 {
            let name = weekday_short(col + 1, en);
            self.centered(&root, name, 11.0, 600, self.dim_ink, at(col, 44.0, 22.0));
        }
        for day in 1..=g.days {
            let slot = g.first_col + day - 1;
            let r = at(slot % 7, 70.0 + (slot / 7) as f32 * DAY, DAY);
            let side = 30.0 * s;
            let disc = (
                r.0 + (r.2 - side) / 2.0,
                r.1 + (r.3 - side) / 2.0,
                side,
                side,
            );
            let this = Day { day, ..d };
            let ink = if this == self.today {
                let _ = self.shape(&root, disc, side / 2.0, 255, prefs::accent());
                [255; 3]
            } else {
                if day == d.day {
                    let _ = self.shape(&root, disc, side / 2.0, 46, self.ink);
                }
                if slot % 7 >= 5 {
                    self.dim_ink
                } else {
                    self.ink
                }
            };
            let weight = if this == self.today || day == d.day {
                700
            } else {
                500
            };
            self.centered(&root, &day.to_string(), 13.0, weight, ink, r);
            actions.push((r, Action::Pick(day)));
        }
        (self.parts[MONTH].height, self.parts[MONTH].actions) = (height + GAP * s, actions);
    }

    fn draw_tail(&mut self) {
        let root = self.clean(TAIL);
        let s = self.scale;
        let (left, inner) = (PAD * s, self.inner());
        let mut actions = Vec::new();
        let mut y = 0.0;
        let mut titles = Vec::new();
        for e in self.events.iter().take(MOST_EVENTS) {
            let when = match e.minute {
                Some(m) => format!("{:02}:{:02}", m / 60, m % 60),
                None => prefs::tr("All day").to_string(),
            };
            let bar = (left + 6.0 * s, y + 4.0 * s, 3.0 * s, 18.0 * s);
            let _ = self.shape(&root, bar, 1.5 * s, 255, prefs::accent());
            let r = (left + 18.0 * s, y + 3.0 * s, 62.0 * s, 20.0 * s);
            self.text(&root, &when, 12.0, 600, self.dim_ink, r);
            let r = (left + 82.0 * s, y + 3.0 * s, inner - 88.0 * s, 20.0 * s);
            titles.push(Line {
                value: e.title.clone(),
                size: 13.0,
                weight: 600,
                color: self.ink,
                r,
            });
            y += 28.0 * s;
        }
        for t in &titles {
            self.private_text(&root, t);
        }
        let on = focus_mode::on();
        let card = (left, y, inner, 46.0 * s);
        let _ = self.shape(&root, card, card.3 / 2.0, 14, self.ink);
        self.outline(&root, card, card.3 / 2.0);
        actions.push((card, Action::Focus));
        let disc = (card.0 + 7.0 * s, card.1 + 7.0 * s, 32.0 * s, 32.0 * s);
        let (alpha, rgb, ink) = if on {
            (255, prefs::accent(), [255; 3])
        } else {
            (24, self.ink, self.ink)
        };
        let _ = self.shape(&root, disc, disc.3 / 2.0, alpha, rgb);
        let m = 7.5 * s;
        self.symbol_in(
            &root,
            Sym::Moon,
            (disc.0 + m, disc.1 + m, 17.0 * s, 17.0 * s),
            ink,
        );
        let label = prefs::tr(if on { "Do Not Disturb" } else { "Focus" });
        let r = (
            card.0 + 50.0 * s,
            card.1 + 13.0 * s,
            inner - 130.0 * s,
            22.0 * s,
        );
        self.text(&root, label, 13.0, 600, self.ink, r);
        let end = card.0 + card.2 - 14.0 * s;
        if on {
            let track = (end - 40.0 * s, card.1 + 11.0 * s, 40.0 * s, 24.0 * s);
            let _ = self.shape(&root, track, track.3 / 2.0, 245, prefs::accent());
            let k = 20.0 * s;
            let knob = (track.0 + track.2 - k - 2.0 * s, track.1 + 2.0 * s, k, k);
            let _ = self.shape(&root, knob, k / 2.0, 255, [255; 3]);
            actions.push((track, Action::ToggleFocus));
        } else {
            let r = (end - 14.0 * s, card.1 + 16.0 * s, 14.0 * s, 14.0 * s);
            self.symbol(&root, Sym::ChevronRight, r);
        }
        let height = y + (46.0 + PAD) * s;
        (self.parts[TAIL].height, self.parts[TAIL].actions) = (height, actions);
    }

    fn redraw_notes(&mut self) {
        if self.revealed && self.live.is_some() {
            self.draw_notes();
            self.arrange();
        }
    }

    fn news(&mut self) {
        let Some(l) = &self.live else { return };
        match l.reader.news.try_iter().last() {
            None => return,
            Some(News::Denied) => self.notes = Notes::Denied,
            Some(News::List(list)) => {
                for t in &list {
                    if !t.app_id.is_empty() && !self.pictures.contains_key(t.stack()) {
                        self.pictures.insert(t.stack().to_owned(), None);
                        let _ = l.icons.requests.send(shell_path(&t.app_id));
                    }
                }
                self.notes = Notes::List(list);
            }
        }
        if self.revealed {
            self.redraw_notes();
        } else {
            self.reveal();
        }
    }

    fn picture(&mut self) {
        let Some(l) = &self.live else { return };
        for (path, bitmap) in l.icons.results.try_iter() {
            let surface = bitmap.and_then(|b| self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok());
            let app = path.strip_prefix(APPS).unwrap_or(&path).to_owned();
            self.pictures.insert(app, surface);
        }
        self.redraw_notes();
    }

    fn agenda(&mut self) {
        let Some(l) = &self.live else { return };
        let d = self.picked;
        let day = (d.year, d.month, d.day);
        let Some((_, events)) = l.agenda.answers.try_iter().filter(|a| a.0 == day).last() else {
            return;
        };
        let events = events.unwrap_or_default();
        if events != self.events {
            self.events = events;
            self.draw_tail();
            if self.revealed {
                // Fewer cards may fit now.
                self.draw_notes();
                self.arrange();
            }
        }
    }

    fn go(&mut self, day: Day) {
        if day == self.picked || self.closing {
            return;
        }
        let had_events = !self.events.is_empty();
        self.picked = day;
        self.ask_events();
        self.draw_month();
        if had_events {
            self.draw_tail();
        }
        if self.revealed {
            // A month of six weeks leaves less room for cards.
            self.draw_notes();
        }
        self.arrange();
    }

    fn tell(&self, ask: Ask) {
        if let Some(l) = &self.live {
            let _ = l.reader.asks.send(ask);
        }
    }

    /// Takes one away at once; Windows follows.
    fn remove(&mut self, ids: &[u32], whole_app: Option<String>) -> Option<Toast> {
        let Notes::List(list) = &mut self.notes else {
            return None;
        };
        let first = list.iter().find(|t| ids.contains(&t.id)).cloned();
        list.retain(|t| !ids.contains(&t.id));
        match whole_app.filter(|a| !a.is_empty()) {
            Some(app) => self.tell(Ask::RemoveApp(app)),
            None => ids.iter().for_each(|id| self.tell(Ask::Remove(*id))),
        }
        self.redraw_notes();
        first
    }

    fn at(&self, x: f32, y: f32) -> Option<Action> {
        if self.closing {
            return None;
        }
        self.parts.iter().find_map(|p| {
            p.actions
                .iter()
                .rev()
                .find(|(r, _)| hit(*r, x, y - p.y))
                .map(|(_, a)| a.clone())
        })
    }

    fn hover(&mut self, at: Option<(f32, f32)>) {
        let now = at.and_then(|(x, y)| self.removers.iter().position(|(r, _)| hit(*r, x, y)));
        if now == self.hover {
            return;
        }
        for (i, value) in [(self.hover, 0.0), (now, 1.0)] {
            if let Some((_, v)) = i.and_then(|i| self.removers.get(i)) {
                let _ = v.SetOpacity(value);
            }
        }
        self.hover = now;
    }

    fn wheel(&mut self, delta: i32, y: f32) {
        self.wheel -= delta;
        let down = self.wheel / 120;
        self.wheel %= 120;
        if down == 0 || self.closing {
            return;
        }
        if y >= self.parts[MONTH].y {
            if y < self.parts[TAIL].y {
                self.go(self.picked.months_away(down));
            }
            return;
        }
        let Notes::List(list) = &self.notes else {
            return;
        };
        let count = cards(list, &self.stacks).len();
        let first = scroll(self.first, down, count, self.fit());
        if first != self.first {
            self.first = first;
            self.redraw_notes();
        }
    }
}

const APPS: &str = r"shell:AppsFolder\";

fn shell_path(app_id: &str) -> String {
    format!("{APPS}{app_id}")
}

fn post(target: isize, msg: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(target as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

fn run(action: Action) {
    match action {
        Action::Open(id) => {
            // Like in Windows' panel, a notification that was followed is gone.
            let toast = with(|p| p.remove(&[id], None)).flatten();
            close();
            if let Some(t) = toast.filter(|t| !t.app_id.is_empty()) {
                launch::open(&shell_path(&t.app_id));
            }
        }
        Action::Remove(ids, app) => {
            with(|p| p.remove(&ids, app));
        }
        Action::Stack(app) => {
            with(|p| {
                p.stacks.insert(app);
                p.redraw_notes();
            });
        }
        Action::ClearAll => {
            with(|p| {
                p.tell(Ask::Clear);
                p.notes = Notes::List(Vec::new());
                p.redraw_notes();
            });
        }
        Action::Allow => {
            close();
            launch::open("ms-settings:privacy-notifications");
        }
        Action::Months(by) => {
            with(|p| p.go(p.picked.months_away(by)));
        }
        Action::Today => {
            with(|p| p.go(p.today));
        }
        Action::Pick(day) => {
            with(|p| p.go(Day { day, ..p.picked }));
        }
        Action::ToggleFocus => focus_mode::toggle(),
        Action::Focus => {
            let place = with(|p| (p.comp.clone(), p.work, p.top, p.dpi));
            close();
            if let Some((comp, work, top, dpi)) = place {
                crate::cc_page::show(&comp, work, top, dpi, Page::Focus);
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
    match msg {
        WM_CLOSE_PAGE | WM_DISPLAYCHANGE => close(),
        // Another window came in front, whatever way it was opened.
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => post(hwnd.0 as isize, WM_CLOSE_PAGE),
        WM_TIMER if wp.0 == T_CLOSE => finish_close(hwnd),
        WM_TIMER if wp.0 == T_REVEAL => {
            with(|p| p.reveal());
        }
        WM_NEWS => {
            with(|p| p.news());
        }
        WM_FILL => {
            with(|p| p.fill());
        }
        WM_ICON => {
            with(|p| p.picture());
        }
        WM_EVENTS => {
            with(|p| p.agenda());
        }
        WM_LBUTTONDOWN => {
            if let Some(action) = with(|p| p.at(x, y)).flatten() {
                run(action);
            }
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            with(|p| p.hover(Some((x, y))));
        }
        WM_MOUSELEAVE => {
            with(|p| p.hover(None));
        }
        WM_MOUSEWHEEL => {
            let delta = (wp.0 >> 16) as i16 as i32;
            // The wheel message carries screen coordinates.
            with(|p| p.wheel(delta, y - p.popup.rect.1 as f32));
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => close(),
        WM_KEYDOWN if wp.0 as u16 == VK_LEFT.0 => run(Action::Months(-1)),
        WM_KEYDOWN if wp.0 as u16 == VK_RIGHT.0 => run(Action::Months(1)),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

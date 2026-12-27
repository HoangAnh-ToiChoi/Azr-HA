//! The Focus, Nearby sharing and Display pages: they take the place of the
//! Control Center panel, like the Sound page, instead of opening Windows Settings.

#[path = "wifi_password.rs"]
mod wifi_password;

pub use wifi_password::ask as ask_wifi_password;

use crate::page_draw::{self, Paint, Rect};
use crate::popup::Popup;
use crate::{controlcenter as cc, focus_mode, motion, prefs, services};
use azr_core::controls::{percent_label, Page};
use azr_core::focus_until::Until;
use azr_core::projection::{Mode, Press, Screens, MODES};
use azr_core::symbols::Sym;
use azr_platform::sendsrv::{self, Progress, Server};
use azr_platform::{brightness, input, launch, log, pick};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
    SpriteVisual,
};

const WM_PAGE_CLOSE: u32 = WM_APP + 162;
const WM_PICKED: u32 = WM_APP + 163;
const WM_SENDING: u32 = WM_APP + 164;
/// Worker -> UI: the screens were switched (wp 1) or Windows refused (0).
const WM_SWITCHED: u32 = WM_APP + 165;
const CLOSE_TIMER: usize = 2;
const PAD: f32 = 12.0;
const TOP: f32 = 60.0;
const ROW: f32 = 46.0;
const GAP: f32 = 6.0;
const QR: f32 = 176.0;
/// Where the text of a row starts, after its icon.
const TEXT_X: f32 = 50.0;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Back,
    ToggleFocus,
    FocusUntil(Until),
    PickFile,
    ToggleDark,
    Project(Mode),
    ShowPassword,
    Join,
    Windows(&'static str),
}

/// What stands at the right end of a row.
#[derive(Clone, Copy)]
enum Mark {
    None,
    Check,
    Switch(bool),
}

struct Row<'a> {
    icon: Sym,
    label: &'a str,
    detail: &'a str,
    mark: Mark,
    action: Action,
}

struct Slider {
    track: Rect,
    fill: SpriteVisual,
    clip: CompositionRoundedRectangleGeometry,
    thumb: Vec<SpriteVisual>,
    /// The percent now shown, its text and where it goes.
    percent: (String, Option<SpriteVisual>, Rect),
}

/// A shared file as the worker thread hands it over.
struct Ready {
    server: Server,
    name: String,
    qr: Option<Vec<u8>>,
    qr_px: u32,
}

struct Sending {
    server: Server,
    name: String,
    qr: Option<CompositionDrawingSurface>,
    progress: Progress,
}

enum Picked {
    Cancelled,
    Failed(String),
    Ready(Ready),
}

static PICKED: Mutex<Option<Picked>> = Mutex::new(None);

struct PageWin {
    comp: Compositor,
    gfx: Gfx,
    popup: Popup,
    page: Page,
    actions: Vec<(Rect, Action)>,
    slider: Option<Slider>,
    dragging: bool,
    sending: Option<Sending>,
    picking: bool,
    failed: bool,
    screens: Screens,
    choice: Mode,
    switching: bool,
    wifi: wifi_password::Asking,
    ink: [u8; 3],
    dim_ink: [u8; 3],
    scale: f32,
    height_limit: i32,
    work: RECT,
    top: i32,
    dpi: f32,
    closing: bool,
    returning: bool,
}

thread_local! {
    static PAGE: RefCell<Option<PageWin>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut PageWin) -> R) -> Option<R> {
    PAGE.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.as_mut().map(f)))
}

fn hit(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// Stop sharing once a download already running is through. Dropping a server
/// waits for its listener, so this never happens on the UI thread.
fn drop_later(server: Server, mut downloading: bool) {
    use std::sync::mpsc::RecvTimeoutError::Timeout;
    std::thread::spawn(move || {
        while downloading && !server.is_expired() {
            match server
                .progress
                .recv_timeout(std::time::Duration::from_secs(1))
            {
                Ok(p) => downloading = p.active,
                Err(Timeout) => {}
                Err(_) => break,
            }
        }
        drop(server)
    });
}

/// Make the hidden window the pages are drawn in, so that the first tap on a
/// tile opens as fast as the next ones.
pub fn prepare(comp: &Compositor, dpi: f32) -> bool {
    if !PAGE.with(|p| p.borrow().is_some()) {
        let Ok(gfx) = Gfx::shared(comp) else {
            return false;
        };
        let Ok(popup) = Popup::new_with(
            comp,
            w!("AzrControlPage"),
            Some(proc),
            WINDOW_EX_STYLE(0),
            prefs::glass((10.0, 10.0), 28.0 * dpi, prefs::Role::Themed),
            true,
        ) else {
            return false;
        };
        PAGE.with(|p| {
            *p.borrow_mut() = Some(PageWin {
                comp: comp.clone(),
                gfx,
                popup,
                page: Page::Focus,
                actions: Vec::new(),
                slider: None,
                dragging: false,
                sending: None,
                picking: false,
                failed: false,
                screens: Screens::default(),
                choice: Mode::PcOnly,
                switching: false,
                wifi: Default::default(),
                ink: [255; 3],
                dim_ink: [201, 208, 219],
                scale: 1.0,
                height_limit: 1,
                work: RECT::default(),
                top: 0,
                dpi,
                closing: false,
                returning: false,
            })
        });
    }
    true
}

pub fn show(comp: &Compositor, work: RECT, top: i32, dpi: f32, page: Page) -> bool {
    if !prepare(comp, dpi) {
        return false;
    }
    with(|p| {
        unsafe {
            let _ = KillTimer(Some(p.popup.hwnd), CLOSE_TIMER);
        }
        p.closing = false;
        p.returning = false;
        p.dragging = false;
        p.failed = false;
        if page != Page::WifiPassword {
            p.wifi.forget();
        }
        (p.page, p.work, p.top, p.dpi) = (page, work, top, dpi);
        if !p.place() {
            return false;
        }
        services::listen(p.popup.hwnd);
        p.render();
        page_draw::reveal(&p.comp, &p.popup, WM_PAGE_CLOSE);
        if p.picking && page == Page::Share {
            input::end_dismiss_for(p.popup.hwnd.0 as isize, WM_PAGE_CLOSE);
        }
        log::line("cc-page", &format!("opened {page:?}"));
        true
    })
    .unwrap_or(false)
}

/// The Win+P panel, on what Windows just said about the screens.
pub fn show_projection(comp: &Compositor, work: RECT, top: i32, dpi: f32, screens: Screens) {
    if !prepare(comp, dpi) {
        return;
    }
    with(|p| {
        p.screens = screens;
        p.choice = screens.first_choice();
    });
    show(comp, work, top, dpi, Page::Projection);
}

/// Moves the highlight of the Win+P panel; false when it is not on screen.
pub fn next_projection(by: i32) -> bool {
    with(|p| {
        let shown = p.page == Page::Projection && p.popup.is_visible() && !p.closing;
        if shown && !p.switching {
            p.choice = p.screens.step(p.choice, by);
            p.redraw();
        }
        shown
    })
    .unwrap_or(false)
}

pub fn close(back_to_panel: bool) {
    let hide_now = with(|p| {
        if p.closing || !p.popup.is_visible() {
            return None;
        }
        p.closing = true;
        p.returning = back_to_panel;
        if std::mem::take(&mut p.dragging) {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        let hwnd = p.popup.hwnd;
        input::end_dismiss_for(hwnd.0 as isize, WM_PAGE_CLOSE);
        services::unlisten(hwnd);
        crate::panel_shadow::fade(hwnd);
        let (center, small, _) = page_draw::motion_of(p.popup.rect.2 as f32, prefs::ui_scale());
        let animated = motion::pop_out(&p.comp, p.popup.root(), center, small, motion::CC_CLOSE_MS)
            .is_ok()
            && unsafe { SetTimer(Some(hwnd), CLOSE_TIMER, motion::CC_CLOSE_MS + 20, None) } != 0;
        (!animated).then_some(hwnd)
    })
    .flatten();
    if let Some(hwnd) = hide_now {
        finish_close(hwnd);
    }
}

fn finish_close(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), CLOSE_TIMER);
    }
    let back = with(|p| {
        p.popup.hide();
        p.closing = false;
        // A hidden page keeps nothing drawn, and only a download already running.
        if let Ok(children) = p.popup.content.Children() {
            let _ = children.RemoveAll();
        }
        p.actions.clear();
        p.slider = None;
        p.wifi.forget();
        if p.sending.as_ref().is_some_and(|s| !s.progress.active) {
            p.stop_sending();
        }
        std::mem::take(&mut p.returning).then_some(p.top)
    })
    .flatten();
    if let Some(top) = back {
        cc::toggle(top);
    }
}

/// Redraw after something the page shows changed elsewhere.
pub fn refresh() {
    with(|p| p.redraw());
}

impl Paint for PageWin {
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

impl PageWin {
    fn place(&mut self) -> bool {
        let size = (self.height(), 420.0);
        let Some(f) = page_draw::place(&mut self.popup, self.work, self.top, self.dpi, size) else {
            return false;
        };
        (self.scale, self.height_limit) = (f.scale, f.height_limit);
        (self.ink, self.dim_ink) = (f.ink, f.dim_ink);
        true
    }

    /// Unscaled height of the page as it is now.
    fn height(&self) -> f32 {
        let rows = |n: f32| n * (ROW + GAP);
        TOP + PAD - GAP
            + match self.page {
                Page::Focus => rows(5.0),
                Page::Share if self.sending.is_some() => QR + 68.0 + rows(2.0),
                Page::Share => 50.0 + rows(2.0),
                Page::Display => 70.0 + GAP + rows(2.0),
                Page::Projection if self.note().is_some() => 26.0 + rows(5.0),
                Page::Projection => rows(5.0),
                Page::WifiPassword => self.wifi_height(),
            }
    }

    fn redraw(&mut self) {
        if !self.closing && self.popup.is_visible() {
            self.render();
        }
    }

    fn render(&mut self) {
        let s = self.scale;
        let (x, y, w, old) = self.popup.rect;
        let h = ((self.height() * s).ceil() as i32).clamp(1, self.height_limit);
        if h != old && self.popup.set_rect(x, y, w, h).is_ok() {
            input::update_dismiss_for(
                (x, y, x + w, y + h),
                self.popup.hwnd.0 as isize,
                WM_PAGE_CLOSE,
            );
        }
        let root = self.popup.content.clone();
        let Ok(children) = root.Children() else {
            return;
        };
        let _ = children.RemoveAll();
        self.actions.clear();
        self.slider = None;
        let back = (PAD * s, 12.0 * s, 36.0 * s, 36.0 * s);
        // Win+P does not come from the panel: nothing to go back to.
        let title_x = if self.page == Page::Projection {
            PAD + 4.0
        } else {
            self.button(&root, Sym::ChevronLeft, back);
            self.actions.push((back, Action::Back));
            PAD + 48.0
        };
        let title = prefs::tr(match self.page {
            Page::Focus => "Focus",
            Page::Share => "Nearby",
            Page::Display => "Display",
            Page::Projection => "Project screen",
            Page::WifiPassword => "Wi-Fi",
        });
        self.text(
            &root,
            title,
            17.0,
            650,
            self.ink,
            (title_x * s, 18.0 * s, self.inner() - 48.0 * s, 27.0 * s),
        );
        match self.page {
            Page::Focus => self.focus(&root),
            Page::Share => self.share(&root),
            Page::Display => self.display(&root),
            Page::Projection => self.projection(&root),
            Page::WifiPassword => self.wifi_password(&root),
        }
    }

    fn inner(&self) -> f32 {
        self.popup.rect.2 as f32 - 2.0 * PAD * self.scale
    }

    /// A row's card and the disc its icon stands in, filled with the accent
    /// colour when `on`, like the tiles of the Control Center panel.
    fn card(&self, root: &ContainerVisual, y: f32, on: bool) -> (Rect, Rect) {
        let s = self.scale;
        let card = (PAD * s, y * s, self.inner(), ROW * s);
        let _ = self.shape(root, card, card.3 / 2.0, 14, self.ink);
        self.outline(root, card, card.3 / 2.0);
        let disc = (card.0 + 7.0 * s, card.1 + 7.0 * s, 32.0 * s, 32.0 * s);
        let (alpha, rgb) = if on {
            (255, prefs::accent())
        } else {
            (24, self.ink)
        };
        let _ = self.shape(root, disc, disc.3 / 2.0, alpha, rgb);
        (card, disc)
    }

    fn disc_ink(&self, on: bool) -> [u8; 3] {
        if on {
            [255; 3]
        } else {
            self.ink
        }
    }

    /// Draws a row at `y` (unscaled) and returns where the next one goes.
    fn row(&mut self, root: &ContainerVisual, y: f32, row: Row) -> f32 {
        let s = self.scale;
        let on = matches!(row.mark, Mark::Check | Mark::Switch(true));
        let (card, disc) = self.card(root, y, on);
        let icon = 17.0 * s;
        let inset = (disc.2 - icon) / 2.0;
        self.symbol_in(
            root,
            row.icon,
            (disc.0 + inset, disc.1 + inset, icon, icon),
            self.disc_ink(on),
        );
        let right = match row.mark {
            Mark::None => 14.0,
            Mark::Check => 40.0,
            Mark::Switch(_) => 64.0,
        } * s;
        let detail_w = if row.detail.is_empty() { 0.0 } else { 46.0 * s };
        let text_x = card.0 + TEXT_X * s;
        let text_w = card.0 + card.2 - right - detail_w - text_x;
        self.text(
            root,
            row.label,
            13.0,
            600,
            self.ink,
            (text_x, card.1 + 13.0 * s, text_w, 22.0 * s),
        );
        if !row.detail.is_empty() {
            self.text(
                root,
                row.detail,
                12.0,
                500,
                self.dim_ink,
                (text_x + text_w, card.1 + 14.0 * s, detail_w, 20.0 * s),
            );
        }
        let edge = card.0 + card.2 - 14.0 * s;
        match row.mark {
            Mark::None => {}
            Mark::Check => self.symbol(
                root,
                Sym::Check,
                (edge - 16.0 * s, card.1 + 15.0 * s, 16.0 * s, 16.0 * s),
            ),
            Mark::Switch(on) => {
                let (tw, th) = (40.0 * s, 24.0 * s);
                let track = (edge - tw, card.1 + 11.0 * s, tw, th);
                let (alpha, rgb) = if on {
                    (245, prefs::accent())
                } else {
                    (60, self.ink)
                };
                let _ = self.shape(root, track, th / 2.0, alpha, rgb);
                let k = th - 4.0 * s;
                let kx = if on {
                    track.0 + tw - k - 2.0 * s
                } else {
                    track.0 + 2.0 * s
                };
                let _ = self.shape(root, (kx, track.1 + 2.0 * s, k, k), k / 2.0, 255, [255; 3]);
            }
        }
        self.actions.push((card, row.action));
        y + ROW + GAP
    }

    fn windows_row(
        &mut self,
        root: &ContainerVisual,
        y: f32,
        label: &'static str,
        uri: &'static str,
    ) {
        self.row(
            root,
            y,
            Row {
                icon: Sym::Gear,
                label: prefs::tr(label),
                detail: "",
                mark: Mark::None,
                action: Action::Windows(uri),
            },
        );
    }

    fn focus(&mut self, root: &ContainerVisual) {
        let on = focus_mode::on();
        let label = if focus_mode::failed() {
            "Windows did not allow the change"
        } else {
            "Do Not Disturb"
        };
        let mut y = self.row(
            root,
            TOP,
            Row {
                icon: Sym::Moon,
                label: prefs::tr(label),
                detail: "",
                mark: Mark::Switch(on),
                action: Action::ToggleFocus,
            },
        );
        let running = focus_mode::until().filter(|_| on);
        for (until, icon, label) in [
            (Until::Hour, Sym::Clock, "For 1 hour"),
            (Until::Evening, Sym::Moon, "Until this evening"),
            (Until::Morning, Sym::Sun, "Until tomorrow morning"),
        ] {
            let chosen = running == Some(until);
            let ends = focus_mode::ends_at()
                .filter(|_| chosen)
                .unwrap_or_else(|| focus_mode::would_end_at(until));
            y = self.row(
                root,
                y,
                Row {
                    icon,
                    label: prefs::tr(label),
                    detail: &ends,
                    mark: if chosen { Mark::Check } else { Mark::None },
                    action: Action::FocusUntil(until),
                },
            );
        }
        self.windows_row(
            root,
            y,
            "Notification settings in Windows",
            "ms-settings:notifications",
        );
    }

    fn share(&mut self, root: &ContainerVisual) {
        let s = self.scale;
        let (left, inner) = (PAD * s, self.inner());
        let mut y = TOP;
        if let Some(send) = &self.sending {
            let side = QR * s;
            let r = (left + (inner - side) / 2.0, y * s, side, side);
            if let Some(qr) = &send.qr {
                let _ = self.shape(root, r, 14.0 * s, 255, [255; 3]);
                let m = 6.0 * s;
                let _ = self.image(root, qr, (r.0 + m, r.1 + m, side - 2.0 * m, side - 2.0 * m));
            }
            y += QR + 8.0;
            let p = send.progress;
            let status = if p.active && p.total > 0 {
                format!(
                    "{} {}",
                    prefs::tr("Sending"),
                    percent_label(p.sent as f32 / p.total as f32)
                )
            } else if p.files_done > 0 {
                prefs::tr("Sent").to_string()
            } else {
                prefs::tr("Scan with a phone on the same Wi-Fi").to_string()
            };
            for (value, weight, color, dy) in [
                (send.name.as_str(), 600, self.ink, 0.0),
                (status.as_str(), 500, self.dim_ink, 22.0),
            ] {
                self.text(
                    root,
                    value,
                    13.0,
                    weight,
                    color,
                    (left + 4.0 * s, (y + dy) * s, inner - 8.0 * s, 22.0 * s),
                );
            }
            y += 60.0;
        } else {
            let hint = if self.failed {
                "Could not share this file. Check the Wi-Fi connection."
            } else {
                "Your phone scans a code to download the file"
            };
            self.text(
                root,
                prefs::tr(hint),
                12.0,
                500,
                self.dim_ink,
                (left + 4.0 * s, (y + 10.0) * s, inner - 8.0 * s, 24.0 * s),
            );
            y += 50.0;
        }
        let label = if self.picking {
            "Choosing a file…"
        } else if self.sending.is_some() {
            "Choose another file…"
        } else {
            "Choose a file…"
        };
        y = self.row(
            root,
            y,
            Row {
                icon: Sym::Folder,
                label: prefs::tr(label),
                detail: "",
                mark: Mark::None,
                action: Action::PickFile,
            },
        );
        self.windows_row(
            root,
            y,
            "Sharing settings in Windows",
            "ms-settings:crossdevice",
        );
    }

    fn display(&mut self, root: &ContainerVisual) {
        let s = self.scale;
        let card = (PAD * s, TOP * s, self.inner(), 70.0 * s);
        let _ = self.shape(root, card, 17.0 * s, 27, self.ink);
        self.text(
            root,
            prefs::tr("Brightness"),
            13.0,
            600,
            self.ink,
            (
                card.0 + 14.0 * s,
                card.1 + 8.0 * s,
                card.2 - 28.0 * s,
                22.0 * s,
            ),
        );
        match brightness::latest() {
            Some(level) => {
                self.symbol(
                    root,
                    Sym::Sun,
                    (card.0 + 14.0 * s, card.1 + 37.0 * s, 18.0 * s, 18.0 * s),
                );
                let track = (
                    card.0 + 44.0 * s,
                    card.1 + 31.0 * s,
                    card.2 - 60.0 * s,
                    30.0 * s,
                );
                if let Some((fill, clip, thumb)) =
                    self.slider_parts(root, track, level as f32 / 100.0)
                {
                    self.slider = Some(Slider {
                        track,
                        fill,
                        clip,
                        thumb,
                        percent: (
                            String::new(),
                            None,
                            (
                                card.0 + card.2 - 52.0 * s,
                                card.1 + 8.0 * s,
                                40.0 * s,
                                22.0 * s,
                            ),
                        ),
                    });
                    self.show_percent(level as f32 / 100.0);
                }
            }
            None => {
                self.text(
                    root,
                    prefs::tr("Unavailable"),
                    12.0,
                    500,
                    self.dim_ink,
                    (
                        card.0 + 14.0 * s,
                        card.1 + 36.0 * s,
                        card.2 - 28.0 * s,
                        22.0 * s,
                    ),
                );
            }
        }
        let y = self.row(
            root,
            TOP + 70.0 + GAP,
            Row {
                icon: Sym::Moon,
                label: prefs::tr("Dark Mode"),
                detail: "",
                mark: Mark::Switch(cc::dark_on()),
                action: Action::ToggleDark,
            },
        );
        self.windows_row(
            root,
            y,
            "Display & night light in Windows",
            "ms-settings:display",
        );
    }

    /// That there is no second screen, or why the last choice failed.
    fn note(&self) -> Option<&'static str> {
        match (self.screens.has_second(), self.failed) {
            (false, true) => Some("Connect a second screen first"),
            (false, false) => Some("No second screen connected"),
            (true, true) => Some("Windows did not allow the change"),
            (true, false) => None,
        }
    }

    fn projection(&mut self, root: &ContainerVisual) {
        let s = self.scale;
        let mut y = TOP;
        if let Some(note) = self.note() {
            let r = ((PAD + 4.0) * s, (TOP - 8.0) * s, self.inner(), 22.0 * s);
            let (weight, ink) = if self.failed {
                (700, self.ink)
            } else {
                (500, self.dim_ink)
            };
            self.text(root, prefs::tr(note), 12.0, weight, ink, r);
            y += 26.0;
        }
        for mode in MODES {
            self.mode_row(root, y, mode);
            y += ROW + GAP;
        }
        self.row(
            root,
            y,
            Row {
                icon: Sym::Wifi,
                label: prefs::tr("Connect a wireless display"),
                detail: "",
                mark: Mark::None,
                action: Action::Windows("ms-settings-connectabledevices:devicediscovery"),
            },
        );
    }

    /// One way of using the screens: a drawing of both, lit where the picture
    /// goes, and a check on the mode in use.
    fn mode_row(&mut self, root: &ContainerVisual, y: f32, mode: Mode) {
        let s = self.scale;
        let chosen = mode == self.choice;
        let (card, disc) = self.card(root, y, chosen);
        let (laptop, second) = match mode {
            Mode::PcOnly => (true, false),
            Mode::Duplicate | Mode::Extend => (true, true),
            Mode::SecondOnly => (false, true),
        };
        // Duplicate: the same picture twice, so the screens overlap.
        let (gap, up) = if mode == Mode::Duplicate {
            (6.0, 4.0)
        } else {
            (11.0, 0.0)
        };
        let (w, h) = (9.5, 7.5);
        let x = disc.0 + (disc.2 - (w + gap) * s) / 2.0;
        let y = disc.1 + (disc.3 - (h - up) * s) / 2.0;
        for (dx, dy, lit) in [(0.0, 0.0, laptop), (gap, up, second)] {
            let screen = (x + dx * s, y - dy * s, w * s, h * s);
            let alpha = if lit { 245 } else { 95 };
            let _ = self.shape(root, screen, 2.0 * s, alpha, self.disc_ink(chosen));
        }
        let label = prefs::tr(match mode {
            Mode::PcOnly => "PC screen only",
            Mode::Duplicate => "Duplicate screens",
            Mode::Extend => "Extend screens",
            Mode::SecondOnly => "Second screen only",
        });
        let text = (
            card.0 + TEXT_X * s,
            card.1 + 13.0 * s,
            card.2 - 90.0 * s,
            22.0 * s,
        );
        self.text(root, label, 13.0, 600, self.ink, text);
        if self.screens.in_use(mode) {
            let x = card.0 + card.2 - 30.0 * s;
            self.symbol(root, Sym::Check, (x, card.1 + 15.0 * s, 16.0 * s, 16.0 * s));
        }
        self.actions.push((card, Action::Project(mode)));
    }

    /// True when the panel can go: the mode chosen is already in use.
    fn choose(&mut self, mode: Mode) -> bool {
        if self.switching || self.closing {
            return false;
        }
        match self.screens.press(mode) {
            Press::Close => return true,
            Press::Switch(mode) => {
                (self.choice, self.switching, self.failed) = (mode, true, false);
                self.redraw();
                let target = self.popup.hwnd.0 as isize;
                std::thread::spawn(move || {
                    let result = azr_platform::projection::switch(mode);
                    log::line("projection", &format!("{mode:?}: {result:?}"));
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(target as *mut _)),
                            WM_SWITCHED,
                            WPARAM(result.is_ok() as usize),
                            LPARAM(0),
                        );
                    }
                });
            }
        }
        false
    }

    /// Redraws the percent beside the brightness slider when it changed.
    fn show_percent(&mut self, level: f32) {
        let text = percent_label(level);
        let Some((shown, old, rect)) = self.slider.as_mut().map(|s| s.percent.clone()) else {
            return;
        };
        if shown == text {
            return;
        }
        let root = self.popup.content.clone();
        let sprite = self.text(&root, &text, 12.0, 500, self.dim_ink, rect);
        if let (Some(old), Ok(children)) = (old, root.Children()) {
            let _ = children.Remove(&old);
        }
        if let Some(s) = self.slider.as_mut() {
            s.percent = (text, sprite, rect);
        }
    }

    fn slide(&mut self, x: f32) {
        let Some(sl) = &self.slider else { return };
        let knob = cc::KNOB.0 * self.scale;
        let level = azr_core::hud::slider::value_at_thumb(x, sl.track.0, sl.track.2, knob, false);
        cc::place_slider(&sl.fill, &sl.clip, &sl.thumb, sl.track, level, self.scale);
        services::set_brightness(level);
        self.show_percent(level);
    }

    fn follow_brightness(&mut self) {
        if let (false, Some(sl), Some(v)) = (self.dragging, &self.slider, brightness::latest()) {
            let level = v as f32 / 100.0;
            cc::place_slider(&sl.fill, &sl.clip, &sl.thumb, sl.track, level, self.scale);
            self.show_percent(level);
        }
    }

    fn stop_sending(&mut self) {
        if let Some(s) = self.sending.take() {
            drop_later(s.server, s.progress.active);
        }
    }

    fn pick_file(&mut self) {
        if self.picking {
            return;
        }
        self.picking = true;
        self.failed = false;
        let target = self.popup.hwnd.0 as isize;
        // Clicks in the file window are outside this page and must not close it.
        input::end_dismiss_for(target, WM_PAGE_CLOSE);
        let title = prefs::tr("Choose a file…");
        let en = prefs::get().lang == azr_core::i18n::Lang::En;
        let qr_px = ((QR - 12.0) * self.scale).floor().max(1.0) as u32;
        std::thread::spawn(move || {
            let picked = pick_and_serve(title, en, qr_px, target);
            *PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(picked);
            post(target, WM_PICKED);
        });
        self.render();
    }

    fn picked(&mut self) {
        let Some(picked) = PICKED.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        self.picking = false;
        let open = self.popup.is_visible() && !self.closing;
        match picked {
            Picked::Cancelled => {}
            Picked::Failed(e) => {
                log::line("cc-page", &format!("share failed: {e}"));
                self.failed = true;
            }
            // Closed meanwhile: nobody can see the code.
            Picked::Ready(r) if !open => drop_later(r.server, false),
            Picked::Ready(r) => {
                self.stop_sending();
                let qr =
                    r.qr.and_then(|b| self.gfx.surface_from_bgra(r.qr_px, r.qr_px, &b).ok());
                self.sending = Some(Sending {
                    server: r.server,
                    name: r.name,
                    qr,
                    progress: Progress::default(),
                });
            }
        }
        if open {
            self.render();
            // The file window leaves the focus to whatever is behind it. A
            // window filling the screen there would close this page.
            azr_platform::wins::focus::ask_foreground(self.popup.hwnd.0 as isize);
            let (x, y, w, h) = self.popup.rect;
            input::begin_dismiss(
                (x, y, x + w, y + h),
                self.popup.hwnd.0 as isize,
                WM_PAGE_CLOSE,
            );
        }
    }

    fn sending(&mut self) {
        let hidden = !self.popup.is_visible();
        let Some(s) = self.sending.as_mut() else {
            return;
        };
        if let Some(p) = s.server.progress.try_iter().last() {
            s.progress = p;
        }
        if s.server.is_expired() || (hidden && !s.progress.active) {
            self.stop_sending();
        }
        if self.page == Page::Share {
            self.redraw();
        }
    }

    /// Starts dragging the slider, or tells which action was pressed.
    fn click(&mut self, x: f32, y: f32) -> Option<Action> {
        if self.closing {
            return None;
        }
        if self.slider.as_ref().is_some_and(|s| hit(s.track, x, y)) {
            self.dragging = true;
            self.slide(x);
            return None;
        }
        self.actions
            .iter()
            .find(|(r, _)| hit(*r, x, y))
            .map(|(_, a)| *a)
    }
}

fn post(target: isize, msg: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(target as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

/// Worker thread: file window, local server, code.
fn pick_and_serve(title: &str, en: bool, qr_px: u32, target: isize) -> Picked {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    let path = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let path = pick::open_file(title, &[]);
        if com.is_ok() {
            CoUninitialize();
        }
        path
    };
    let Some(path) = path else {
        return Picked::Cancelled;
    };
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match sendsrv::start(&[path], en, move || post(target, WM_SENDING)) {
        Ok(server) => Picked::Ready(Ready {
            qr: azr_core::qr::encode(&server.url).map(|m| azr_core::qr::render(&m, qr_px, 1)),
            qr_px,
            server,
            name,
        }),
        Err(e) => Picked::Failed(e),
    }
}

fn run(action: Action) {
    match action {
        Action::Back if with(|p| p.page) == Some(Page::WifiPassword) => {
            close(false);
            crate::netmenu::reopen_wifi();
        }
        Action::Back => close(true),
        Action::ShowPassword => {
            with(|p| p.show_password());
        }
        Action::Join => {
            with(|p| p.join());
        }
        Action::ToggleFocus => focus_mode::toggle(),
        Action::FocusUntil(until) => focus_mode::turn_on(until),
        Action::PickFile => {
            with(|p| p.pick_file());
        }
        Action::Project(mode) => {
            if with(|p| p.choose(mode)).unwrap_or(false) {
                close(false);
            }
        }
        Action::ToggleDark => {
            cc::toggle_dark();
            with(|p| {
                if p.place() {
                    p.render();
                }
            });
        }
        Action::Windows(uri) => {
            close(false);
            launch::open(uri);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = || lp.0 as i16 as f32;
    match msg {
        WM_PAGE_CLOSE | WM_DISPLAYCHANGE => close(false),
        WM_TIMER if wp.0 == CLOSE_TIMER => finish_close(hwnd),
        WM_PICKED => {
            with(|p| p.picked());
        }
        WM_SENDING => {
            with(|p| p.sending());
        }
        services::WM_BRIGHT => {
            with(|p| p.follow_brightness());
        }
        WM_SWITCHED => {
            let ok = wp.0 == 1;
            let shown = with(|p| {
                p.switching = false;
                let shown = p.page == Page::Projection;
                if shown && !ok {
                    p.failed = true;
                    p.redraw();
                }
                shown
            });
            if ok && shown == Some(true) {
                close(false);
            }
        }
        WM_LBUTTONDOWN => {
            let action = with(|p| p.click(x(), (lp.0 >> 16) as i16 as f32)).flatten();
            if with(|p| p.dragging).unwrap_or(false) {
                let _ = SetCapture(hwnd);
            }
            if let Some(action) = action {
                run(action);
            }
        }
        WM_MOUSEMOVE => {
            with(|p| {
                if p.dragging {
                    p.slide(x());
                }
            });
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let was = with(|p| std::mem::take(&mut p.dragging)).unwrap_or(false);
            if was && msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => close(false),
        WM_KEYDOWN if wp.0 as u16 == VK_DOWN.0 => {
            next_projection(1);
        }
        WM_KEYDOWN if wp.0 as u16 == VK_UP.0 => {
            next_projection(-1);
        }
        wifi_password::WM_JOINED => {
            with(|p| p.joined(wp.0, lp.0));
        }
        WM_TIMER if wp.0 == wifi_password::DONE_TIMER => {
            if with(|p| p.done()).unwrap_or(false) {
                close(false);
            }
        }
        WM_CHAR => {
            with(|p| p.type_password(wp.0 as u32));
        }
        WM_KEYDOWN if wp.0 as u16 == VK_RETURN.0 => {
            with(|p| p.join());
            let choice = with(|p| (p.page == Page::Projection).then_some(p.choice)).flatten();
            if let Some(mode) = choice {
                run(Action::Project(mode));
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

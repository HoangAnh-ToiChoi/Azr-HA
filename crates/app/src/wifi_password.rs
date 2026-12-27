//! The page that asks for the password of a Wi-Fi network.

use super::*;
use azr_core::wifi_join::{Auth, Button, Outcome, Password, Press as Tap, Stage};
use windows_numerics::Vector3;

/// Worker -> UI: how joining ended (wp) for which attempt (lp).
pub(super) const WM_JOINED: u32 = WM_APP + 166;
/// Characters that fit in the field.
const FIELD_CHARS: usize = 28;
/// How long "Connected" stays before the page goes.
const DONE_MS: u32 = 900;
pub(super) const DONE_TIMER: usize = 3;
const GREEN: [u8; 3] = [40, 180, 85];
const BACKSPACE: u32 = 0x08;
const PASTE: u32 = 0x16;
const CTRL_BACKSPACE: u32 = 0x7F;

#[derive(Default)]
pub(super) struct Asking {
    network: Option<(String, Auth)>,
    password: Password,
    stage: Stage,
    /// What the next drawing plays, once.
    shake: bool,
    pressed: bool,
    /// Counts attempts, so that the end of an abandoned one is ignored.
    attempt: isize,
    note: Option<&'static str>,
}

impl Asking {
    pub(super) fn forget(&mut self) {
        *self = Asking {
            attempt: self.attempt + 1,
            ..Default::default()
        };
    }
}

pub fn ask(comp: &Compositor, work: RECT, top: i32, dpi: f32, ssid: String, auth: Auth) {
    if !prepare(comp, dpi) {
        return;
    }
    with(|p| {
        p.wifi.forget();
        p.wifi.network = Some((ssid, auth));
    });
    show(comp, work, top, dpi, Page::WifiPassword);
}

impl PageWin {
    pub(super) fn wifi_height(&self) -> f32 {
        let note = if self.wifi.note.is_some() { 24.0 } else { 0.0 };
        26.0 + note + 2.0 * (ROW + GAP)
    }

    pub(super) fn wifi_password(&mut self, root: &ContainerVisual) {
        let s = self.scale;
        let line = |y: f32, w: f32| ((PAD + 4.0) * s, y * s, w - 8.0 * s, 22.0 * s);
        let inner = self.inner();
        let name = self.wifi.network.as_ref().map_or("", |n| n.0.as_str());
        let asked = format!("{} \u{201C}{name}\u{201D}", prefs::tr("Password for"));
        self.text(
            root,
            &asked,
            12.0,
            500,
            self.dim_ink,
            line(TOP - 8.0, inner),
        );
        let mut y = TOP + 26.0;

        // The field moves as one piece when the password is refused.
        let Some(group) = self.group(root) else {
            return;
        };
        if std::mem::take(&mut self.wifi.shake) {
            let _ = motion::shake(&self.comp, &group, 9.0 * s);
        }
        let (whole, root) = (root, &group);
        let (card, disc) = self.card(root, y, false);
        let icon = |d: Rect| {
            let m = (d.2 - 17.0 * s) / 2.0;
            (d.0 + m, d.1 + m, 17.0 * s, 17.0 * s)
        };
        self.symbol(root, Sym::Lock, icon(disc));
        let eye = (card.0 + card.2 - disc.2 - 7.0 * s, disc.1, disc.2, disc.3);
        let visible = self.wifi.password.visible;
        let (alpha, rgb) = if visible {
            (255, prefs::accent())
        } else {
            (24, self.ink)
        };
        let _ = self.shape(root, eye, eye.3 / 2.0, alpha, rgb);
        self.symbol_in(root, Sym::EyeSlash, icon(eye), self.disc_ink(visible));
        let field = (
            card.0 + TEXT_X * s,
            card.1 + 13.0 * s,
            eye.0 - card.0 - (TEXT_X + 6.0) * s,
            22.0 * s,
        );
        if self.wifi.password.is_empty() {
            self.text(root, "|", 13.0, 500, self.ink, field);
            let hint = (field.0 + 6.0 * s, field.1, field.2 - 6.0 * s, field.3);
            self.text(root, prefs::tr("Password"), 13.0, 500, self.dim_ink, hint);
        } else {
            let mut shown = self.wifi.password.shown(FIELD_CHARS);
            shown.push('|');
            self.secret_text(root, &shown, 13.0, 600, field);
            azr_core::wifi_join::wipe(shown);
        }
        self.actions.push((eye, Action::ShowPassword));
        y += ROW + GAP;

        let root = whole;
        if let Some(note) = self.wifi.note {
            self.text(root, prefs::tr(note), 12.0, 700, self.ink, line(y, inner));
            y += 24.0;
        }

        self.connect_button(root, (PAD * s, y * s, inner, ROW * s));
    }

    fn group(&self, root: &ContainerVisual) -> Option<ContainerVisual> {
        let group = self.comp.CreateContainerVisual().ok()?;
        root.Children().ok()?.InsertAtTop(&group).ok()?;
        Some(group)
    }

    /// One full-width button: grey until a password is possible, then the
    /// accent colour, a turning ring while connecting, green when done.
    fn connect_button(&mut self, root: &ContainerVisual, r: Rect) {
        let s = self.scale;
        let Some(group) = self.group(root) else {
            return;
        };
        let look = self.wifi.stage.button(&self.wifi.password);
        let (alpha, fill, ink) = match look {
            Button::Dim => (22, self.ink, self.dim_ink),
            Button::Ready | Button::Busy => (255, prefs::accent(), [255; 3]),
            Button::Done => (255, GREEN, [255; 3]),
        };
        let _ = self.shape(&group, r, r.3 / 2.0, alpha, fill);
        // Icon and text are centred together.
        let mark = match look {
            Button::Busy | Button::Done => 18.0 * s,
            Button::Dim | Button::Ready => 0.0,
        };
        let gap = if mark > 0.0 { 9.0 * s } else { 0.0 };
        let label = prefs::tr(self.wifi.stage.label());
        let width = (self.text_width(label, 14.0, 650) + 2.0).min(r.2 - mark - gap);
        let left = (r.0 + (r.2 - mark - gap - width) / 2.0).round();
        let text = (
            left + mark + gap,
            (r.1 + (r.3 - 24.0 * s) / 2.0).round(),
            width,
            24.0 * s,
        );
        self.text(&group, label, 14.0, 650, ink, text);
        let icon = (left, r.1 + (r.3 - mark) / 2.0, mark, mark);
        match look {
            Button::Busy => self.spinner(&group, icon, ink),
            Button::Done => self.symbol_in(&group, Sym::Check, icon, ink),
            Button::Dim | Button::Ready => {}
        }
        if std::mem::take(&mut self.wifi.pressed) {
            let center = Vector3 {
                X: r.0 + r.2 / 2.0,
                Y: r.1 + r.3 / 2.0,
                Z: 0.0,
            };
            let _ = motion::press(&self.comp, &group, center);
        }
        self.actions.push((r, Action::Join));
    }

    pub(super) fn show_password(&mut self) {
        self.wifi.password.visible = !self.wifi.password.visible;
        self.redraw();
    }

    pub(super) fn type_password(&mut self, code: u32) {
        if self.page != Page::WifiPassword || self.wifi.stage != Stage::Typing || self.closing {
            return;
        }
        let fits = match code {
            BACKSPACE => {
                self.wifi.password.backspace();
                true
            }
            CTRL_BACKSPACE => {
                self.wifi.password.clear();
                true
            }
            PASTE => {
                let owner = self.popup.hwnd.0 as isize;
                let Some(text) = azr_platform::clipboard::text_to_paste(owner) else {
                    return;
                };
                let fits = self.wifi.password.paste(&text);
                azr_core::wifi_join::wipe(text);
                fits
            }
            0..=31 => return,
            _ => char::from_u32(code).is_some_and(|c| self.wifi.password.type_char(c)),
        };
        self.wifi.note =
            (!fits).then_some("Wi-Fi passwords have no accents. Switch your keyboard to English.");
        self.redraw();
    }

    pub(super) fn join(&mut self) {
        if self.page != Page::WifiPassword || self.closing {
            return;
        }
        match self.wifi.stage.press(&self.wifi.password) {
            Tap::Wait => return,
            Tap::Explain => {
                self.wifi.note = Some("Wi-Fi passwords have 8 to 63 characters.");
                (self.wifi.shake, self.wifi.pressed) = (true, true);
                return self.redraw();
            }
            Tap::Join => {}
        }
        let Some((ssid, auth)) = self.wifi.network.clone() else {
            return;
        };
        (self.wifi.stage, self.wifi.pressed) = (Stage::Joining, true);
        self.wifi.note = None;
        self.wifi.attempt += 1;
        let (target, attempt) = (self.popup.hwnd.0 as isize, self.wifi.attempt);
        let password = self.wifi.password.text().to_string();
        azr_platform::wifi_join::join(ssid, auth, password, move |outcome| unsafe {
            let _ = PostMessageW(
                Some(HWND(target as *mut _)),
                WM_JOINED,
                WPARAM(outcome as usize),
                LPARAM(attempt),
            );
        });
        self.redraw();
    }

    pub(super) fn joined(&mut self, outcome: usize, attempt: isize) {
        if attempt != self.wifi.attempt || self.wifi.stage != Stage::Joining {
            return;
        }
        if outcome == Outcome::Joined as usize {
            self.wifi.stage = Stage::Joined;
            unsafe {
                SetTimer(Some(self.popup.hwnd), DONE_TIMER, DONE_MS, None);
            }
        } else {
            self.wifi.stage = Stage::Typing;
            self.wifi.shake = true;
            self.wifi.note = Some(if outcome == Outcome::WrongPassword as usize {
                "Wrong password. Check it and try again."
            } else {
                "Could not connect. Try moving closer to the router."
            });
        }
        self.redraw();
    }

    /// "Connected" was on screen long enough; false when the page moved on.
    pub(super) fn done(&self) -> bool {
        unsafe {
            let _ = KillTimer(Some(self.popup.hwnd), DONE_TIMER);
        }
        self.page == Page::WifiPassword && self.wifi.stage == Stage::Joined
    }
}

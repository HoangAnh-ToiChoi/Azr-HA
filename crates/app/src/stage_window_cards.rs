//! Window cards: with "Minimizing one of several windows: Only that window",
//! a window minimized while its app keeps another window on screen goes to the
//! queue as its own card (`<app>#<hwnd>`, see `azr_core::stage::window_key`).
//! Every decision is in `azr_core::stage`; this only answers "which card is
//! this window in" for the Stage wiring.

use super::*;
use azr_core::dock::items::Win;
use azr_core::stage::{card_key, card_owns, makes_room, minimize_key};

impl St {
    /// The card `w` belongs to now.
    pub(super) fn card_of(&self, w: &Win, split: &[isize]) -> String {
        card_key(&key_of(&w.path), w.hwnd, split)
    }

    /// The card of a window about to grow out of the Dock, when Stage has to
    /// make room for it (`makes_room`).
    pub(super) fn room_card(&self, hwnd: isize) -> Option<String> {
        if !self.active || paused() || crate::fullscreen::active() {
            return None;
        }
        let split = self.model.split_windows();
        // Hidden in the tray it is in no list: asked by process.
        let listed = stage_windows()
            .into_iter()
            .find(|w| w.hwnd == hwnd)
            .map(|w| w.path);
        let path = listed.or_else(|| {
            let mut pid = 0u32;
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                    HWND(hwnd as *mut _),
                    Some(&mut pid),
                )
            };
            enumerate::exe_path_of_pid(pid)
        })?;
        let card = card_key(&key_of(&path), hwnd, &split);
        let managed = !excluded(&card) && !self.refused.iter().any(|r| r == app_of(&card));
        let queued = self.model.strip.iter().flatten().any(|c| *c == card);
        makes_room(managed, queued, self.model.on_screen(&card)).then_some(card)
    }

    /// `make_room`: the window itself is hidden or minimized still, so it is
    /// neither moved nor activated here.
    pub(super) fn on_make_room(&mut self, hwnd: isize) {
        // Whoever left for an earlier app is not to come back for this one.
        self.room_left.clear();
        let Some(card) = self.room_card(hwnd) else {
            return;
        };
        log::line("stage", &format!("room for {card}"));
        self.quiet = false;
        let wins = stage_windows();
        let running = running_apps(&wins, &self.refused, &self.model.split_windows());
        let ch = self.focus_model(&card, &running, hwnd);
        self.room_left = ch.park.clone();
        self.quick_leave = true;
        self.apply(ch, &wins, 0);
        self.quick_leave = false;
    }

    /// Whether the card `key` holds the window `w`.
    pub(super) fn owns(key: &str, w: &Win, split: &[isize]) -> bool {
        card_owns(key, &key_of(&w.path), w.hwnd, split)
    }

    /// The card the minimize button on `w` sends to the queue.
    pub(super) fn minimize_card(&self, w: &Win, wins: &[Win]) -> String {
        let split = self.model.split_windows();
        let own = self.card_of(w, &split);
        if split.contains(&w.hwnd) {
            return own;
        }
        let app = key_of(&w.path);
        // Keep sibling windows as separate cards even when Windows has already
        // started minimizing them. `on_minimize` can run after several Chrome
        // windows have all become iconic; filtering minimized/parked siblings
        // here made every event fall back to the shared executable key.
        let others = wins
            .iter()
            .any(|o| o.hwnd != w.hwnd && key_of(&o.path) == app);
        minimize_key(
            &app,
            w.hwnd,
            others,
            prefs::get().stage_minimize_window_alone,
        )
    }
}

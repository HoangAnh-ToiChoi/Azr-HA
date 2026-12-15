//! Window cards: with "Minimizing one of several windows: Only that window",
//! a window minimized while its app keeps another window on screen goes to the
//! queue as its own card (`<app>#<hwnd>`, see `azr_core::stage::window_key`).
//! Every decision is in `azr_core::stage`; this only answers "which card is
//! this window in" for the Stage wiring.

use super::*;
use azr_core::dock::items::Win;
use azr_core::stage::{card_key, card_owns, minimize_key};

impl St {
    /// The card `w` belongs to now.
    pub(super) fn card_of(&self, w: &Win, split: &[isize]) -> String {
        card_key(&key_of(&w.path), w.hwnd, split)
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

//! Stage coming back after a game without moving anything, and windows left
//! off screen with no record brought back when the user asks for them.
//! Decisions: `azr_core::stage::{resume_quiet, quiet_observe, rescue_needed}`.

use super::*;

impl St {
    /// Cards of the windows the user can see now (not minimized, not queued).
    pub(super) fn on_screen_cards(&self) -> Vec<String> {
        let split = self.model.split_windows();
        let mut keys: Vec<String> = Vec::new();
        for w in stage_windows() {
            if focus::is_minimized(w.hwnd)
                || park::is_parked(w.hwnd)
                || self.parked.iter().any(|(p, _)| p.hwnd == w.hwnd)
            {
                continue;
            }
            let k = self.card_of(&w, &split);
            if !k.is_empty()
                && !keys.contains(&k)
                && !excluded(&k)
                && !self.refused.iter().any(|r| r == app_of(&k))
            {
                keys.push(k);
            }
        }
        keys
    }

    /// The user asked for `hwnd` (Dock, card, Alt+Tab) but it sits off screen
    /// with no parked record, so nothing would ever put it back: bring it to
    /// the middle of its screen.
    pub(super) fn rescue_if_stuck(&mut self, hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        // A park still on its way back from the worker has a record too.
        let recorded = self.parked.iter().any(|(p, _)| p.hwnd == hwnd)
            || self.min.to_park.iter().any(|(h, _)| *h == hwnd)
            || winops::park_waiting(hwnd);
        if rules::rescue_needed(park::is_parked(hwnd), recorded) && park::rescue(hwnd) {
            log::line(
                "stage",
                &format!("rescued {hwnd}: off screen with no record"),
            );
        }
    }
}

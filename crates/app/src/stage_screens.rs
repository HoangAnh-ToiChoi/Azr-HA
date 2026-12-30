//! Which windows a Stage decision leaves alone when each monitor has its own
//! Stage (`azr_core::stage_screens` holds the rule).

use super::{park, stage_windows, St};
use crate::prefs;
use azr_core::dock::items::Win;
use azr_core::stage_screens::{elsewhere, Elsewhere, Seen};
use azr_platform::wins::{focus, maximized};

impl St {
    /// For the monitor `hwnd` is on, or comes back to when it is queued.
    pub(super) fn elsewhere(&self, card: &str, hwnd: isize) -> Elsewhere {
        if !prefs::get().stage_per_screen || hwnd == 0 {
            return Elsewhere::default();
        }
        // Everything on its queue card comes back with it.
        let group = self
            .model
            .strip
            .iter()
            .find(|g| g.iter().any(|a| a == card));
        let mut here: Vec<isize> = self
            .parked
            .iter()
            .filter(|(p, a)| p.hwnd == hwnd || group.is_some_and(|g| g.contains(a)))
            .map(|(p, _)| maximized::monitor_of_rect(p.rect))
            .collect();
        if !self.parked.iter().any(|(p, _)| p.hwnd == hwnd) {
            here.push(maximized::monitor_of(hwnd));
        }
        self.away_from(card, &here, &stage_windows())
    }

    /// For the monitor whose desktop was clicked.
    pub(super) fn elsewhere_of_desktop(&self, wins: &[Win]) -> Elsewhere {
        if !prefs::get().stage_per_screen {
            return Elsewhere::default();
        }
        self.away_from("", &[maximized::monitor_of_pointer()], wins)
    }

    fn away_from(&self, card: &str, here: &[isize], wins: &[Win]) -> Elsewhere {
        let split = self.model.split_windows();
        let seen: Vec<Seen> = wins
            .iter()
            .filter(|w| {
                !focus::is_minimized(w.hwnd)
                    && !park::is_parked(w.hwnd)
                    && !self.parked.iter().any(|(p, _)| p.hwnd == w.hwnd)
            })
            .map(|w| Seen {
                card: self.card_of(w, &split),
                hwnd: w.hwnd,
                screen: maximized::monitor_of(w.hwnd),
            })
            .filter(|w| !w.card.is_empty() && !super::excluded(&w.card))
            .collect();
        elsewhere(&seen, card, here, prefs::get().stage_minimize_window_alone)
    }
}

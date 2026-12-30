//! One Stage per monitor (an option, off by default): what is on the other
//! monitors is left out of a switch, a minimize or a click on the desktop.

use crate::stage::{split_key, window_key, Change, Stage};

/// A window that is on screen now, neither queued nor minimized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The card that holds it.
    pub card: String,
    pub hwnd: isize,
    /// Its monitor; 0 when unknown.
    pub screen: isize,
}

/// What a decision about one monitor must leave alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elsewhere {
    /// Cards with a window on another monitor.
    pub cards: Vec<String>,
    /// Cards of their own for the windows on this monitor of an app that also
    /// has one on another: only these make room.
    pub halves: Vec<String>,
}

/// Sorts the windows by monitor for a decision about `here`: one monitor, or
/// more when the windows of a card go back to several. `target` is the card the
/// user acts on: it always belongs here. A window or a monitor that is
/// not known counts as here, as when Stage knew one screen only.
pub fn elsewhere(seen: &[Seen], target: &str, here: &[isize], per_window: bool) -> Elsewhere {
    let mut out = Elsewhere::default();
    if here.is_empty() || here.contains(&0) {
        return out;
    }
    let away = |w: &Seen| w.screen != 0 && !here.contains(&w.screen);
    for w in seen {
        if w.card != target && away(w) && !out.cards.contains(&w.card) {
            out.cards.push(w.card.clone());
        }
    }
    if per_window {
        out.halves = seen
            .iter()
            .filter(|w| !away(w) && out.cards.contains(&w.card) && split_key(&w.card).1.is_none())
            .map(|w| window_key(&w.card, w.hwnd))
            .collect();
    }
    out
}

impl Stage {
    /// Runs `act` as if this monitor were the only one.
    fn beside<R>(&mut self, away: &Elsewhere, act: impl FnOnce(&mut Stage) -> R) -> R {
        for card in &away.cards {
            // On screen there before Stage knew it: it stays there.
            if !self.contains(card) && !self.on_screen(card) {
                self.docked.retain(|a| a != card);
                self.current.push(card.clone());
            }
        }
        let halves: Vec<&String> = away
            .halves
            .iter()
            .filter(|h| {
                let app = split_key(h).0;
                self.current.iter().any(|a| a == app) && !self.contains(h)
            })
            .collect();
        let (mut kept, here): (Vec<String>, Vec<String>) = std::mem::take(&mut self.current)
            .into_iter()
            .partition(|a| away.cards.contains(a));
        // Used longest ago: they are the first to make room.
        self.current = halves.iter().map(|h| (*h).clone()).chain(here).collect();
        let out = act(self);
        // Nothing asked for its room: the window is one of its app's again.
        self.current.retain(|a| !halves.contains(&a));
        kept.append(&mut self.current);
        self.current = kept;
        out
    }

    /// [`Stage::focus_ex`] that only clears the monitor `app` is on.
    pub fn focus_beside(
        &mut self,
        app: &str,
        running: &[String],
        maximized: bool,
        away: &Elsewhere,
    ) -> Change {
        let running: Vec<String> = running
            .iter()
            .filter(|a| !away.cards.contains(a))
            .cloned()
            .collect();
        self.beside(away, |s| s.focus_ex(app, &running, maximized))
    }

    /// [`Stage::minimize`] that only takes along what is on the same monitor.
    pub fn minimize_beside(&mut self, app: &str, away: &Elsewhere) -> Change {
        if self.sibling_on_screen(app) {
            // One window of an app that has others on screen: it leaves alone.
            return self.minimize(app);
        }
        self.beside(away, |s| s.minimize(app))
    }

    /// [`Stage::desktop`] for the monitor whose desktop was clicked.
    pub fn desktop_beside(&mut self, away: &Elsewhere) -> Change {
        self.beside(away, |s| s.desktop())
    }
}

//! Azr closes itself while a game fills the screen and is opened again after
//! it. Being open was enough to make games stutter, even with every listener
//! taken back and hardly any processor use (LoL, 31/12/2026: smooth only once
//! Azr was closed).

/// A game that is still starting changes the screen and swaps windows; Azr
/// must still be there to answer that.
pub const SETTLE_MS: u64 = 5_000;
/// Going back into a match Azr was opened over: the game is long settled.
pub const SETTLE_AGAIN_MS: u64 = 1_000;
/// The game is gone: Windows still changes the resolution and its launcher
/// still opens windows. Azr waits until most of that is over; windows still
/// squeezed by then are put back by the Azr opened next.
pub const BACK_MS: u64 = 2_000;
/// Tabbed out of a running match: the Dock and menu bar are wanted soon, but a
/// window that only flashes past must not open Azr over the match.
pub const AWAY_MS: u64 = 1_000;

/// Azr's side: when to close.
#[derive(Default, Debug)]
pub struct Entering {
    since: Option<u64>,
    told: bool,
    again: bool,
}

impl Entering {
    /// Azr was opened while the match still ran.
    pub fn again() -> Self {
        Self {
            again: true,
            ..Self::default()
        }
    }

    /// `in_game`: a game is in front and fills the screen. True once per match.
    pub fn close_now(&mut self, enabled: bool, in_game: bool, now_ms: u64) -> bool {
        if !(enabled && in_game) {
            (self.since, self.told) = (None, false);
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        let settle = if self.again {
            SETTLE_AGAIN_MS
        } else {
            SETTLE_MS
        };
        let due = now_ms.saturating_sub(since) >= settle;
        due && !std::mem::replace(&mut self.told, due)
    }
}

/// The side of the small process that waits: when to open Azr again.
#[derive(Default, Debug)]
pub struct Leaving {
    away_since: Option<u64>,
    gone_since: Option<u64>,
}

impl Leaving {
    /// Out of the match: look often, so that Azr is back on time.
    pub fn away(&self) -> bool {
        self.away_since.is_some()
    }

    pub fn open_now(&mut self, running: bool, in_front: bool, now_ms: u64) -> bool {
        if !running {
            let since = *self.gone_since.get_or_insert(now_ms);
            return now_ms.saturating_sub(since) >= BACK_MS;
        }
        if in_front {
            self.away_since = None;
            return false;
        }
        let since = *self.away_since.get_or_insert(now_ms);
        now_ms.saturating_sub(since) >= AWAY_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn azr_closes_once_the_match_has_settled() {
        let mut e = Entering::default();
        assert!(!e.close_now(true, true, 1_000));
        assert!(!e.close_now(true, true, 1_000 + SETTLE_MS - 1));
        assert!(e.close_now(true, true, 1_000 + SETTLE_MS));
        // Told once: a second waiting process is never started.
        assert!(!e.close_now(true, true, 1_000 + SETTLE_MS + 120));
    }

    #[test]
    fn a_window_that_only_flashes_past_while_loading_starts_the_wait_again() {
        let mut e = Entering::default();
        e.close_now(true, true, 0);
        e.close_now(true, false, 3_000);
        assert!(!e.close_now(true, true, 4_000));
        assert!(!e.close_now(true, true, 6_000));
        assert!(e.close_now(true, true, 4_000 + SETTLE_MS));
    }

    #[test]
    fn switched_off_azr_stays_open_in_games() {
        let mut e = Entering::default();
        assert!(!e.close_now(false, true, 0));
        assert!(!e.close_now(false, true, 60_000));
    }

    #[test]
    fn the_dock_is_back_four_seconds_after_the_game_closed() {
        // Azr itself needs about two of them to start.
        const START_MS: u64 = 2_000;
        let mut l = Leaving::default();
        assert!(!l.open_now(true, true, 0));
        assert!(!l.open_now(false, false, 1_000));
        assert!(!l.open_now(false, false, 1_000 + BACK_MS - 1));
        assert!(l.open_now(false, false, 1_000 + 4_000 - START_MS));
    }

    #[test]
    fn going_back_into_a_match_azr_was_opened_over_closes_it_at_once() {
        let mut e = Entering::again();
        assert!(!e.close_now(true, false, 0));
        assert!(!e.close_now(true, true, 10_000));
        assert!(e.close_now(true, true, 10_000 + SETTLE_AGAIN_MS));
        // Out and in once more.
        assert!(!e.close_now(true, false, 20_000));
        assert!(!e.close_now(true, true, 30_000));
        assert!(e.close_now(true, true, 30_000 + SETTLE_AGAIN_MS));
    }

    #[test]
    fn tabbed_out_of_a_match_azr_is_back_after_a_second() {
        let mut l = Leaving::default();
        assert!(!l.open_now(true, false, 0));
        assert!(l.away());
        assert!(!l.open_now(true, false, AWAY_MS - 1));
        assert!(!l.open_now(true, true, AWAY_MS));
        assert!(!l.away());
        // Counted anew after going back to the match.
        assert!(!l.open_now(true, false, AWAY_MS + 1));
        assert!(l.open_now(true, false, 2 * AWAY_MS + 1));
    }
}

//! A Dock icon keeps hopping after a click until the app shows a window.

/// One hop, up and down.
pub const HOP_MS: u32 = 620;
/// Some apps start in the tray and never show a window; stop then.
pub const GIVE_UP_MS: u128 = 12_000;

pub fn keeps_hopping(has_window: bool, waited_ms: u128) -> bool {
    !has_window && waited_ms < GIVE_UP_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_app_hops_until_its_window_opens() {
        assert!(keeps_hopping(false, 5_000));
        assert!(!keeps_hopping(true, 5_000));
    }

    #[test]
    fn an_app_that_never_shows_a_window_does_not_hop_forever() {
        assert!(!keeps_hopping(false, GIVE_UP_MS));
    }
}

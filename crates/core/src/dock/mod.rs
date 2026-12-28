pub mod badge;
pub mod bounce;
pub mod expr;
pub mod family;
pub mod hide;
pub mod icon_file;
pub mod items;
pub mod keep;
pub mod layout;
pub mod pace;
pub mod reorder;
pub mod ring;

/// Milliseconds one message turn may spend on dressing new icons.
pub const ICON_TURN_MS: u64 = 8;

/// May the Dock dress one more icon in this turn, or let the screen draw first?
pub fn icon_turn_goes_on(spent_ms: u64) -> bool {
    spent_ms < ICON_TURN_MS
}

/// How long to wait before asking Windows again for an icon it did not give,
/// after `failed` refusals; `None` gives up (the program is gone). Right after
/// a start Windows now and then answers nothing for a file it knows, and the
/// Dock kept an empty grey square until the next restart.
pub fn icon_retry_ms(failed: u32) -> Option<u32> {
    [300, 2_000, 10_000, 30_000]
        .get(failed.checked_sub(1)? as usize)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_explorer_without_a_picture_is_asked_for_again() {
        assert!(icon_retry_ms(1).is_some_and(|ms| ms <= 500), "soon");
        let waits: Vec<u32> = (1..9).map_while(icon_retry_ms).collect();
        assert!(waits.is_sorted() && waits.len() >= 3);
    }

    #[test]
    fn a_deleted_program_is_not_asked_for_forever() {
        assert_eq!(icon_retry_ms(5), None);
        assert_eq!(icon_retry_ms(0), None, "nothing failed yet");
    }

    #[test]
    fn a_dock_full_of_new_icons_does_not_freeze_the_screen() {
        assert!(icon_turn_goes_on(0), "one icon per turn at least");
        assert!(!icon_turn_goes_on(ICON_TURN_MS));
        assert!(ICON_TURN_MS * 2 <= 24, "room for a slow last icon");
    }
}

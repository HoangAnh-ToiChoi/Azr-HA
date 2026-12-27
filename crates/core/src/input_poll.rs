//! When to read the Vietnamese keyboard's V/E mode (UniKey, EVKey...). One
//! reading walks every process and Explorer's tray, ~40 ms of CPU: reading it
//! every 650 ms was two thirds of all the CPU Azr used. Read right after
//! something that can switch the mode, and rarely otherwise.

/// Delays between the readings after a hint: the tray icon follows the switch
/// with a short lag.
const AFTER_HINT_MS: [u32; 3] = [150, 450, 800];
/// Safety net for switches Azr cannot see (a custom shortcut, the app's menu).
pub const IDLE_MS: u32 = 3_000;
/// A failed reading keeps the last known mode this long: more than two idle
/// readings, so one miss never blanks the label.
pub const KEEP_MODE_MS: u32 = 7_000;

/// Delay before the next reading, `done` readings after the last hint.
pub fn next_read_ms(done: u8) -> u32 {
    AFTER_HINT_MS.get(done as usize).copied().unwrap_or(IDLE_MS)
}

/// Can this key event have switched the mode? UniKey and EVKey switch on
/// Ctrl+Shift (when released) or Alt+Z.
pub fn may_switch_input(vk: u32, up: bool, ctrl: bool, alt: bool, shift: bool) -> bool {
    match vk {
        0x10 | 0xA0 | 0xA1 => up && (ctrl || alt),
        0x11 | 0xA2 | 0xA3 => up && (shift || alt),
        0x12 | 0xA4 | 0xA5 => up && (ctrl || shift),
        0x5A => !up && alt,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LCTRL: u32 = 0xA2;
    const LSHIFT: u32 = 0xA0;
    const Z: u32 = 0x5A;

    #[test]
    fn switching_the_keyboard_updates_the_label_quickly() {
        assert!(next_read_ms(0) <= 200);
        assert!(next_read_ms(0) + next_read_ms(1) <= 700);
    }

    #[test]
    fn an_idle_menu_bar_reads_the_keyboard_rarely() {
        assert_eq!(next_read_ms(3), IDLE_MS);
        assert_eq!(next_read_ms(u8::MAX), IDLE_MS);
        // At most 12 readings in 30 s (it was 46).
        assert!(30_000 / next_read_ms(u8::MAX) <= 12);
    }

    #[test]
    fn one_failed_reading_does_not_blank_the_label() {
        assert!(KEEP_MODE_MS > 2 * IDLE_MS);
    }

    #[test]
    fn ctrl_shift_released_in_either_order_is_a_switch() {
        assert!(may_switch_input(LCTRL, true, false, false, true));
        assert!(may_switch_input(LSHIFT, true, true, false, false));
    }

    #[test]
    fn alt_z_is_a_switch() {
        assert!(may_switch_input(Z, false, false, true, false));
    }

    #[test]
    fn ordinary_typing_does_not_read_the_keyboard() {
        assert!(!may_switch_input(LSHIFT, true, false, false, false)); // a capital
        assert!(!may_switch_input(Z, false, false, false, false));
        assert!(!may_switch_input(Z, false, true, false, false)); // undo
        assert!(!may_switch_input(LSHIFT, false, true, false, false)); // still held
        assert!(!may_switch_input(0x41, true, true, false, true));
    }
}

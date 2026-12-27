//! The picture of the window in front, kept for the minimize effect and taken
//! again every few seconds. Handing it to the graphics card holds the UI for
//! ~7 ms, so that is done only when something in it changed.

type Rect = (i32, i32, i32, i32);

/// What was handed over: the window, where it was, and its pixels' fingerprint.
pub type Mark = (isize, Rect, u64);

/// Hand an unchanged picture over anyway after this many skips (~1 minute): a
/// graphics driver restart empties the old one without telling.
pub const MOST_SKIPS: u32 = 14;

/// A number that changes when any pixel does.
pub fn fingerprint(pixels: &[u8]) -> u64 {
    let mix = |h: u64, v: u64| (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    let (words, rest) = pixels.as_chunks::<8>();
    let mut h = mix(0, pixels.len() as u64);
    for w in words {
        h = mix(h, u64::from_le_bytes(*w));
    }
    for b in rest {
        h = mix(h, *b as u64);
    }
    h
}

/// The new picture is the one already there: nothing to hand over.
pub fn can_keep(shown: Option<Mark>, new: Mark, skips: u32) -> bool {
    skips < MOST_SKIPS && shown == Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Rect = (0, 52, 800, 600);

    #[test]
    fn a_still_window_is_not_handed_over_again() {
        let mark = (7, AT, fingerprint(&[9; 4000]));
        assert!(can_keep(Some(mark), mark, 0));
        assert!(!can_keep(None, mark, 0), "nothing kept yet");
    }

    #[test]
    fn typing_moving_or_another_window_gives_a_fresh_picture() {
        let mut pixels = vec![9u8; 4003];
        let mark = (7, AT, fingerprint(&pixels));
        for at in [0, 1999, 4002] {
            pixels[at] ^= 1;
            assert!(!can_keep(Some(mark), (7, AT, fingerprint(&pixels)), 0));
            pixels[at] ^= 1;
        }
        assert!(!can_keep(Some(mark), (7, (5, 52, 800, 600), mark.2), 0));
        assert!(!can_keep(Some(mark), (8, AT, mark.2), 0));
    }

    #[test]
    fn a_driver_restart_is_repaired_within_a_minute() {
        let mark = (7, AT, 1);
        assert!(!can_keep(Some(mark), mark, MOST_SKIPS));
        assert!((MOST_SKIPS + 1) * 4 <= 60);
    }
}

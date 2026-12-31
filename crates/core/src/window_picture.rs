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

/// Graphics memory the pictures of minimized and closed windows may take:
/// about four large windows.
pub const PICTURES_BYTES: u64 = 56 * 1024 * 1024;

/// How many of the oldest pictures to let go. `sizes` is oldest first; the
/// newest always stays.
pub fn too_many(sizes: &[(i32, i32)]) -> usize {
    let mut total = 0u64;
    for (kept, (w, h)) in sizes.iter().rev().enumerate() {
        total += (*w).max(0) as u64 * (*h).max(0) as u64 * 4;
        if total > PICTURES_BYTES && kept > 0 {
            return sizes.len() - kept;
        }
    }
    0
}

/// A Dock minimize waits this long for a picture of the window as it is now;
/// an app that does not answer goes down with the one from before.
pub const FRESH_MS: u32 = 120;

/// The picture lies over the window this long before the window itself goes
/// down: two frames, so it is really on screen by then. Folding first and
/// drawing after left the bare wallpaper for a moment.
pub const COVER_MS: u32 = 34;

/// What the fold of a window (Windows says it went down) still needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// Its picture is already on its way to the Dock.
    Playing,
    /// Folded from elsewhere (its own button): start now.
    Start,
}

pub fn fold(covered: isize, folded: isize) -> Fold {
    if covered != 0 && covered == folded {
        Fold::Playing
    } else {
        Fold::Start
    }
}

/// How long the picture stays over the place of a window that is being opened
/// again, when the app takes its time to show it.
pub const REOPEN_HOLD_MS: u32 = 1_500;

/// The X of Zalo and Discord only hides their window. A Dock click on the app
/// then brings that same window: it can grow out of the icon.
pub fn reopens(picture_app: &str, clicked: &str, exists: bool, visible: bool) -> bool {
    exists && !visible && !picture_app.is_empty() && picture_app.eq_ignore_ascii_case(clicked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zalo_folded_from_the_dock_never_shows_the_wallpaper_first() {
        // The picture covers the window before it folds, and plays only once.
        assert_eq!(fold(7, 7), Fold::Playing);
        assert_eq!(fold(0, 7), Fold::Start);
        assert_eq!(fold(7, 8), Fold::Start);
        // At least two frames at 60 Hz, too short to feel.
        assert!((33..=50).contains(&COVER_MS));
    }

    #[test]
    fn a_third_minimized_window_does_not_cost_the_first_its_opening() {
        let window = (2439, 1244);
        assert_eq!(too_many(&[window; 3]), 0);
        assert_eq!(too_many(&[window; 4]), 0);
        assert_eq!(too_many(&[window; 6]), 2);
        // However large, the last one minimized can always come back.
        assert_eq!(too_many(&[(8000, 8000)]), 0);
        assert_eq!(too_many(&[(8000, 8000), (8000, 8000)]), 1);
        assert_eq!(too_many(&[]), 0);
    }

    #[test]
    fn zalo_closed_with_x_grows_out_of_the_dock_again() {
        let zalo = r"C:\Programs\Zalo\Zalo.exe";
        assert!(reopens(zalo, r"c:\programs\zalo\zalo.exe", true, false));
        // Another app, a window that is really gone, one already on screen.
        assert!(!reopens(zalo, r"C:\Discord.exe", true, false));
        assert!(!reopens(zalo, zalo, false, false));
        assert!(!reopens(zalo, zalo, true, true));
        assert!(!reopens("", "", true, false));
    }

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

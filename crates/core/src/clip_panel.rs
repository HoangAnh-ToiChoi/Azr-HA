//! Compact clipboard-history panel (Win+V): size, first position and keeping a
//! dragged panel on screen. Pure maths, rectangles are `(left, top, right, bottom)` px
//! (same layout as `winrect::Rect`).

pub type Rect = (i32, i32, i32, i32);

fn shift(r: Rect, d: (i32, i32)) -> Rect {
    (r.0 + d.0, r.1 + d.1, r.2 + d.0, r.3 + d.1)
}

/// Panel size in dp: small enough to park beside another window.
pub const WIDTH_DP: f32 = 360.0;
pub const HEIGHT_DP: f32 = 460.0;
/// Header (title row) height in dp; the full Quick Search header is 54.
pub const HEADER_DP: f32 = 46.0;
/// Gap kept from the work-area edge and under the menu bar, in px.
pub const EDGE_GAP: i32 = 12;

pub fn clip_panel_size(dpi: f32) -> (i32, i32) {
    (
        (WIDTH_DP * dpi).round() as i32,
        (HEIGHT_DP * dpi).round() as i32,
    )
}

pub fn header_height(dpi: f32) -> i32 {
    (HEADER_DP * dpi).round() as i32
}

/// Moves `r` the least needed to lie fully inside `work`; never resizes.
/// A panel bigger than the work area is aligned to its top-left corner.
pub fn clamp_to_work(r: Rect, work: Rect) -> Rect {
    let axis = |lo: i32, hi: i32, wlo: i32, whi: i32| {
        if hi - lo >= whi - wlo || lo < wlo {
            wlo - lo
        } else if hi > whi {
            whi - hi
        } else {
            0
        }
    };
    shift(
        r,
        (
            axis(r.0, r.2, work.0, work.2),
            axis(r.1, r.3, work.1, work.3),
        ),
    )
}

/// First open: top-right of `screen`, `bar_h` px (menu bar not already
/// excluded from `screen`) plus a small gap below its top edge.
pub fn first_position(screen: Rect, bar_h: i32, size: (i32, i32)) -> Rect {
    let left = screen.2 - EDGE_GAP - size.0;
    let top = screen.1 + bar_h + EDGE_GAP;
    clamp_to_work((left, top, left + size.0, top + size.1), screen)
}

/// Where to open: the last dragged top-left kept inside `work_of_last` (the
/// work area of the monitor it was dropped on), else the first-open spot on
/// `first_screen`.
pub fn reopen_rect(
    last: Option<(i32, i32)>,
    size: (i32, i32),
    work_of_last: Rect,
    first_screen: Rect,
    bar_h: i32,
) -> Rect {
    match last {
        Some((x, y)) => clamp_to_work((x, y, x + size.0, y + size.1), work_of_last),
        None => first_position(first_screen, bar_h, size),
    }
}

/// Up to `max_lines` non-blank lines of `text` (trimmed), each cut to `max_chars` characters
/// with a trailing "…" when cut. Used for the multi-line preview of a clipboard row.
pub fn preview_lines(text: &str, max_lines: usize, max_chars: usize) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_lines)
        .map(|l| {
            if l.chars().count() <= max_chars {
                l.to_string()
            } else {
                let cut: String = l.chars().take(max_chars.saturating_sub(1)).collect();
                format!("{}…", cut.trim_end())
            }
        })
        .collect()
}

/// Size of a thumbnail whose long side is at most `max`, same aspect ratio, never enlarged,
/// never below 1 px.
pub fn thumb_size(w: u32, h: u32, max: u32) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    let long = w.max(h);
    if long <= max {
        return (w, h);
    }
    let k = |v: u32| ((v as u64 * max as u64 / long as u64) as u32).max(1);
    (k(w), k(h))
}

/// Keep a Windows-like recent image list while storing only thumbnails in RAM.
pub const IMAGE_HISTORY_MAX: usize = 25;
pub const IMAGE_HISTORY_BYTES: usize = 8 * 1024 * 1024;

/// Which stored images to drop (indexes into `entry_bytes`, which lists each entry's memory
/// oldest first) so that adding one more image of `new_bytes` keeps at most `max_entries`
/// images and `max_total` bytes. Oldest go first.
pub fn image_budget(
    entry_bytes: &[usize],
    new_bytes: usize,
    max_entries: usize,
    max_total: usize,
) -> Vec<usize> {
    let all: Vec<usize> = (0..entry_bytes.len()).collect();
    let mut gone = crate::cache::evict_oldest(&all, max_entries.saturating_sub(1));
    let mut total = new_bytes + entry_bytes[gone.len()..].iter().sum::<usize>();
    while total > max_total && gone.len() < entry_bytes.len() {
        total -= entry_bytes[gone.len()];
        gone.push(gone.len());
    }
    gone
}

/// Row height in dp: 1 to 3 lines of text plus the meta line; an image row has its own height.
pub fn row_height_dp(lines: usize, is_image: bool) -> f32 {
    if is_image {
        92.0
    } else {
        38.0 + 20.0 * lines.clamp(1, 3) as f32
    }
}

/// Room kept free at the right of a row for its buttons, in dp. Only the row
/// under the pointer has a second one, which deletes it.
pub fn buttons_room_dp(pointed: bool) -> f32 {
    if pointed {
        96.0
    } else {
        64.0
    }
}

/// Whether a click at `x` in a row still belongs to the delete button just
/// pressed: the rows moved, and pasting is not what a second press meant.
/// `w`: the panel's width, both in dp.
pub fn is_repeat_delete(just_deleted: bool, x: f32, w: f32) -> bool {
    just_deleted && (w - 84.0..=w - 50.0).contains(&x)
}

/// The row to select once row `gone` was deleted and `left` rows remain: the
/// next one moves up under the pointer, so several can go one after another.
pub fn select_after_delete(gone: usize, left: usize) -> usize {
    gone.min(left.saturating_sub(1))
}

/// What the × in the panel header does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XAction {
    ClearAll,
    Close,
}

/// × deletes the whole history (`stored`: texts and pictures kept); once there
/// is nothing left to delete it closes the panel.
pub fn x_action(stored: usize) -> XAction {
    if stored > 0 {
        XAction::ClearAll
    } else {
        XAction::Close
    }
}

/// Like macOS notifications: under the pointer the × grows into "Clear All",
/// so nobody deletes everything thinking it only closes the panel.
pub fn x_shows_label(hover: bool, stored: usize) -> bool {
    hover && x_action(stored) == XAction::ClearAll
}

/// What to do next after a click on a clipboard row, asked every few ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteStep {
    Wait,
    /// Windows ignored the first request: ask harder for the window, once.
    Push,
    Send,
    GiveUp,
}

/// Azr reads every new clipboard content itself; let it start before others read.
pub const PASTE_SETTLE_MS: u64 = 30;
pub const PASTE_PUSH_MS: u64 = 200;
pub const PASTE_GIVE_UP_MS: u64 = 1000;

/// `front`: the window the user was typing in is in front again (Windows does
/// that a moment after it is asked). `ready`: nobody holds the clipboard and no
/// modifier key is down. Never sends to any other window.
pub fn paste_step(ms: u64, front: bool, ready: bool, pushed: bool) -> PasteStep {
    if ms >= PASTE_GIVE_UP_MS {
        PasteStep::GiveUp
    } else if front && ready && ms >= PASTE_SETTLE_MS {
        PasteStep::Send
    } else if !front && !pushed && ms >= PASTE_PUSH_MS {
        PasteStep::Push
    } else {
        PasteStep::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_x_button_clears_everything_the_user_copied() {
        assert_eq!(x_action(1), XAction::ClearAll);
        assert_eq!(x_action(25), XAction::ClearAll);
    }

    #[test]
    fn deleting_one_copied_row_selects_the_next_one() {
        assert_eq!(select_after_delete(1, 4), 1);
        assert_eq!(select_after_delete(4, 4), 3, "the last row was deleted");
        assert_eq!(select_after_delete(0, 0), 0, "nothing left");
    }

    #[test]
    fn pressing_delete_twice_never_pastes_the_row_that_moved_there() {
        assert!(is_repeat_delete(true, 360.0 - 67.0, 360.0));
        assert!(!is_repeat_delete(true, 100.0, 360.0), "a click on the text");
        assert!(!is_repeat_delete(false, 360.0 - 67.0, 360.0));
    }

    #[test]
    fn only_the_row_under_the_pointer_gives_up_room_for_its_delete_button() {
        assert_eq!(buttons_room_dp(false), 64.0);
        assert!(buttons_room_dp(true) > buttons_room_dp(false));
    }

    #[test]
    fn the_x_button_closes_a_panel_that_is_already_empty() {
        assert_eq!(x_action(0), XAction::Close);
    }

    #[test]
    fn pointing_at_the_x_says_what_it_will_delete() {
        assert!(x_shows_label(true, 3));
        assert!(!x_shows_label(false, 3));
        assert!(!x_shows_label(true, 0), "nothing to delete, plain x");
    }

    #[test]
    fn a_click_still_pastes_when_the_window_comes_back_a_moment_later() {
        assert_eq!(paste_step(0, false, true, false), PasteStep::Wait);
        assert_eq!(paste_step(40, false, true, false), PasteStep::Wait);
        assert_eq!(paste_step(50, true, true, false), PasteStep::Send);
    }

    #[test]
    fn a_paste_waits_for_a_busy_clipboard_and_held_keys() {
        assert_eq!(paste_step(0, true, true, false), PasteStep::Wait);
        assert_eq!(paste_step(300, true, false, false), PasteStep::Wait);
        assert_eq!(paste_step(310, true, true, false), PasteStep::Send);
    }

    #[test]
    fn a_window_that_never_returns_is_asked_once_more_and_gets_no_paste() {
        assert_eq!(paste_step(200, false, true, false), PasteStep::Push);
        assert_eq!(paste_step(210, false, true, true), PasteStep::Wait);
        assert_eq!(paste_step(1000, false, true, true), PasteStep::GiveUp);
        assert_eq!(paste_step(1000, true, false, true), PasteStep::GiveUp);
    }

    #[test]
    fn long_text_preview_shows_three_lines() {
        let t = "one\ntwo\nthree\nfour\nfive";
        assert_eq!(preview_lines(t, 3, 80), vec!["one", "two", "three"]);
        let long = "x".repeat(200);
        let p = preview_lines(&long, 3, 50);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].chars().count(), 50);
        assert!(p[0].ends_with('…'));
        assert!(preview_lines("", 3, 50).is_empty());
        assert_eq!(preview_lines("  a  \r\nb", 3, 50), vec!["a", "b"]);
        assert_eq!(preview_lines("ab", 0, 50), Vec::<String>::new());
    }

    #[test]
    fn blank_lines_are_skipped_in_preview() {
        assert_eq!(preview_lines("\n\n a \n  \n\nb\n", 3, 50), vec!["a", "b"]);
        assert!(preview_lines("\n \n\t\n", 3, 50).is_empty());
        assert!(row_height_dp(1, false) < row_height_dp(3, false));
        assert_eq!(
            row_height_dp(0, false),
            row_height_dp(1, false),
            "min 1 line"
        );
        assert_eq!(
            row_height_dp(9, false),
            row_height_dp(3, false),
            "max 3 lines"
        );
        assert!(row_height_dp(1, true) > row_height_dp(1, false));
    }

    #[test]
    fn image_thumbnail_keeps_aspect_and_fits() {
        assert_eq!(thumb_size(1920, 1080, 320), (320, 180));
        assert_eq!(thumb_size(1080, 1920, 320), (180, 320));
        assert_eq!(
            thumb_size(100, 50, 320),
            (100, 50),
            "small images are not enlarged"
        );
        assert_eq!(thumb_size(10000, 10, 320), (320, 1), "never below 1 px");
        assert_eq!(thumb_size(0, 5, 320), (1, 5), "zero side does not panic");
        let (w, h) = thumb_size(3001, 1999, 320);
        assert!(w <= 320 && h <= 320 && w.max(h) == 320);
    }

    #[test]
    fn image_history_never_exceeds_budget() {
        let (max_n, max_b) = (12, 48_000);
        let mut have: Vec<usize> = Vec::new();
        for i in 0..200usize {
            let new = 1_000 + (i * 7919) % 15_000;
            let gone = image_budget(&have, new, max_n, max_b);
            for &g in gone.iter().rev() {
                have.remove(g);
            }
            have.push(new);
            assert!(have.len() <= max_n);
            assert!(have.iter().sum::<usize>() <= max_b);
        }
        assert!(image_budget(&[], 10, 12, 100).is_empty());
        // An image larger than the whole budget empties the history instead of looping.
        assert_eq!(image_budget(&[5, 5], 500, 12, 100), vec![0, 1]);
    }

    #[test]
    fn clipboard_thumbnail_history_stays_under_8_mb() {
        // Full-resolution originals live on disk; only 320px thumbnails count against RAM.
        let shot = 320 * 180 * 4;
        let mut have: Vec<usize> = Vec::new();
        for _ in 0..100 {
            let gone = image_budget(&have, shot, IMAGE_HISTORY_MAX, IMAGE_HISTORY_BYTES);
            for &g in gone.iter().rev() {
                have.remove(g);
            }
            have.push(shot);
            assert!(have.iter().sum::<usize>() <= IMAGE_HISTORY_BYTES);
        }
        assert_eq!(
            have.len(),
            IMAGE_HISTORY_MAX,
            "thumbnails fit the RAM budget; originals are stored separately"
        );
    }

    #[test]
    fn oldest_images_are_evicted_first() {
        // 3 slots: adding a 4th drops index 0 only.
        assert_eq!(image_budget(&[10, 10, 10], 10, 3, 1_000), vec![0]);
        // Byte limit: 60 + 30 + 30 = 120 held, +50 over 100 -> drop oldest two (60, 30).
        assert_eq!(image_budget(&[60, 30, 30], 50, 12, 100), vec![0, 1]);
        assert!(image_budget(&[10, 10], 10, 3, 1_000).is_empty());
    }

    const SCREEN: Rect = (0, 0, 1920, 1040);

    #[test]
    fn clipboard_panel_is_compact() {
        assert_eq!(clip_panel_size(1.0), (360, 460));
        assert_eq!(clip_panel_size(1.5), (540, 690));
        assert!(clip_panel_size(1.0).0 < 620, "narrower than Quick Search");
        assert!(header_height(1.0) < 54);
    }

    #[test]
    fn dragged_panel_reopens_where_it_was_left() {
        let r = reopen_rect(Some((1500, 300)), (360, 460), SCREEN, SCREEN, 0);
        assert_eq!(r, (1500, 300, 1860, 760));
        // Dropped on a second monitor to the right: stays on that monitor.
        let second = (1920, 0, 3840, 1040);
        let r = reopen_rect(Some((2500, 100)), (360, 460), second, SCREEN, 0);
        assert_eq!(r, (2500, 100, 2860, 560));
    }

    #[test]
    fn panel_dragged_off_screen_is_pulled_back() {
        assert_eq!(
            clamp_to_work((-500, -80, -140, 380), SCREEN),
            (0, 0, 360, 460)
        );
        assert_eq!(
            clamp_to_work((1800, 900, 2160, 1360), SCREEN),
            (1560, 580, 1920, 1040)
        );
        // Taller than the work area: top-left wins, no oscillation.
        assert_eq!(clamp_to_work((50, 50, 410, 650), (0, 0, 800, 500)).1, 0);
        // Monitor with a negative origin.
        assert_eq!(
            clamp_to_work((-3000, 10, -2640, 470), (-1920, 0, 0, 1080)),
            (-1920, 10, -1560, 470)
        );
    }

    #[test]
    fn first_open_sits_under_the_menu_bar_on_the_right() {
        let r = first_position(SCREEN, 32, (360, 460));
        assert_eq!(r.2, 1920 - EDGE_GAP);
        assert_eq!(r.0, r.2 - 360);
        assert_eq!(r.1, 32 + EDGE_GAP);
        assert_eq!(r.3 - r.1, 460);
        assert_eq!(reopen_rect(None, (360, 460), SCREEN, SCREEN, 32), r);
    }
}

//! Where a parked (hidden but still painting) window sits. Windows parked on the
//! same corner pixel make the lower ones stop painting, so each parked window
//! gets its own step of a staircase and keeps one pixel nobody covers.

use crate::winrect::Rect;

const MIN_SIZE: (i32, i32) = (200, 120);
/// Tallest menu bar the staircase is ever built for (and recognised at).
pub const MAX_BAR: i32 = 60;
/// Lowest a step's bottom edge may be (the old single spot).
const FLOOR: i32 = 4;
/// Distance between two steps on both axes.
const STRIDE: i32 = 4;
/// How far a (grown/shifted) window may be from a corner and still own it.
const TOL: i32 = 2;

/// Number of steps under a menu bar of `bar_h` px (0 = no bar: just one).
pub fn steps(bar_h: i32) -> usize {
    ((bar_h.clamp(FLOOR, MAX_BAR) - FLOOR) / STRIDE + 1) as usize
}

/// (right, bottom) edge of the window parked on step `k`; every bottom stays
/// at or above the floor and at or under the bar.
fn corner(k: usize, bar_h: i32) -> (i32, i32) {
    let bar = bar_h.clamp(FLOOR, MAX_BAR);
    let k = k.min(steps(bar_h) - 1) as i32;
    (4 + STRIDE * k, bar - STRIDE * k)
}

/// Rect of a window of `size` parked on step `k` (never smaller than 200x120).
pub fn spot(k: usize, size: (i32, i32), bar_h: i32) -> Rect {
    let (w, h) = (size.0.max(MIN_SIZE.0), size.1.max(MIN_SIZE.1));
    let (right, bottom) = corner(k, bar_h);
    (right - w, bottom - h, right, bottom)
}

/// True when `r` sits at a staircase corner (any bar height up to the max,
/// 1 px slack) or on the old 4x4 spot (2 px slack), and reaches far enough
/// left/up that no ordinary window could be there.
pub fn is_parked(r: Rect) -> bool {
    if !(r.0 < -100 && r.1 < -50) {
        return false;
    }
    let old = (r.2 - 4).abs() <= TOL && (r.3 - 4).abs() <= TOL;
    let k = (r.2 - 4 + 1).div_euclid(STRIDE);
    let near_step = (r.2 - (4 + STRIDE * k)).abs() <= 1;
    let stair = near_step && r.2 >= 3 && r.3 >= FLOOR - 1 && r.3 + STRIDE * k <= MAX_BAR + 1;
    old || stair
}

/// Lowest step not owned by any of the already parked rects; step 0 when all
/// are used. A rect owns the step whose corner is nearest to its right/bottom
/// edge (within the slack), so a window that grew still counts once.
pub fn lowest_free_step(parked: &[Rect], bar_h: i32) -> usize {
    let n = steps(bar_h);
    let mut used = vec![false; n];
    for r in parked {
        // A step is taken when this rect covers its own last pixel: that
        // includes its own step (even if the window grew a little) and any
        // step of a different bar height it would hide.
        for (k, u) in used.iter_mut().enumerate() {
            let c = corner(k, bar_h);
            if r.2 >= c.0 - 1 && r.3 >= c.1 - 1 {
                *u = true;
            }
        }
    }
    used.iter().position(|u| !u).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_left_from_a_taller_menu_bar_does_not_cover_the_next_step() {
        // Parked at bar 52 step 2, then the bar shrinks to 26: the new step
        // must not be one whose own pixel that old window covers.
        let old = spot(2, (1200, 800), 52);
        let k = lowest_free_step(&[old], 26);
        let (cx, cy) = corner(k, 26);
        assert!(!(old.2 >= cx && old.3 >= cy), "step {k} would be covered");
    }

    const BAR: i32 = 26;

    fn inside(r: Rect, x: i32, y: i32) -> bool {
        x >= r.0 && x < r.2 && y >= r.1 && y < r.3
    }

    #[test]
    fn every_parked_window_keeps_a_pixel_of_its_own() {
        for k in 0..steps(BAR) {
            for j in (k + 1)..steps(BAR) {
                let (a, b) = (spot(k, (800, 600), BAR), spot(j, (1200, 700), BAR));
                assert!(!inside(b, a.2 - 1, a.3 - 1), "step {j} covers step {k}");
                assert!(!inside(a, b.2 - 1, b.3 - 1), "step {k} covers step {j}");
            }
        }
    }

    #[test]
    fn no_step_is_visible_below_a_26px_menu_bar() {
        assert_eq!(steps(26), 6);
        for k in 0..steps(26) {
            let r = spot(k, (800, 600), 26);
            assert!(r.3 <= 26, "step {k} bottom {} pokes below the bar", r.3);
            assert!(r.3 >= 4, "step {k} too high");
        }
    }

    #[test]
    fn steps_follow_the_menu_bar_height() {
        assert_eq!(steps(52), 13);
        assert_eq!(spot(0, (300, 200), 52).3, 52);
        assert_eq!(spot(12, (300, 200), 52).3, 4);
        assert_eq!(spot(0, (300, 200), 46).3, 46);
    }

    #[test]
    fn no_menu_bar_uses_the_old_corner() {
        assert_eq!(steps(0), 1);
        assert_eq!(spot(0, (800, 600), 0), (4 - 800, 4 - 600, 4, 4));
        assert_eq!(spot(5, (800, 600), 0), spot(0, (800, 600), 0));
    }

    #[test]
    fn every_step_is_recognised_as_parked() {
        for bar in [0, 26, 46, 52, 60] {
            for k in 0..steps(bar) {
                assert!(is_parked(spot(k, (800, 600), bar)), "bar {bar} step {k}");
                assert!(
                    is_parked(spot(k, (10, 10), bar)),
                    "tiny, bar {bar} step {k}"
                );
            }
        }
    }

    #[test]
    fn the_lowest_free_step_is_used() {
        assert_eq!(lowest_free_step(&[], BAR), 0);
        let used = [spot(0, (800, 600), BAR), spot(2, (300, 300), BAR)];
        assert_eq!(lowest_free_step(&used, BAR), 1);
        let n = steps(BAR);
        let all_but_last: Vec<Rect> = (0..n - 1).map(|k| spot(k, (400, 300), BAR)).collect();
        assert_eq!(lowest_free_step(&all_but_last, BAR), n - 1);
    }

    #[test]
    fn a_window_that_grew_still_owns_its_step_once() {
        let mut grown = spot(0, (800, 600), BAR);
        grown.2 += 1;
        grown.3 -= 1;
        assert_eq!(lowest_free_step(&[grown], BAR), 1);
    }

    #[test]
    fn old_parked_spot_is_still_recognised() {
        let old = (4 - 800, 4 - 600, 4, 4);
        assert!(is_parked(old));
        assert_eq!(
            lowest_free_step(&[old], BAR),
            0,
            "old spot uses no step under a bar"
        );
    }

    #[test]
    fn more_parked_windows_than_steps_fall_back_to_step_zero() {
        let all: Vec<Rect> = (0..steps(BAR)).map(|k| spot(k, (400, 300), BAR)).collect();
        assert_eq!(lowest_free_step(&all, BAR), 0);
    }

    #[test]
    fn tiny_windows_are_parked_at_the_minimum_size() {
        let r = spot(3, (50, 20), BAR);
        assert_eq!((r.2 - r.0, r.3 - r.1), (200, 120));
        assert_eq!(spot(3, (-5, -5), BAR), r, "negative size acts like tiny");
    }

    #[test]
    fn on_screen_and_half_hidden_windows_are_not_parked() {
        assert!(!is_parked((100, 100, 900, 700)));
        assert!(!is_parked((-500, -400, 100, 10)), "right beyond the steps");
        assert!(!is_parked((-500, -400, 0, 10)), "right edge at 0");
        assert!(!is_parked((-50, -400, 20, 20)), "left not far enough");
        assert!(!is_parked((-500, -20, 20, 20)), "top not far enough");
    }

    #[test]
    fn a_window_touching_the_primary_from_a_left_monitor_is_not_parked() {
        // Right edge 40 would be step 9, whose bottom can only be <= 24.
        assert!(!is_parked((-1900, -300, 40, 40)));
        assert!(!is_parked((-1900, -300, 20, 56)));
        assert!(!is_parked((-1900, -300, 4, 700)));
    }

    #[test]
    fn a_step_beyond_the_last_is_clamped() {
        assert_eq!(
            spot(99, (300, 200), BAR),
            spot(steps(BAR) - 1, (300, 200), BAR)
        );
    }
}

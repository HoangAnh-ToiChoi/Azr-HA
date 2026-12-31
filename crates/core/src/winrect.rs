//! Window rectangle maths (pure). Owned by task A: workspace/screen coordinates,
//! keeping a title bar reachable.
//!
//! Rectangles are `(left, top, right, bottom)` in pixels, the same layout as
//! Win32 `RECT` and `platform::wins::park::Parked::rect`.

pub type Rect = (i32, i32, i32, i32);

/// Height from a window's top edge that must stay inside the work area so the
/// title bar can still be grabbed.
pub const TITLE_BAR: i32 = 48;
/// Horizontal part of a window that must stay inside the work area.
pub const GRAB_WIDTH: i32 = 120;
/// Invisible DWM border tolerated above the work area.
pub const BORDER_SLACK: i32 = 10;

/// How far workspace coordinates are shifted from screen coordinates on a
/// monitor: the space appbars take at its top/left.
pub fn workspace_offset(work: Rect, monitor: Rect) -> (i32, i32) {
    (work.0 - monitor.0, work.1 - monitor.1)
}

/// Workspace -> screen with a known offset (see [`workspace_offset`]).
pub fn shift(r: Rect, d: (i32, i32)) -> Rect {
    (r.0 + d.0, r.1 + d.1, r.2 + d.0, r.3 + d.1)
}

/// Screen -> workspace with a known offset; exact inverse of [`shift`].
pub fn unshift(r: Rect, d: (i32, i32)) -> Rect {
    (r.0 - d.0, r.1 - d.1, r.2 - d.0, r.3 - d.1)
}

/// `WINDOWPLACEMENT.rcNormalPosition` is in workspace coordinates: screen
/// coordinates shifted by the space appbars take at the top/left of the
/// window's monitor (a 32px menu bar makes workspace y 0 = screen y 32).
pub fn workspace_to_screen(r: Rect, work: Rect, monitor: Rect) -> Rect {
    shift(r, workspace_offset(work, monitor))
}

/// Inverse of [`workspace_to_screen`], for `SetWindowPlacement`.
pub fn screen_to_workspace(r: Rect, work: Rect, monitor: Rect) -> Rect {
    unshift(r, workspace_offset(work, monitor))
}

/// A window of `size` centred in `work`, shrunk to fit it (a window brought
/// back from off screen with no saved place). Never zero or negative.
pub fn centered_in(size: (i32, i32), work: Rect) -> Rect {
    let (ww, wh) = ((work.2 - work.0).max(1), (work.3 - work.1).max(1));
    let (w, h) = (size.0.clamp(1, ww), size.1.clamp(1, wh));
    let (x, y) = (work.0 + (ww - w) / 2, work.1 + (wh - h) / 2);
    (x, y, x + w, y + h)
}

/// Moves a window just enough that a title strip (its top [`TITLE_BAR`] px,
/// at least [`GRAB_WIDTH`] px wide) lies inside the work area. Never resizes.
/// Up to [`BORDER_SLACK`] px above the work area is tolerated (DWM borders).
pub fn keep_title_bar_reachable(r: Rect, work: Rect) -> Rect {
    if work.2 <= work.0 || work.3 <= work.1 {
        return r;
    }
    let mut dx = 0;
    if r.2 < work.0 + GRAB_WIDTH {
        dx = work.0 + GRAB_WIDTH - r.2;
    } else if r.0 > work.2 - GRAB_WIDTH {
        dx = work.2 - GRAB_WIDTH - r.0;
    }
    let lowest = (work.3 - TITLE_BAR).max(work.1);
    let mut dy = 0;
    if r.1 < work.1 - BORDER_SLACK {
        dy = work.1 - r.1;
    } else if r.1 > lowest {
        dy = lowest - r.1;
    }
    shift(r, (dx, dy))
}

/// The title bar is above the screen and almost nothing else is left on it:
/// no user drags a window there. An app does it when it opens a new window a
/// little below-right of one Azr has parked.
pub fn thrown_above(r: Rect, area: Rect) -> bool {
    r.1 < area.1 - TITLE_BAR && !mostly_inside(r, area)
}

/// A window that shows up with only a strip of it on the screen, on any side.
/// An app that closed while Azr had it parked remembers the parking spot as its
/// own place and opens there again (Chrome, 28/12/2026). One wholly outside is
/// the app's own hiding.
pub fn opened_out_of_reach(r: Rect, screen: Rect) -> bool {
    let touches = r.2 > screen.0 && r.0 < screen.2 && r.3 > screen.1 && r.1 < screen.3;
    touches && !mostly_inside(r, screen)
}

/// A window in full screen, menu bar covered: pushed below the bar it would
/// lose its bottom. Browsers leave out the last pixel.
pub fn fills_screen(r: Rect, work: Rect) -> bool {
    r.0 <= work.0 && r.1 < work.1 && r.2 >= work.2 && r.3 >= work.3 - 1
}

/// Where a window comes back to: its saved place with the title bar in reach,
/// or the middle of the screen when that place was never a real one.
pub fn way_back(saved: Rect, work: Rect) -> Rect {
    let real_screen = work.2 > work.0 && work.3 > work.1;
    if real_screen && fills_screen(saved, work) {
        saved
    } else if real_screen && thrown_above(saved, work) {
        rescue_rect(saved, work)
    } else {
        keep_title_bar_reachable(saved, work)
    }
}

/// Start and end rectangles (screen coordinates) of the slide from a queue
/// card into the main screen. The slide starts exactly at the card and ends
/// exactly where the window will be put back: the work area when it was
/// maximized, otherwise [`way_back`] (the same rule `unpark` applies, so the
/// window does not jump after the slide).
pub fn slide_in_rects(card: Rect, saved: Rect, maximized: bool, work: Rect) -> (Rect, Rect) {
    let end = if maximized {
        work
    } else {
        way_back(saved, work)
    };
    (card, end)
}

/// Direction of one slide in a Stage swap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// Main screen -> queue card (an app leaving).
    Out,
    /// Queue card -> main screen (the chosen app arriving).
    In,
}

/// When one slide starts (after the swap begins) and how long it lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    pub delay_ms: u32,
    pub duration_ms: u32,
}

/// Timing of every slide of a swap, in the order of `legs`.
///
/// Together (default): all slides start now and last `base_ms`.
/// Sequential: leaving apps go first, the arriving one starts when they are
/// halfway shrunk. With both kinds present every slide lasts `base_ms` and the
/// arriving one waits `base_ms / 2`, so the whole swap is 1.5x the simultaneous
/// one; with only one kind nothing waits.
pub fn swap_schedule(legs: &[Leg], sequential: bool, base_ms: u32) -> Vec<Flight> {
    let both = legs.contains(&Leg::Out) && legs.contains(&Leg::In);
    if !sequential || !both {
        return legs
            .iter()
            .map(|_| Flight {
                delay_ms: 0,
                duration_ms: base_ms,
            })
            .collect();
    }
    let lead = base_ms / 2;
    legs.iter()
        .map(|l| Flight {
            delay_ms: if *l == Leg::In { lead } else { 0 },
            duration_ms: base_ms,
        })
        .collect()
}

/// How long the flying picture stays still over a leaving window before it
/// flies. Windows takes ~2 frames to take a minimized window off the screen
/// (67 ms in the 30 fps recording of 21/12): flying at once let the user see
/// the real window behind the shrinking picture for a moment.
pub const COVER_HOLD_MS: u32 = 70;

/// Delays every slide by `hold_ms` when one of them is an app leaving, so its
/// picture covers the window until Windows has hidden it.
pub fn hold_over_leaving(legs: &[Leg], flights: Vec<Flight>, hold_ms: u32) -> Vec<Flight> {
    if !legs.contains(&Leg::Out) {
        return flights;
    }
    flights
        .into_iter()
        .map(|f| Flight {
            delay_ms: f.delay_ms + hold_ms,
            ..f
        })
        .collect()
}

/// The picture of the leaving app lies still over its window this long: the
/// window takes that much to get away (measured: up to 0.12 s for Discord),
/// and a picture gone before it showed the app twice.
pub const QUICK_HOLD_MS: u32 = 120;

/// Clicked in the Dock, an app grows out of its icon while the one on screen
/// makes room: that one leaves first and about twice as fast as in a swap.
pub fn quick_leave_ms(swap_ms: u32) -> u32 {
    swap_ms / 2
}

/// When the new window starts growing: the old one is two thirds gone, so
/// the two never lie over each other and the screen is not left empty either.
pub fn room_lead_ms(swap_ms: u32) -> u32 {
    match quick_leave_ms(swap_ms) {
        0 => 0,
        leave => QUICK_HOLD_MS + leave * 2 / 3,
    }
}

/// Time until the last slide of a swap has landed.
pub fn swap_total_ms(flights: &[Flight]) -> u32 {
    flights
        .iter()
        .map(|f| f.delay_ms + f.duration_ms)
        .max()
        .unwrap_or(0)
}

/// Where the slide of a window the user just minimized into the queue starts:
/// where it was last on screen (the work area when it was maximized). It ends
/// at its queue card.
pub fn minimize_slide_start(last: Rect, maximized: bool, work: Rect) -> Rect {
    if maximized {
        work
    } else {
        last
    }
}

/// A game ran at a smaller display mode (LoL at 1680x1050 on a 2560x1440
/// screen): Windows squeezed every window into it and left them small and
/// pushed to the top-left. Back at the real size, the windows to put back:
/// those still open whose place differs from the one remembered at the real
/// size. Windows the user moved since (not squeezed: still fit the small
/// screen is not a test we can trust) are the caller's to skip by not
/// remembering them while the game ran.
/// `small` is the game's screen size: only windows that still sit inside it
/// were squeezed; one that is bigger or elsewhere (Stage brought it back, the
/// user moved it) is left where it is.
pub fn squeezed_back(
    saved: &[(isize, Rect)],
    now: &[(isize, Rect)],
    small: (i32, i32),
) -> Vec<(isize, Rect)> {
    // Room for the invisible resize border Windows adds around a window.
    const BORDER: i32 = 16;
    let inside_small = |r: &Rect| {
        r.0 >= -BORDER && r.1 >= -BORDER && r.2 <= small.0 + BORDER && r.3 <= small.1 + BORDER
    };
    // Stage gives a window its place back while the game's mode is on: it keeps
    // its corner and Windows cuts it to that screen and both borders (Chrome,
    // 2391 wide, came out 1708 wide on LoL's 1680 and stayed so).
    let cut_in_place = |now: &Rect, home: &Rect| {
        let size = |r: &Rect| (r.2 - r.0, r.3 - r.1);
        let (n, h) = (size(now), size(home));
        (now.0, now.1) == (home.0, home.1)
            && n.0 <= small.0 + 2 * BORDER
            && n.1 <= small.1 + 2 * BORDER
            && (n.0 < h.0 || n.1 < h.1)
    };
    now.iter()
        .filter_map(|(hwnd, current)| {
            let (_, home) = saved.iter().find(|(h, _)| h == hwnd)?;
            (home != current && (inside_small(current) || cut_in_place(current, home)))
                .then_some((*hwnd, *home))
        })
        .collect()
}

/// Width that must stay on screen for a window to count as "inside".
pub const OFFSCREEN_MIN_VISIBLE: i32 = 300;

fn visible_width(r: Rect, screen: Rect) -> i32 {
    (r.2.min(screen.2) - r.0.max(screen.0)).max(0)
}

pub fn mostly_inside(r: Rect, screen: Rect) -> bool {
    let need = OFFSCREEN_MIN_VISIBLE.min((r.2 - r.0).max(1));
    visible_width(r, screen) >= need
}

/// A window that was inside the virtual screen and now has less than
/// [`OFFSCREEN_MIN_VISIBLE`] px of its width in it (diagnostic: who pushes
/// windows off the edge). Reported once per transition.
pub fn pushed_off_screen(before: Rect, after: Rect, screen: Rect) -> bool {
    mostly_inside(before, screen) && !mostly_inside(after, screen)
}

/// A user move-size (drag, Alt+Space, Win+Shift+Arrow) ended this recently:
/// the window is where the user wanted it.
pub const USER_MOVE_GRACE_MS: u64 = 2000;
/// A window must stay off-screen this many polls (~1 s each) before rescue.
pub const RESCUE_POLLS: u32 = 2;

/// Whether a window that was pushed off the screen edge should be moved
/// back: only when nobody is dragging it, the user did not move it on
/// purpose (`ms_since_user_move`: `None` = never, `Some(0)` = in progress),
/// Azr does not own its position (parked or minimized), no game is running
/// and it stayed off-screen for [`RESCUE_POLLS`] polls.
#[allow(clippy::too_many_arguments)]
pub fn should_rescue_offscreen(
    pushed: bool,
    mouse_down: bool,
    parked: bool,
    minimized: bool,
    game: bool,
    ms_since_user_move: Option<u64>,
    polls_off: u32,
) -> bool {
    let user_moved = ms_since_user_move.is_some_and(|ms| ms < USER_MOVE_GRACE_MS);
    pushed
        && !mouse_down
        && !parked
        && !minimized
        && !game
        && !user_moved
        && polls_off >= RESCUE_POLLS
}

/// Only normal captioned, restored, visible windows are rescued; slide-away
/// panels (tool / no-activate windows), caption-less windows, maximized and
/// cloaked windows are left alone.
pub fn rescuable_kind(
    tool: bool,
    noactivate: bool,
    captioned: bool,
    maximized: bool,
    cloaked: bool,
) -> bool {
    !tool && !noactivate && captioned && !maximized && !cloaked
}

/// Where a rescued window goes: same size, centred in `work` (the work area
/// of the monitor nearest to it), shrunk only if it is bigger than `work`.
pub fn rescue_rect(r: Rect, work: Rect) -> Rect {
    centered_in((r.2 - r.0, r.3 - r.1), work)
}

/// After Azr puts a parked window back, the size it actually took. An app that
/// crossed screens with a different scale (175 % laptop, 100 % spacedesk)
/// rescales itself on the way back: then the saved size must be set again.
/// 1 px of slack for rounding.
pub fn size_needs_setting_again(wanted: Rect, actual: Rect) -> bool {
    let w = ((wanted.2 - wanted.0) - (actual.2 - actual.0)).abs();
    let h = ((wanted.3 - wanted.1) - (actual.3 - actual.1)).abs();
    w > 1 || h > 1
}

#[cfg(test)]
mod tests {

    #[test]
    fn discord_is_off_before_zalo_grows_out_of_the_dock() {
        let (leave, lead) = (quick_leave_ms(460), room_lead_ms(460));
        assert!(leave * 3 < 460 * 2, "clearly faster than a swap");
        // Zalo starts while the last of Discord slides into the row.
        assert!(lead > QUICK_HOLD_MS + leave / 2 && lead < QUICK_HOLD_MS + leave);
        // The whole wait before Zalo moves stays under what feels late.
        assert!(lead <= 280);
        // Animations off.
        assert_eq!((quick_leave_ms(0), room_lead_ms(0)), (0, 0));
    }

    #[test]
    fn windows_squeezed_by_a_game_go_back_to_their_place() {
        let saved = [(1, (100, 100, 1900, 1300)), (2, (0, 0, 800, 600))];
        let now = [
            (1, (0, 0, 1680, 1010)),
            (2, (0, 0, 800, 600)),
            (3, (5, 5, 50, 50)),
        ];
        assert_eq!(
            squeezed_back(&saved, &now, (1680, 1050)),
            vec![(1, (100, 100, 1900, 1300))]
        );
    }

    #[test]
    fn chrome_cut_down_as_stage_hands_it_back_in_a_match_gets_its_size_again() {
        // Seen on 31/12/2026, LoL at 1680x1050 at 175 %.
        let home = (31, 52, 2422, 1450);
        let cut = (31, 52, 1739, 1130);
        assert_eq!(
            squeezed_back(&[(1, home)], &[(1, cut)], (1680, 1050)),
            vec![(1, home)]
        );
        // Put somewhere else by the user, or never cut: left alone.
        for now in [(300, 52, 2008, 1130), (31, 52, 2100, 1450), home] {
            assert!(squeezed_back(&[(1, home)], &[(1, now)], (1680, 1050)).is_empty());
        }
    }

    #[test]
    fn chrome_reopening_where_azr_had_parked_it_is_out_of_reach() {
        let screen = (0, 0, 2560, 1440);
        // Seen on 28/12/2026: 180 px left on the left edge.
        let chrome = (-2245, 52, 180, 1404);
        assert!(opened_out_of_reach(chrome, screen));
        // The parking spot itself, for apps that do not correct it.
        assert!(opened_out_of_reach((-2378, -1241, 5, 48), screen));
        assert!(opened_out_of_reach((2500, 100, 4000, 900), screen));
        assert!(!opened_out_of_reach((0, 52, 2425, 1404), screen));
        assert!(!opened_out_of_reach((-900, 52, 1525, 1404), screen));
        assert!(!opened_out_of_reach((10, 10, 210, 100), screen), "small");
        assert!(
            !opened_out_of_reach((-9000, 0, -8000, 700), screen),
            "hidden"
        );
        // Straddling a second screen on the left is a normal place.
        assert!(!opened_out_of_reach(chrome, (-1920, 0, 2560, 1440)));
    }

    #[test]
    fn claude_brought_back_by_stage_after_a_match_stays_on_screen() {
        // Saved while Stage had Claude parked off to the side; after the match
        // Stage put it back full size. It must not be pulled to the parked spot.
        let saved = [(7, (2556, 200, 4917, 1495))];
        let now = [(7, (10, 52, 2371, 1347))];
        assert!(squeezed_back(&saved, &now, (1680, 1050)).is_empty());
    }

    #[test]
    fn closed_windows_and_new_ones_are_left_alone() {
        assert!(
            squeezed_back(&[(9, (0, 0, 10, 10))], &[(3, (0, 0, 5, 5))], (1680, 1050)).is_empty()
        );
    }

    use super::*;

    #[test]
    fn minimizing_holds_the_picture_over_the_window_until_windows_hides_it() {
        let legs = [Leg::Out];
        let f = hold_over_leaving(&legs, swap_schedule(&legs, false, 460), COVER_HOLD_MS);
        assert_eq!(f[0].delay_ms, COVER_HOLD_MS);
        assert_eq!(swap_total_ms(&f), 460 + COVER_HOLD_MS);
    }

    #[test]
    fn an_app_leaving_and_one_arriving_keep_their_order_after_the_hold() {
        let legs = [Leg::Out, Leg::In];
        let before = swap_schedule(&legs, true, 460);
        let f = hold_over_leaving(&legs, before.clone(), 70);
        assert_eq!(
            f[1].delay_ms - f[0].delay_ms,
            before[1].delay_ms - before[0].delay_ms
        );
    }

    #[test]
    fn an_app_coming_back_alone_flies_at_once() {
        let legs = [Leg::In];
        let f = hold_over_leaving(&legs, swap_schedule(&legs, false, 460), 70);
        assert_eq!(f[0].delay_ms, 0);
    }

    #[test]
    fn discord_on_the_phone_screen_shrunk_by_the_trip_gets_its_size_back() {
        // Log 20/12: saved 1202x662 on spacedesk, came back 1179x558.
        let saved = (-1424, 225, -222, 887);
        let came_back = (-1424, 225, -245, 783);
        assert!(size_needs_setting_again(saved, came_back));
    }

    #[test]
    fn a_window_that_came_back_at_its_size_is_left_alone() {
        let saved = (100, 100, 900, 700);
        assert!(!size_needs_setting_again(saved, saved));
        // Only moved (title bar kept reachable): size is what matters.
        assert!(!size_needs_setting_again(saved, (0, 52, 800, 652)));
    }

    #[test]
    fn one_pixel_of_rounding_is_not_a_resize() {
        let saved = (-1424, 225, -222, 887);
        assert!(!size_needs_setting_again(saved, (-1424, 225, -223, 888)));
    }

    #[test]
    fn a_window_that_grew_on_the_way_back_is_also_set_again() {
        let saved = (0, 0, 1000, 600);
        assert!(size_needs_setting_again(saved, (0, 0, 1750, 1050)));
    }

    #[test]
    fn degenerate_work_area_leaves_the_window_alone() {
        let r = (10, 10, 100, 100);
        assert_eq!(keep_title_bar_reachable(r, (0, 0, 0, 0)), r);
    }

    #[test]
    fn conversion_round_trips() {
        let (work, mon) = ((48, 32, 1920, 1080), (0, 0, 1920, 1080));
        let r = (5, 6, 700, 800);
        assert_eq!(
            screen_to_workspace(workspace_to_screen(r, work, mon), work, mon),
            r
        );
    }

    #[test]
    fn a_window_pushed_mostly_off_the_left_edge_is_reported() {
        let screen = (0, 0, 2560, 1440);
        let before = (100, 100, 1500, 900);
        let after = (-1300, 100, 100, 900);
        assert!(pushed_off_screen(before, after, screen));
    }

    #[test]
    fn a_window_pushed_mostly_off_the_right_edge_is_reported() {
        let screen = (0, 0, 2560, 1440);
        assert!(pushed_off_screen(
            (1000, 100, 2000, 900),
            (2400, 100, 3400, 900),
            screen
        ));
    }

    #[test]
    fn a_window_that_was_already_off_screen_is_not_reported_again() {
        let screen = (0, 0, 2560, 1440);
        assert!(!pushed_off_screen(
            (-1300, 100, 100, 900),
            (-1400, 100, 0, 900),
            screen
        ));
    }

    #[test]
    fn a_window_moved_between_monitors_is_not_reported() {
        // Left monitor at negative x is part of the virtual screen.
        let virtual_screen = (-1920, 0, 2560, 1440);
        assert!(!pushed_off_screen(
            (100, 100, 1500, 900),
            (-1800, 100, -400, 900),
            virtual_screen
        ));
    }

    #[test]
    fn a_window_pushed_past_the_left_monitor_is_reported() {
        let virtual_screen = (-1920, 0, 2560, 1440);
        assert!(pushed_off_screen(
            (-1800, 100, -400, 900),
            (-3100, 100, -1700, 900),
            virtual_screen
        ));
    }

    #[test]
    fn a_small_window_that_fits_is_not_reported_while_inside() {
        let screen = (0, 0, 2560, 1440);
        assert!(!pushed_off_screen(
            (100, 100, 400, 400),
            (110, 100, 410, 400),
            screen
        ));
    }

    /// Recorded: a new Word window opened 40 px off the parked first one.
    const NEW_WORD: Rect = (-2498, -1310, 60, 76);
    const LAPTOP: Rect = (0, 52, 2560, 1440);

    #[test]
    fn a_new_word_window_opened_beside_a_parked_one_comes_back_whole() {
        assert!(thrown_above(NEW_WORD, LAPTOP));
        let r = way_back(NEW_WORD, LAPTOP);
        assert_eq!((r.2 - r.0, r.3 - r.1), (2558, 1386), "same size");
        assert!(r.0 >= 0 && r.1 >= 52 && r.2 <= 2560 && r.3 <= 1440, "{r:?}");
        let (_, end) = slide_in_rects((0, 0, 9, 9), NEW_WORD, false, LAPTOP);
        assert_eq!(end, r, "the slide lands where the window comes back");
    }

    #[test]
    fn every_parking_step_gives_a_new_window_a_real_place() {
        for k in 0..crate::park_spot::steps(52) {
            for d in [10, 26, 40, 52, 80] {
                let r = shift(crate::park_spot::spot(k, (1200, 800), 52), (d, d));
                let back = way_back(r, LAPTOP);
                assert!(back.0 >= 0 && back.1 >= 52, "step {k} + {d}: {back:?}");
            }
        }
    }

    #[test]
    fn a_window_the_user_dragged_to_the_edge_keeps_its_place() {
        for r in [
            (-1000, 100, 200, 900),
            (2400, 300, 3600, 1100),
            (0, 0, 2558, 1386),
        ] {
            assert!(!thrown_above(r, LAPTOP), "{r:?}");
            assert_eq!(way_back(r, LAPTOP), keep_title_bar_reachable(r, LAPTOP));
        }
    }

    #[test]
    fn a_window_on_a_screen_above_the_laptop_is_not_thrown_away() {
        assert!(!thrown_above((100, -1000, 900, -400), (0, -1080, 1920, 0)));
        assert!(!thrown_above((0, 0, 0, 0), (0, 0, 0, 0)));
    }

    #[test]
    fn a_window_thrown_off_the_left_edge_is_brought_back() {
        assert!(should_rescue_offscreen(
            true, false, false, false, false, None, 2
        ));
        let work = (0, 0, 2560, 1400);
        let r = rescue_rect((-2348, 52, 240, 1254), work);
        assert!(mostly_inside(r, work));
    }

    #[test]
    fn a_window_the_user_is_dragging_is_left_alone() {
        let r = |a, b, c, d, e| should_rescue_offscreen(a, b, c, d, e, None, 2);
        assert!(!r(true, true, false, false, false));
        assert!(!r(true, false, true, false, false));
        assert!(!r(true, false, false, true, false));
        assert!(!r(true, false, false, false, true));
        assert!(!r(false, false, false, false, false));
    }

    #[test]
    fn a_window_the_user_just_moved_off_screen_is_left_alone() {
        let r = |ms| should_rescue_offscreen(true, false, false, false, false, ms, 2);
        assert!(!r(Some(0)));
        assert!(!r(Some(1999)));
        assert!(r(Some(2000)));
        assert!(r(None));
    }

    #[test]
    fn a_window_must_stay_off_screen_two_polls_before_rescue() {
        let r = |n| should_rescue_offscreen(true, false, false, false, false, None, n);
        assert!(!r(0));
        assert!(!r(1));
        assert!(r(2));
    }

    #[test]
    fn tool_and_captionless_windows_are_never_rescued() {
        assert!(rescuable_kind(false, false, true, false, false));
        assert!(!rescuable_kind(true, false, true, false, false));
        assert!(!rescuable_kind(false, true, true, false, false));
        assert!(!rescuable_kind(false, false, false, false, false));
        assert!(!rescuable_kind(false, false, true, true, false));
        assert!(!rescuable_kind(false, false, true, false, true));
    }

    #[test]
    fn a_rescued_window_keeps_its_size_and_fits_the_work_area() {
        let work = (0, 0, 1920, 1040);
        let r = rescue_rect((-1500, 10, -500, 710), work);
        assert_eq!((r.2 - r.0, r.3 - r.1), (1000, 700));
        assert_eq!(r, (460, 170, 1460, 870));
    }

    #[test]
    fn a_rescued_window_bigger_than_the_work_area_is_shrunk_to_it() {
        let work = (0, 0, 1000, 800);
        assert_eq!(rescue_rect((-3000, 0, 100, 2000), work), work);
    }

    #[test]
    fn a_rescued_window_lands_on_a_left_monitor_with_negative_coordinates() {
        let work = (-1920, 0, 0, 1040);
        let r = rescue_rect((-4000, 100, -3000, 600), work);
        assert_eq!(r, (-1460, 270, -460, 770));
    }

    #[test]
    fn chrome_in_full_screen_comes_back_from_the_queue_in_full_screen() {
        let work = (0, 52, 2560, 1440);
        assert_eq!(way_back((0, 0, 2560, 1439), work), (0, 0, 2560, 1439));
        assert_eq!(way_back((0, 0, 2560, 1440), work), (0, 0, 2560, 1440));
        // Only wide, or only under the bar: an ordinary window, moved down.
        assert_eq!(way_back((0, 20, 2560, 900), work).1, 52);
        assert_eq!(way_back((100, 20, 2300, 1440), work).1, 52);
    }
}

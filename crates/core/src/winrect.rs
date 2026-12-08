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

/// Start and end rectangles (screen coordinates) of the slide from a queue
/// card into the main screen. The slide starts exactly at the card and ends
/// exactly where the window will be put back: the work area when it was
/// maximized, otherwise its saved rect with the title bar kept reachable (the
/// same rule `unpark` applies, so the window does not jump after the slide).
pub fn slide_in_rects(card: Rect, saved: Rect, maximized: bool, work: Rect) -> (Rect, Rect) {
    let end = if maximized {
        work
    } else {
        keep_title_bar_reachable(saved, work)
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
/// Sequential: leaving apps go first, the arriving one starts when they land.
/// With both kinds present each half lasts 80% of `base_ms`, so the whole swap
/// stays at 1.6x the simultaneous one; with only one kind nothing waits.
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
    let half = base_ms * 4 / 5;
    legs.iter()
        .map(|l| Flight {
            delay_ms: if *l == Leg::In { half } else { 0 },
            duration_ms: half,
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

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
}

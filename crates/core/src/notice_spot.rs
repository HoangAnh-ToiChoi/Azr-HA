//! Apps that draw their own notification window put it at the bottom right.
//! Windows' own come in at the top right here: these join them.

use crate::winrect::Rect;

/// The notification windows known by how their app makes them.
struct Known {
    exe: &'static str,
    /// Distance to the right and bottom edge of the work area, at 100 %.
    gap: f32,
    /// Its width, at 100 %.
    width: f32,
}

/// Zalo 26.12: 352 wide, 5 from the corner, always on top, not movable.
const KNOWN: [Known; 1] = [Known {
    exe: "zalo.exe",
    gap: 5.0,
    width: 352.0,
}];

pub fn known_app(exe: &str) -> bool {
    KNOWN.iter().any(|k| k.exe.eq_ignore_ascii_case(exe))
}

/// Where the top left corner of `win` goes, for a notification window of `exe`
/// that sits at the bottom right of `work`. `None`: it is something else, or it
/// is up already.
pub fn lifted(exe: &str, win: Rect, work: Rect, scale: f32) -> Option<(i32, i32)> {
    let known = KNOWN.iter().find(|k| k.exe.eq_ignore_ascii_case(exe))?;
    let near = |a: i32, dp: f32, off: f32| (a as f32 - dp * scale).abs() <= off * scale;
    let (w, h) = (win.2 - win.0, win.3 - win.1);
    let gap = (work.2 - win.2, work.3 - win.3);
    let fits = near(w, known.width, 40.0) && h > 0 && h * 2 < work.3 - work.1;
    let down_there = near(gap.0, known.gap, 3.0) && near(gap.1, known.gap, 3.0);
    (fits && down_there).then_some((win.0, work.1 + gap.1.max(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The laptop at 175 %: menu bar on top, 2560 x 1440.
    const WORK: Rect = (0, 46, 2560, 1440);
    const SCALE: f32 = 1.75;

    fn at_the_bottom(w: i32, h: i32, gap: i32) -> Rect {
        let (r, b) = (WORK.2 - gap, WORK.3 - gap);
        (r - w, b - h, r, b)
    }

    #[test]
    fn a_zalo_message_comes_in_at_the_top_right_under_the_menu_bar() {
        let zalo = at_the_bottom(616, 144, 9);
        assert_eq!(lifted("Zalo.exe", zalo, WORK, SCALE), Some((1935, 55)));
        // Taller, with a picture.
        let tall = at_the_bottom(616, 400, 9);
        assert_eq!(lifted("zalo.exe", tall, WORK, SCALE), Some((1935, 55)));
    }

    #[test]
    fn once_up_it_is_left_alone() {
        let up = (1935, 55, 2551, 199);
        assert_eq!(lifted("zalo.exe", up, WORK, SCALE), None);
    }

    #[test]
    fn other_windows_of_zalo_and_of_other_apps_stay_where_they_are() {
        // Its main window, a call in a small window, a window dragged there.
        assert_eq!(
            lifted("zalo.exe", (100, 100, 1800, 1300), WORK, SCALE),
            None
        );
        assert_eq!(
            lifted("zalo.exe", at_the_bottom(420, 300, 35), WORK, SCALE),
            None
        );
        assert_eq!(
            lifted("zalo.exe", at_the_bottom(616, 144, 40), WORK, SCALE),
            None
        );
        assert_eq!(
            lifted("chrome.exe", at_the_bottom(616, 144, 9), WORK, SCALE),
            None
        );
        // Closed meanwhile.
        assert_eq!(lifted("zalo.exe", (0, 0, 0, 0), WORK, SCALE), None);
    }

    #[test]
    fn a_screen_left_of_the_main_one_works_too() {
        let work = (-1920, 0, 0, 1040);
        let win = (-357, 953, -5, 1035);
        assert_eq!(lifted("zalo.exe", win, work, 1.0), Some((-357, 5)));
    }
}

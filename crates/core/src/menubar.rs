#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u32,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub id: u32,
    pub x: f32,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub left: f32,
    pub right: f32,
}

pub fn layout(
    screen_w: f32,
    margin: f32,
    left: &[Item],
    right: &[Item],
    gap: Option<Gap>,
) -> (Vec<Placed>, Vec<Placed>) {
    let left_limit = gap.map(|g| g.left - margin).unwrap_or(screen_w - margin);
    let mut l_out = Vec::new();
    let mut x = margin;
    for it in left {
        if x + it.width > left_limit {
            break;
        }
        l_out.push(Placed {
            id: it.id,
            x,
            w: it.width,
        });
        x += it.width;
    }
    let right_limit = gap.map(|g| g.right + margin).unwrap_or(margin);
    let mut r_out = Vec::new();
    let mut rx = screen_w - margin;
    for it in right {
        if rx - it.width < right_limit {
            break;
        }
        rx -= it.width;
        r_out.push(Placed {
            id: it.id,
            x: rx,
            w: it.width,
        });
    }
    (l_out, r_out)
}

pub fn hit(placed: &[Placed], x: f32) -> Option<u32> {
    placed
        .iter()
        .find(|p| x >= p.x && x < p.x + p.w)
        .map(|p| p.id)
}

/// How often the bar and the Dock look again (every 35 ms) for a new app's name.
const NAME_TRIES: u32 = 6;

/// Whether the bar (or the Dock) keeps what it shows a moment longer: reading a new app's
/// name takes 15-30 ms, and a worker is already on it.
pub fn waits_for_name(known: bool, tries: u32) -> bool {
    !known && tries < NAME_TRIES
}

/// Windows whose bar words are drawn, or being drawn, at a size. Only the
/// latest are remembered.
#[derive(Default)]
pub struct Prepared {
    windows: std::collections::VecDeque<(isize, i32, bool)>,
}

impl Prepared {
    pub const MAX: usize = 48;

    pub fn done(&self, hwnd: isize, px: i32) -> bool {
        self.windows.contains(&(hwnd, px, true))
    }

    /// Whether to start drawing: once per window and size.
    pub fn ask(&mut self, hwnd: isize, px: i32) -> bool {
        if self
            .windows
            .iter()
            .any(|(w, size, _)| (*w, *size) == (hwnd, px))
        {
            return false;
        }
        if self.windows.len() >= Self::MAX {
            self.windows.pop_front();
        }
        self.windows.push_back((hwnd, px, false));
        true
    }

    pub fn finish(&mut self, hwnd: isize, px: i32) {
        for entry in &mut self.windows {
            if (entry.0, entry.1) == (hwnd, px) {
                entry.2 = true;
            }
        }
    }
}

pub fn bar_height(dpi: f32, notch_height_dp: Option<f32>) -> f32 {
    (notch_height_dp.unwrap_or(26.0) * dpi).round()
}

/// Spacing of the tray dropdown (dp).
#[derive(Clone, Copy, Debug)]
pub struct TrayMenu {
    pub row_h: f32,
    pub icon_gap: f32,
    pub pad_y: f32,
}

pub fn tray_menu_metrics() -> TrayMenu {
    TrayMenu {
        row_h: 34.0,
        icon_gap: 10.0,
        pad_y: 10.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_back_to_an_app_never_draws_its_menu_words_twice() {
        let mut p = Prepared::default();
        assert!(!p.done(7, 23));
        assert!(p.ask(7, 23));
        // Still being drawn: the bar waits, nothing is asked again.
        assert!(!p.ask(7, 23) && !p.done(7, 23));
        p.finish(7, 23);
        assert!(p.done(7, 23) && !p.ask(7, 23));
        // Another scaling needs its own letters.
        assert!(!p.done(7, 30) && p.ask(7, 30));
    }

    #[test]
    fn a_long_session_remembers_only_the_latest_windows() {
        let mut p = Prepared::default();
        for hwnd in 0..200 {
            assert!(p.ask(hwnd, 23));
        }
        assert_eq!(p.windows.len(), Prepared::MAX);
        // Finishing a forgotten window changes nothing.
        p.finish(0, 23);
        assert!(!p.done(0, 23));
    }

    #[test]
    fn opening_a_new_app_does_not_freeze_the_bar_to_read_its_name() {
        assert!(waits_for_name(false, 0));
        assert!(!waits_for_name(true, 0), "a known app shows at once");
    }

    #[test]
    fn the_bar_reads_the_name_itself_when_the_worker_never_answers() {
        let tries = (0..100).take_while(|t| waits_for_name(false, *t)).count();
        assert!(
            (1..=10).contains(&tries),
            "at most about a third of a second"
        );
    }

    #[test]
    fn tray_menu_rows_have_room_to_breathe() {
        let m = tray_menu_metrics();
        assert!(m.row_h >= 34.0 && m.icon_gap >= 10.0 && m.pad_y >= 8.0);
    }

    fn items(ws: &[f32]) -> Vec<Item> {
        ws.iter()
            .enumerate()
            .map(|(i, w)| Item {
                id: i as u32,
                width: *w,
            })
            .collect()
    }

    #[test]
    fn no_gap_places_everything() {
        let (l, r) = layout(
            1000.0,
            10.0,
            &items(&[40.0, 60.0]),
            &items(&[30.0, 30.0]),
            None,
        );
        assert_eq!(l.iter().map(|p| p.id).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(l[1].x, 50.0);
        assert_eq!(r[0].x, 960.0);
        assert_eq!(r[1].x, 930.0);
    }

    #[test]
    fn left_items_hidden_before_notch() {
        let gap = Gap {
            left: 200.0,
            right: 400.0,
        };
        let (l, _) = layout(
            1000.0,
            10.0,
            &items(&[60.0, 60.0, 60.0, 60.0]),
            &[],
            Some(gap),
        );
        assert_eq!(l.len(), 3);
    }

    #[test]
    fn right_items_stop_at_notch() {
        let gap = Gap {
            left: 100.0,
            right: 900.0,
        };
        let (_, r) = layout(1000.0, 10.0, &[], &items(&[40.0, 40.0, 40.0]), Some(gap));
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn hit_finds_item() {
        let (l, _) = layout(1000.0, 10.0, &items(&[40.0, 60.0]), &[], None);
        assert_eq!(hit(&l, 15.0), Some(0));
        assert_eq!(hit(&l, 60.0), Some(1));
        assert_eq!(hit(&l, 500.0), None);
    }

    #[test]
    fn bar_height_matches_notch_when_present() {
        assert_eq!(bar_height(1.25, Some(32.0)), 40.0);
        assert_eq!(bar_height(1.0, None), 26.0);
    }
}

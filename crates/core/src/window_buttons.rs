//! Finds the minimize, maximize and close buttons in a picture of a window's
//! top right corner, for apps that draw their own and do not tell Windows
//! where they are (Discord, Zalo, Zed).

/// How much of the corner to picture, at 100 %.
pub const WIDTH: f32 = 170.0;
pub const HEIGHT: f32 = 76.0;
/// Looked at first: what lies below a title bar only confuses.
const TITLE: f32 = 44.0;
/// How tall the cover over the buttons is at most.
const COVER: f32 = 40.0;

/// A sign differs from the title bar by more than this in one color.
const INK: i32 = 36;
/// Signs this close in height are in one row, at 100 %.
const ROW: f32 = 8.0;

/// The buttons, from the corner of the window: how far left and down they
/// start and how tall they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub from_right: i32,
    pub from_top: i32,
    pub h: i32,
    /// There is a maximize button between the other two.
    pub grows: bool,
}

/// Left, top, right, bottom of a sign, the last two exclusive.
#[derive(Clone, Copy, Debug)]
struct Mark(i32, i32, i32, i32);

impl Mark {
    fn w(&self) -> f32 {
        (self.2 - self.0) as f32
    }
    fn h(&self) -> f32 {
        (self.3 - self.1) as f32
    }
    fn x(&self) -> f32 {
        (self.0 + self.2) as f32 / 2.0
    }
    fn y(&self) -> f32 {
        (self.1 + self.3) as f32 / 2.0
    }
    fn near(&self, o: &Mark, gap: i32) -> bool {
        self.0 < o.2 + gap && o.0 < self.2 + gap && self.1 < o.3 + gap && o.1 < self.3 + gap
    }
    fn with(&self, o: &Mark) -> Mark {
        Mark(
            self.0.min(o.0),
            self.1.min(o.1),
            self.2.max(o.2),
            self.3.max(o.3),
        )
    }
}

/// The color most of the picture has.
fn background(picture: &[u32]) -> Option<u32> {
    let mut colors = picture.to_vec();
    colors.sort_unstable();
    colors
        .chunk_by(|a, b| a == b)
        .max_by_key(|same| same.len())
        .map(|same| same[0])
}

/// Connected signs, those a hair apart joined (a "restore" sign is two squares).
fn marks(ink: &mut [bool], w: i32, scale: f32) -> Vec<Mark> {
    let h = ink.len() as i32 / w;
    let mut found: Vec<Mark> = Vec::new();
    let mut open = Vec::new();
    for start in 0..ink.len() {
        if !std::mem::take(&mut ink[start]) {
            continue;
        }
        let (x, y) = (start as i32 % w, start as i32 / w);
        let mut mark = Mark(x, y, x + 1, y + 1);
        open.push((x, y));
        while let Some((x, y)) = open.pop() {
            mark = mark.with(&Mark(x, y, x + 1, y + 1));
            for (nx, ny) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))) {
                if (0..w).contains(&nx)
                    && (0..h).contains(&ny)
                    && std::mem::take(&mut ink[(ny * w + nx) as usize])
                {
                    open.push((nx, ny));
                }
            }
        }
        // Lines, borders and panels are no signs.
        if mark.w().max(mark.h()) <= 28.0 * scale {
            found.push(mark);
        }
    }
    let gap = (1.5 * scale) as i32;
    let mut joined: Vec<Mark> = Vec::new();
    for mut mark in found {
        while let Some(i) = joined.iter().position(|m| m.near(&mark, gap)) {
            mark = mark.with(&joined.swap_remove(i));
        }
        joined.push(mark);
    }
    joined
}

/// `picture`: 0xRRGGBB, `w` wide, its top right pixel being the window's.
/// None unless a line, a square and a cross stand there evenly spaced, or only
/// a line and a cross (Riot, Delta Force).
pub fn find(picture: &[u32], w: i32, scale: f32) -> Option<Found> {
    if w <= 0 || picture.is_empty() || !picture.len().is_multiple_of(w as usize) {
        return None;
    }
    let title = (w as usize * (TITLE * scale) as usize).min(picture.len());
    find_in(&picture[..title], w, scale).or_else(|| find_in(picture, w, scale))
}

fn find_in(picture: &[u32], w: i32, scale: f32) -> Option<Found> {
    let behind = background(picture)?;
    let differs = |c: u32| {
        [16, 8, 0]
            .iter()
            .any(|s| ((c >> s & 0xFF) as i32 - (behind >> s & 0xFF) as i32).abs() > INK)
    };
    let ink: Vec<bool> = picture.iter().map(|c| differs(*c)).collect();
    let mut signs = marks(&mut ink.clone(), w, scale);
    // Specks and the window's own edge.
    signs.retain(|m| m.w() >= 5.0 * scale);
    signs.sort_by(|a, b| b.x().total_cmp(&a.x()));
    // Tabs or a toolbar right below have signs of their own: row by row.
    signs.iter().find_map(|last| {
        let mut row = signs
            .iter()
            .filter(|m| (m.y() - last.y()).abs() <= ROW * scale);
        let (close, next) = (*row.next()?, *row.next()?);
        row.next()
            .and_then(|third| buttons(&ink, w, scale, [close, next, *third]))
            .or_else(|| two_buttons(&ink, w, scale, close, next))
    })
}

/// The cover, as tall as a title bar and centered on the buttons.
fn cover(y: f32, w: i32, left: f32, scale: f32, grows: bool) -> Option<Found> {
    let h = (y * 2.0).min(COVER * scale).round();
    // Fewer buttons than dots: the cover grows into the title bar.
    let left = left.min(w as f32 - crate::window_dots::ROOM * scale) as i32;
    (left > 0).then(|| Found {
        from_right: w - left,
        from_top: (y - h / 2.0).round() as i32,
        h: h as i32,
        grows,
    })
}

/// A window of fixed size: only a line and a cross as wide as the line.
fn two_buttons(ink: &[bool], w: i32, scale: f32, close: Mark, line: Mark) -> Option<Found> {
    let pitch = close.x() - line.x();
    let fits = (8.0..=28.0).contains(&(close.h() / scale))
        && (close.w() - close.h()).abs() <= 0.25 * close.w()
        && line.h() <= 6.0 * scale
        && (0.7..=1.4).contains(&(line.w() / close.w()))
        && (18.0..=60.0).contains(&(pitch / scale))
        && pitch > close.w() * 1.3
        && (line.y() - close.y()).abs() <= close.h() * 0.5
        && (w as f32 - close.x()) <= 60.0 * scale;
    if !fits || !crossed(ink, w, &close) {
        return None;
    }
    cover(close.y(), w, line.x() - pitch / 2.0, scale, false)
}

/// The last three signs of a row, from the right, if they are the buttons.
fn buttons(ink: &[bool], w: i32, scale: f32, signs: [Mark; 3]) -> Option<Found> {
    let [close, maximize, minimize] = signs;
    let square = |m: &Mark| {
        (6.0..=17.0).contains(&(m.h() / scale)) && (m.w() - m.h()).abs() <= 0.35 * m.w().max(m.h())
    };
    let near = |a: f32, b: f32, by: f32| (a - b).abs() <= by * scale;
    let pitch = (close.x() - minimize.x()) / 2.0;
    let fits = square(&close)
        && square(&maximize)
        && minimize.h() <= 3.5 * scale
        && (18.0..=54.0).contains(&(pitch / scale))
        && near(maximize.x() - minimize.x(), pitch, 3.0)
        && near(maximize.y(), close.y(), 3.0)
        && (w as f32 - close.x()) <= pitch.max(24.0 * scale);
    if !fits || !crossed(ink, w, &close) {
        return None;
    }
    cover(close.y(), w, minimize.x() - pitch / 2.0, scale, true)
}

/// A cross has ink in the middle and none halfway along its sides.
fn crossed(ink: &[bool], w: i32, m: &Mark) -> bool {
    let reach = ((m.w() / 8.0) as i32).max(1);
    let any = |x: f32, y: f32| {
        let (x, y) = (x as i32, y as i32);
        (y - reach..=y + reach)
            .flat_map(|y| (x - reach..=x + reach).map(move |x| (x, y)))
            .filter(|(x, y)| (m.0..m.2).contains(x) && (m.1..m.3).contains(y))
            .any(|(x, y)| ink[(y * w + x) as usize])
    };
    let (l, t, r, b) = (m.0 as f32, m.1 as f32, m.2 as f32 - 1.0, m.3 as f32 - 1.0);
    any(m.x(), m.y())
        && ![(l, m.y()), (r, m.y()), (m.x(), t), (m.x(), b)]
            .iter()
            .any(|(x, y)| any(*x, *y))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bar {
        px: Vec<u32>,
        w: i32,
        s: f32,
        ink: u32,
    }

    impl Bar {
        fn new(s: f32, bar: u32, ink: u32) -> Bar {
            let (w, h) = ((WIDTH * s) as i32, (HEIGHT * s) as i32);
            Bar {
                px: vec![bar; (w * h) as usize],
                w,
                s,
                ink,
            }
        }
        /// Fills a box given at 100 % from the top right corner.
        fn fill(&mut self, right: f32, top: f32, w: f32, h: f32, c: u32) {
            let (x0, y0) = (self.w as f32 - right * self.s, top * self.s);
            for y in y0 as i32..((y0 + (h * self.s).max(1.0)) as i32) {
                for x in x0 as i32..((x0 + (w * self.s).max(1.0)) as i32) {
                    if x < self.w {
                        self.px[(y * self.w + x) as usize] = c;
                    }
                }
            }
        }
        fn line(&mut self, x: f32, y: f32) {
            self.fill(x + 5.0, y, 10.0, 1.0, self.ink);
        }
        fn square(&mut self, x: f32, y: f32) {
            for (dx, dy, w, h) in [
                (5., -5., 10., 1.),
                (5., 4., 10., 1.),
                (5., -5., 1., 10.),
                (-4., -5., 1., 10.),
            ] {
                self.fill(x + dx, y + dy, w, h, self.ink);
            }
        }
        fn cross(&mut self, x: f32, y: f32) {
            for i in 0..40 {
                let d = i as f32 / 4.0 - 5.0;
                self.fill(x - d, y + d, 1.0, 1.0, self.ink);
                self.fill(x + d, y + d, 1.0, 1.0, self.ink);
            }
        }
        /// Three buttons `pitch` apart, the last one centered `x` from the edge.
        fn buttons(mut self, x: f32, pitch: f32, y: f32) -> Bar {
            self.cross(x, y);
            self.square(x + pitch, y);
            self.line(x + 2.0 * pitch, y);
            self
        }
        fn find(&self) -> Option<Found> {
            find(&self.px, self.w, self.s)
        }
    }

    #[test]
    fn zed_and_discord_show_their_buttons_at_every_scale() {
        for s in [1.0, 1.25, 1.5, 1.75, 2.0] {
            // Zed: 36 apart. Discord: narrower, dim signs on black.
            let zed = Bar::new(s, 0x1A1420, 0xFFFFFF).buttons(19.0, 36.0, 16.0);
            let discord = Bar::new(s, 0x121214, 0x80848E).buttons(16.0, 28.0, 14.0);
            for (bar, wide, tall) in [(zed, 109.0, 32.0), (discord, 86.0, 28.0)] {
                let f = bar.find().unwrap();
                assert!((f.from_right as f32 / s - wide).abs() < 3.0, "{f:?} {s}");
                assert!((f.h as f32 / s - tall).abs() < 3.0, "{f:?} {s}");
            }
        }
    }

    #[test]
    fn a_light_title_bar_with_a_line_below_and_other_icons_works() {
        let mut bar = Bar::new(1.75, 0xFFFFFF, 0x303030).buttons(22.0, 45.0, 15.0);
        bar.fill(170.0, 31.0, 170.0, 1.0, 0xC0C0C0);
        bar.fill(160.0, 10.0, 8.0, 10.0, 0x2080FF);
        assert!(bar.find().is_some());
    }

    #[test]
    fn the_icons_of_zeds_tabs_right_below_do_not_confuse_it() {
        let mut bar = Bar::new(1.75, 0x1A1420, 0xFFFFFF).buttons(19.0, 36.0, 16.0);
        for x in [16.0, 42.0, 68.0] {
            bar.square(x, 38.0);
        }
        assert!((bar.find().unwrap().from_right - 190).abs() <= 4);
    }

    #[test]
    fn a_maximized_window_shows_the_restore_sign() {
        let mut bar = Bar::new(1.75, 0x202020, 0xFFFFFF);
        bar.cross(20.0, 16.0);
        bar.square(56.0, 17.0);
        bar.fill(59.0, 9.5, 9.0, 1.0, 0xFFFFFF);
        bar.fill(50.0, 9.5, 1.0, 9.0, 0xFFFFFF);
        bar.line(92.0, 16.0);
        assert!(bar.find().is_some());
    }

    #[test]
    fn three_ordinary_icons_are_not_window_buttons() {
        // A menu, a square and a square: no cross at the end.
        let mut bar = Bar::new(1.75, 0x202020, 0xFFFFFF);
        bar.square(19.0, 16.0);
        bar.square(55.0, 16.0);
        bar.line(91.0, 16.0);
        assert_eq!(bar.find(), None);
    }

    #[test]
    fn a_dialog_with_only_a_cross_or_uneven_signs_is_left_alone() {
        let mut only = Bar::new(1.0, 0x202020, 0xFFFFFF);
        only.cross(19.0, 16.0);
        assert_eq!(only.find(), None);
        let mut uneven = Bar::new(1.0, 0x202020, 0xFFFFFF);
        uneven.cross(19.0, 16.0);
        uneven.square(45.0, 16.0);
        uneven.line(100.0, 16.0);
        assert_eq!(uneven.find(), None);
    }

    #[test]
    fn riots_two_small_buttons_in_the_corner_are_found() {
        // Measured on the picture of 29/12/2026: the line lies a bit lower.
        for s in [1.0, 1.25, 1.75, 2.0] {
            let mut bar = Bar::new(s, 0x0D0D0D, 0xE0E0E0);
            bar.cross(12.5, 9.5);
            bar.line(39.0, 12.5);
            let f = bar.find().unwrap();
            assert!(!f.grows);
            assert!((f.from_right as f32 / s - 82.0).abs() < 2.0, "{f:?}");
            assert!(
                f.from_top <= 1 && (f.h as f32 / s - 19.0).abs() < 3.0,
                "{f:?}"
            );
        }
    }

    #[test]
    fn delta_forces_two_large_buttons_further_down_are_found() {
        let s = 1.75;
        let mut bar = Bar::new(s, 0x111414, 0x909090);
        for i in 0..100 {
            let d = i as f32 / 4.0 - 12.5;
            bar.fill(46.0 - d, 49.0 + d, 2.0, 2.0, 0x909090);
            bar.fill(46.0 + d, 49.0 + d, 2.0, 2.0, 0x909090);
        }
        bar.fill(101.0, 48.0, 25.0, 3.0, 0x909090);
        let f = bar.find().unwrap();
        assert!(!f.grows);
        let middle = (f.from_top as f32 + f.h as f32 / 2.0) / s;
        assert!((middle - 50.0).abs() < 3.0, "{f:?}");
    }

    #[test]
    fn a_dash_far_from_the_cross_or_longer_than_it_is_no_button() {
        let mut far = Bar::new(1.75, 0x202020, 0xFFFFFF);
        far.cross(19.0, 16.0);
        far.line(110.0, 16.0);
        assert_eq!(far.find(), None);
        let mut long = Bar::new(1.75, 0x202020, 0xFFFFFF);
        long.cross(19.0, 16.0);
        long.fill(70.0, 16.0, 24.0, 1.0, 0xFFFFFF);
        assert_eq!(long.find(), None);
    }

    /// Corners cut out of real pictures: `AZR_TITLE_BARS` is a folder of
    /// `*.raw` (width as i32, then RGB), pictured at `AZR_TITLE_SCALE`.
    #[test]
    fn real_title_bars_when_given() {
        let Ok(dir) = std::env::var("AZR_TITLE_BARS") else {
            return;
        };
        let scale = std::env::var("AZR_TITLE_SCALE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.75);
        for file in std::fs::read_dir(dir).unwrap().flatten() {
            if file.path().extension().is_some_and(|e| e == "raw") {
                let raw = std::fs::read(file.path()).unwrap();
                let w = i32::from_le_bytes(raw[..4].try_into().unwrap());
                let px: Vec<u32> = raw[4..]
                    .chunks_exact(3)
                    .map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]]))
                    .collect();
                println!("{:?} {:?}", file.file_name(), find(&px, w, scale));
            }
        }
    }

    #[test]
    fn a_photo_or_nothing_at_all_is_not_a_title_bar() {
        let mut seed = 7u32;
        let noise: Vec<u32> = (0..170 * 44)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed >> 8
            })
            .collect();
        assert_eq!(find(&noise, 170, 1.0), None);
        assert_eq!(find(&[], 170, 1.0), None);
        assert_eq!(find(&[0; 10], 0, 1.0), None);
        assert_eq!(find(&[0; 171], 170, 1.0), None);
    }
}

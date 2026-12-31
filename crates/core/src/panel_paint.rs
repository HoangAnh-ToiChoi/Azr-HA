//! The plain Alt+Tab panel shown over a game, painted on the processor:
//! premultiplied pixels as 0xAARRGGBB. Text and icons are laid on top by the
//! caller with [`Canvas::image`] and [`Canvas::mask`].

use crate::switch_plain;

/// x, y, width, height in whole pixels.
pub type Rect = (i32, i32, i32, i32);

/// All sizes at 100 %.
const PANEL_CORNER: f32 = 19.0;
const CARD_CORNER: f32 = 7.0;
/// The light line this far around each card.
const FRAME: f32 = 2.0;
const FRAME_LINE: f32 = 1.3;
const RING: f32 = 8.0;
const RING_CORNER: f32 = 11.0;
/// From the bottom of a card to its title: below the ring.
const TITLE_DROP: f32 = 9.0;
const TITLE_HEIGHT: f32 = 18.0;

const RING_BLUE: u32 = 0xFF2A_8BFF;
/// Dark, and a little see-through so the panel tints it.
const CARD_FILL: u32 = 0xE414_1C2C;
const CARD_LINE: u32 = 0xB7C9_DCF6;

/// Where everything goes. `panel` is on the screen; the rest is in the panel.
pub struct Frame {
    pub panel: Rect,
    pub cards: Vec<Rect>,
    pub titles: Vec<Rect>,
    /// Pixels per unit at 100 %; less than the screen's when windows are many.
    pub scale: f32,
}

pub fn frame(count: usize, screen: (i32, i32), dpi: f32) -> Frame {
    let (panel, cards, scale) = switch_plain::layout(count, screen, dpi);
    let (x, y) = (panel.0.floor(), panel.1.floor());
    let panel = (
        x as i32,
        y as i32,
        ((panel.0 + panel.2).ceil() - x) as i32,
        ((panel.1 + panel.3).ceil() - y) as i32,
    );
    let cards: Vec<Rect> = cards
        .into_iter()
        .take(count)
        .map(|c| {
            (
                (c.0 - x).round() as i32,
                (c.1 - y).round() as i32,
                c.2.round() as i32,
                c.3.round() as i32,
            )
        })
        .collect();
    let titles = cards
        .iter()
        .map(|c| {
            (
                c.0,
                c.1 + c.3 + (TITLE_DROP * scale).ceil() as i32,
                c.2,
                (TITLE_HEIGHT * scale).round() as i32,
            )
        })
        .collect();
    Frame {
        panel,
        cards,
        titles,
        scale,
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
}

/// The panel and its cards, without icons and titles.
pub fn paint(frame: &Frame, selected: Option<usize>, light: bool) -> Canvas {
    let (w, h) = (frame.panel.2.max(0), frame.panel.3.max(0));
    let d = frame.scale;
    let mut canvas = Canvas {
        w,
        h,
        pixels: vec![0; w as usize * h as usize],
    };
    let (fill, rim) = if light {
        (0xFFD9_E7F8, 0xB4FF_FFFF)
    } else {
        (0xFF20_2F44, 0x96D6_EBFF)
    };
    let whole = (0.0, 0.0, w as f32, h as f32);
    canvas.fill(whole, PANEL_CORNER * d, fill);
    canvas.line(whole, PANEL_CORNER * d, d.max(1.0), rim);
    for (i, card) in frame.cards.iter().enumerate() {
        let card = (card.0 as f32, card.1 as f32, card.2 as f32, card.3 as f32);
        if selected == Some(i) {
            canvas.fill(grown(card, RING * d), RING_CORNER * d, RING_BLUE);
        }
        canvas.fill(card, CARD_CORNER * d, CARD_FILL);
        let width = (FRAME_LINE * d).max(1.0);
        canvas.line(
            grown(card, FRAME * d + width / 2.0),
            (CARD_CORNER + 1.0) * d,
            width,
            CARD_LINE,
        );
    }
    canvas
}

type Shape = (f32, f32, f32, f32);

fn grown(s: Shape, by: f32) -> Shape {
    (s.0 - by, s.1 - by, s.2 + 2.0 * by, s.3 + 2.0 * by)
}

/// How far outside the rounded rectangle a point is; negative inside.
fn outside((x, y, w, h): Shape, r: f32, px: f32, py: f32) -> f32 {
    let qx = (px - x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (py - y - h / 2.0).abs() - (h / 2.0 - r);
    if qx > 0.0 && qy > 0.0 {
        (qx * qx + qy * qy).sqrt() - r
    } else {
        qx.max(qy) - r
    }
}

/// x / 255, rounded.
fn div255(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

fn scaled(premultiplied: u32, by: u32) -> u32 {
    let c = |shift: u32| div255((premultiplied >> shift & 0xFF) * by) << shift;
    c(24) | c(16) | c(8) | c(0)
}

/// A plain 0xAARRGGBB color as a premultiplied one.
fn premultiplied(color: u32) -> u32 {
    let a = color >> 24;
    scaled(color | 0xFF00_0000, a)
}

/// Both premultiplied.
fn over(below: u32, above: u32) -> u32 {
    above + scaled(below, 255 - (above >> 24))
}

/// The same color over a run of pixels.
fn run(pixels: &mut [u32], color: u32) {
    match color >> 24 {
        0 => {}
        255 => pixels.fill(color),
        _ => {
            // What lies below is mostly one color: mix it once.
            let mut last = (0, color);
            for p in pixels {
                if *p != last.0 {
                    last = (*p, over(*p, color));
                }
                *p = last.1;
            }
        }
    }
}

impl Canvas {
    fn bounds(&self, s: Shape) -> (i32, i32, i32, i32) {
        (
            (s.0.floor() as i32).max(0),
            (s.1.floor() as i32).max(0),
            ((s.0 + s.2).ceil() as i32).min(self.w),
            ((s.1 + s.3).ceil() as i32).min(self.h),
        )
    }

    fn fill(&mut self, s: Shape, r: f32, color: u32) {
        let r = r.min(s.2 / 2.0).min(s.3 / 2.0).max(0.0);
        self.rows(s, r.max(1.0), premultiplied(color), |px, py| {
            0.5 - outside(s, r, px, py)
        });
    }

    /// A line `width` wide along the inside of the rounded rectangle's edge.
    fn line(&mut self, s: Shape, r: f32, width: f32, color: u32) {
        let r = r.min(s.2 / 2.0).min(s.3 / 2.0).max(0.0);
        self.rows(s, r.max(width + 1.0), premultiplied(color), |px, py| {
            let out = outside(s, r, px, py);
            (0.5 - out).min(out + width + 0.5)
        });
    }

    /// Blends `color` by `cover` of each pixel's middle. More than `side` from
    /// the left and right of the shape a row is all alike, so it is asked once.
    fn rows(&mut self, s: Shape, side: f32, color: u32, cover: impl Fn(f32, f32) -> f32) {
        let (left, top, right, bottom) = self.bounds(s);
        let a = ((s.0 + side).ceil() as i32).clamp(left, right.max(left));
        let b = ((s.0 + s.2 - side).floor() as i32).clamp(a, right.max(a));
        let part = |py: f32, x: i32| {
            let cover = cover(x as f32 + 0.5, py).clamp(0.0, 1.0);
            scaled(color, (cover * 255.0).round() as u32)
        };
        for y in top..bottom {
            let py = y as f32 + 0.5;
            let start = (y * self.w) as usize;
            let row = &mut self.pixels[start..start + self.w as usize];
            for x in (left..a).chain(b..right.max(b)) {
                let p = &mut row[x as usize];
                *p = over(*p, part(py, x));
            }
            if a < b {
                run(&mut row[a as usize..b as usize], part(py, a));
            }
        }
    }

    /// Lays a premultiplied BGRA picture with its top left at (x, y).
    pub fn image(&mut self, x: i32, y: i32, w: u32, h: u32, bgra: &[u8]) {
        self.each(x, y, w, h, bgra, |p| {
            let a = p[3];
            // Some icons come with colors brighter than their alpha.
            u32::from_le_bytes([p[0].min(a), p[1].min(a), p[2].min(a), a])
        });
    }

    /// Paints `color` through the alpha of a picture (text).
    pub fn mask(&mut self, x: i32, y: i32, w: u32, h: u32, bgra: &[u8], color: u32) {
        let color = premultiplied(color);
        self.each(x, y, w, h, bgra, |p| scaled(color, p[3] as u32));
    }

    fn each(&mut self, x: i32, y: i32, w: u32, h: u32, bgra: &[u8], pixel: impl Fn(&[u8]) -> u32) {
        if bgra.len() < w as usize * h as usize * 4 {
            return;
        }
        for row in 0..h as i32 {
            for column in 0..w as i32 {
                let (cx, cy) = (x + column, y + row);
                if !(0..self.w).contains(&cx) || !(0..self.h).contains(&cy) {
                    continue;
                }
                let i = (row as usize * w as usize + column as usize) * 4;
                let above = pixel(&bgra[i..i + 4]);
                if above >> 24 != 0 {
                    let p = &mut self.pixels[(cy * self.w + cx) as usize];
                    *p = over(*p, above);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32) = (2560, 1440);

    fn at(c: &Canvas, x: i32, y: i32) -> u32 {
        c.pixels[(y * c.w + x) as usize]
    }

    /// Left of a card, in the middle of where the ring is.
    fn beside(f: &Frame, c: &Canvas, card: usize) -> u32 {
        let (x, y, _, h) = f.cards[card];
        at(c, x - (RING * f.scale) as i32 + 2, y + h / 2)
    }

    fn valid(c: &Canvas) -> bool {
        c.pixels.iter().all(|p| {
            let a = p >> 24;
            (p >> 16 & 0xFF) <= a && (p >> 8 & 0xFF) <= a && (p & 0xFF) <= a
        })
    }

    #[test]
    fn only_the_selected_card_has_the_blue_ring() {
        let f = frame(4, SCREEN, 1.75);
        for selected in 0..4 {
            let c = paint(&f, Some(selected), true);
            for card in 0..4 {
                assert_eq!(beside(&f, &c, card) == RING_BLUE, card == selected);
            }
        }
        let c = paint(&f, None, true);
        assert!(!c.pixels.contains(&RING_BLUE));
    }

    #[test]
    fn nothing_selected_past_the_last_card_draws_no_ring() {
        let f = frame(3, SCREEN, 1.75);
        assert!(!paint(&f, Some(9), true).pixels.contains(&RING_BLUE));
    }

    #[test]
    fn every_pixel_is_validly_premultiplied() {
        for light in [true, false] {
            let f = frame(5, SCREEN, 1.75);
            let mut c = paint(&f, Some(1), light);
            // An icon with colors above its alpha, and half-see-through text.
            c.image(30, 30, 2, 1, &[255, 255, 255, 10, 9, 200, 3, 100]);
            c.mask(50, 30, 1, 1, &[128; 4], 0xF2FF_FFFF);
            assert!(valid(&c), "light {light}");
        }
    }

    #[test]
    fn the_corners_of_the_panel_are_see_through_and_its_middle_is_not() {
        let c = paint(&frame(4, SCREEN, 1.75), Some(0), true);
        for (x, y) in [(0, 0), (c.w - 1, 0), (0, c.h - 1), (c.w - 1, c.h - 1)] {
            assert_eq!(at(&c, x, y), 0);
        }
        assert_eq!(at(&c, c.w / 2, 8), 0xFFD9_E7F8);
    }

    #[test]
    fn the_ring_leaves_the_titles_readable() {
        for (count, screen, dpi) in [(4, SCREEN, 1.75), (40, (640, 480), 1.0), (30, SCREEN, 1.75)] {
            let f = frame(count, screen, dpi);
            let c = paint(&f, Some(0), true);
            let (x, y, w, h) = f.titles[0];
            for py in y..y + h {
                for px in x..x + w {
                    assert_ne!(at(&c, px, py), RING_BLUE, "{count} at {px},{py}");
                }
            }
            let card = f.cards[0];
            assert!(card.1 as f32 + card.3 as f32 + RING * f.scale <= y as f32);
        }
    }

    #[test]
    fn titles_and_cards_stay_on_the_panel_and_apart_in_several_rows() {
        let f = frame(40, SCREEN, 1.75);
        for (card, title) in f.cards.iter().zip(&f.titles) {
            assert!(card.0 >= 0 && card.0 + card.2 <= f.panel.2);
            assert!(title.1 + title.3 <= f.panel.3);
            for other in &f.cards {
                let ring = (RING * f.scale).ceil() as i32;
                assert!(other.1 <= card.1 || title.1 + title.3 <= other.1 - ring);
            }
        }
    }

    #[test]
    fn no_windows_gives_a_small_empty_panel() {
        let f = frame(0, SCREEN, 1.75);
        assert!(f.cards.is_empty() && f.titles.is_empty());
        assert!(f.panel.2 < 400 && f.panel.3 < 400);
        assert!(valid(&paint(&f, Some(0), true)));
    }

    #[test]
    fn forty_windows_or_a_tiny_screen_do_not_break_it() {
        for count in [0, 1, 40, 200] {
            for screen in [(640, 480), (1, 1), (0, 0), SCREEN] {
                let f = frame(count, screen, 1.75);
                let c = paint(&f, Some(count.saturating_sub(1)), false);
                assert_eq!(c.pixels.len(), (c.w * c.h) as usize);
                assert!(valid(&c));
            }
        }
    }

    #[test]
    fn a_picture_hanging_over_the_edge_is_cut_off() {
        let mut c = paint(&frame(1, SCREEN, 1.0), None, true);
        let white = [255u8; 4 * 16];
        c.image(-2, -2, 4, 4, &white);
        c.image(c.w - 2, c.h - 2, 4, 4, &white);
        c.image(0, 0, 100, 100, &white); // Too short for its size: ignored.
        assert_eq!(at(&c, 1, 1), 0xFFFF_FFFF);
        assert_ne!(at(&c, 2, 2), 0xFFFF_FFFF);
    }
}

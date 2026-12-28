use azr_platform::icons::Bitmap;

pub fn bitmap(e: u32, rgb: (u8, u8, u8), alpha: u8, left: bool) -> Bitmap {
    let n = e as usize;
    let mut bgra = vec![0u8; n * n * 4];
    const SS: usize = 4;
    let r = e as f32;
    let cx = if left { 0.0 } else { r };
    let cy = r;
    for y in 0..n {
        for x in 0..n {
            let mut hit = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                    if d > r {
                        hit += 1;
                    }
                }
            }
            let cov = hit as f32 / (SS * SS) as f32;
            let a = alpha as f32 / 255.0 * cov;
            let o = (y * n + x) * 4;
            bgra[o] = (rgb.2 as f32 * a).round() as u8;
            bgra[o + 1] = (rgb.1 as f32 * a).round() as u8;
            bgra[o + 2] = (rgb.0 as f32 * a).round() as u8;
            bgra[o + 3] = (255.0 * a).round() as u8;
        }
    }
    Bitmap { w: e, h: e, bgra }
}

/// How far the edge line reaches from the ear into the island's body, so that it
/// meets the body's own line.
pub const LINE_OVER: u32 = 4;

/// The edge line along an ear: `inset` inside the outline and 2 px wide, as on
/// the body. `LINE_OVER` wider than the ear, on the body's side.
pub fn line(e: u32, inset: f32, rgb: (u8, u8, u8), alpha: u8, left: bool) -> Bitmap {
    const SS: u32 = 4;
    let (w, h) = (e + LINE_OVER, e);
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            // Distances from the outer end of the ear, for both sides alike.
            let x = if left { x } else { w - 1 - x };
            let hit = (0..SS * SS)
                .filter(|i| {
                    let px = x as f32 + ((i % SS) as f32 + 0.5) / SS as f32;
                    let py = y as f32 + ((i / SS) as f32 + 0.5) / SS as f32;
                    let d = px.hypot(e as f32 - py) - e as f32 - inset;
                    d.abs() <= 1.0
                })
                .count();
            let a = alpha as f32 * hit as f32 / (SS * SS) as f32;
            for v in [rgb.2, rgb.1, rgb.0, 255] {
                bgra.push((v as f32 * a / 255.0).round() as u8);
            }
        }
    }
    Bitmap { w, h, bgra }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_line_follows_the_flare_and_meets_the_line_of_the_body() {
        for e in [13, 16, 20, 23, 26] {
            let l = line(e, 1.5, (255, 64, 96), 255, true);
            let lit = |y: u32| -> Vec<u32> { (0..l.w).filter(|x| alpha(&l, *x, y) > 0).collect() };
            // Bottom row: straight under it runs the body's line, at 0.5..2.5 px
            // inside the body, which starts at x = e.
            let last = lit(e - 1);
            assert_eq!((last[0], last[last.len() - 1]), (e, e + 2), "{e}");
            // It leans outwards all the way up, without a gap.
            for y in 1..e {
                let (up, down) = (lit(y - 1), lit(y));
                assert!(up[0] <= down[0], "{e} row {y}");
                assert!(up[up.len() - 1] + 1 >= down[0], "gap at {e} row {y}");
            }
            assert!(lit(0)[0] < e / 2, "reaches out to the screen edge at {e}");
            let r = line(e, 1.5, (255, 64, 96), 255, false);
            for y in 0..e {
                for x in 0..l.w {
                    assert_eq!(alpha(&l, x, y), alpha(&r, l.w - 1 - x, y));
                }
            }
        }
    }

    fn alpha(b: &Bitmap, x: u32, y: u32) -> u8 {
        b.bgra[((y * b.w + x) * 4 + 3) as usize]
    }

    #[test]
    fn left_ear_is_filled_at_the_top_and_open_at_the_bottom_left() {
        let b = bitmap(16, (10, 10, 12), 240, true);
        assert!(
            alpha(&b, 15, 0) >= 235,
            "sudut atas dekat panel terisi penuh"
        );
        assert!(
            alpha(&b, 15, 8) >= 235,
            "tepi panel di tengah tinggi terisi penuh"
        );
        assert!(
            alpha(&b, 15, 15) < 200,
            "ujung bawah busur adalah batas lengkung (tidak terisi penuh)"
        );
        assert_eq!(alpha(&b, 0, 15), 0, "pusat lengkung kosong (ke arah luar)");
        assert!(alpha(&b, 2, 12) < 40);
    }

    #[test]
    fn right_ear_mirrors_the_left_one() {
        let l = bitmap(16, (10, 10, 12), 240, true);
        let r = bitmap(16, (10, 10, 12), 240, false);
        for y in 0..16 {
            for x in 0..16 {
                let d = alpha(&l, x, y) as i32 - alpha(&r, 15 - x, y) as i32;
                assert!(d.abs() <= 2, "({x},{y})");
            }
        }
    }

    #[test]
    fn pixels_are_premultiplied() {
        let b = bitmap(8, (200, 100, 50), 128, true);
        for px in b.bgra.chunks(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}

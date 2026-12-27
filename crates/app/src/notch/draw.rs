use azr_core::notch::glance::BatteryTint;
use azr_core::symbols::{self, Sym};
use azr_platform::text::{self, Style};
use azr_ui::gfx::Gfx;
use std::collections::HashMap;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionClip, CompositionDrawingSurface, CompositionStretch, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

pub const WHITE: [u8; 3] = [255, 255, 255];
/// Battery saver yellow, as on the dark menu bar.
pub const SAVER: [u8; 3] = [255, 196, 54];

#[derive(Clone, Copy)]
pub enum Anchor {
    Left,
    Center,
    Right,
}

/// Text sizes (dp) and weights the island's views draw with.
const VIEW_FONTS: [(f32, i32); 23] = [
    (9.0, 600),
    (9.5, 500),
    (10.0, 500),
    (10.5, 500),
    (11.0, 500),
    (11.0, 600),
    (11.5, 500),
    (11.5, 600),
    (12.0, 400),
    (12.0, 500),
    (12.0, 600),
    (12.5, 500),
    (12.5, 600),
    (13.0, 500),
    (13.0, 600),
    (13.5, 600),
    (13.5, 700),
    (14.0, 500),
    (14.0, 700),
    (15.0, 600),
    (16.0, 700),
    (18.0, 700),
    (30.0, 600),
];

/// Makes every island font once on a short-lived thread at startup. The first
/// text in a new size costs 10-15 ms; without this the first island opening
/// froze ~45 ms (measured with scripts/measure-smooth.ps1).
pub fn prewarm_fonts(dpi: f32) {
    let _ = std::thread::Builder::new()
        .name("azr-fontwarm".into())
        .spawn(move || {
            let styles: Vec<Style> = VIEW_FONTS
                .iter()
                .map(|&(size, weight)| Style {
                    px: (size * dpi).round() as i32,
                    weight,
                })
                .collect();
            text::prewarm(&styles, "Ag 09:41 Thứ Năm ·");
        });
}

/// A new text's pixels are drawn on a worker thread: GDI takes 8-16 ms for a
/// long new string (a song title), which froze the island while it opened.
/// The text's sprite is placed at once with an empty surface of the right
/// size and filled one frame later (`WM_TEXT_READY`).
pub const WM_TEXT_READY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 25;

struct TextJob {
    key: String,
    text: String,
    px: i32,
    weight: i32,
    w: i32,
    h: i32,
    rgb: [u8; 3],
}

static TEXT_TX: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<TextJob>>> =
    std::sync::OnceLock::new();
static TEXT_READY: std::sync::Mutex<Vec<(String, u32, u32, Vec<u8>)>> =
    std::sync::Mutex::new(Vec::new());
static TEXT_NOTIFY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The window told when worker-drawn text is ready (the island).
pub fn set_text_notify(hwnd: isize) {
    TEXT_NOTIFY.store(hwnd, std::sync::atomic::Ordering::Relaxed);
}

fn render_later(job: TextJob) {
    let tx = TEXT_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<TextJob>();
        let _ = std::thread::Builder::new()
            .name("azr-text".into())
            .spawn(move || {
                for j in rx {
                    let st = Style {
                        px: j.px,
                        weight: j.weight,
                    };
                    if let Some(bmp) = text::render(&j.text, &st, j.w, j.h) {
                        let px = recolor(&bmp.bgra, j.rgb);
                        TEXT_READY
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push((j.key, bmp.w, bmp.h, px));
                        let h = TEXT_NOTIFY.load(std::sync::atomic::Ordering::Relaxed);
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                Some(windows::Win32::Foundation::HWND(h as *mut _)),
                                WM_TEXT_READY,
                                windows::Win32::Foundation::WPARAM(0),
                                windows::Win32::Foundation::LPARAM(0),
                            );
                        }
                    }
                }
            });
        std::sync::Mutex::new(tx)
    });
    let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
}

pub struct Painter {
    pub comp: Compositor,
    pub gfx: Gfx,
    pub dpi: f32,
    cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
}

pub fn clip(comp: &Compositor, w: f32, h: f32, r: f32) -> windows_core::Result<CompositionClip> {
    let g = comp.CreateRoundedRectangleGeometry()?;
    g.SetSize(Vector2 { X: w, Y: h })?;
    g.SetCornerRadius(Vector2 { X: r, Y: r })?;
    let c = comp.CreateGeometricClip()?;
    c.SetGeometry(&g)?;
    windows_core::Interface::cast(&c)
}

fn recolor(b: &[u8], rgb: [u8; 3]) -> Vec<u8> {
    let mut out = b.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[0] = (rgb[2] as u32 * a / 255) as u8;
        px[1] = (rgb[1] as u32 * a / 255) as u8;
        px[2] = (rgb[0] as u32 * a / 255) as u8;
    }
    out
}

impl Painter {
    pub fn new(comp: Compositor, gfx: Gfx, dpi: f32) -> Painter {
        Painter {
            comp,
            gfx,
            dpi,
            cache: HashMap::new(),
        }
    }

    pub fn reset(&mut self, dpi: f32) {
        self.dpi = dpi;
        self.cache.clear();
    }

    /// `WM_TEXT_READY`: puts worker-drawn text into its waiting surfaces.
    pub fn fill_ready(&mut self) {
        let ready = std::mem::take(&mut *TEXT_READY.lock().unwrap_or_else(|e| e.into_inner()));
        for (key, w, h, px) in ready {
            if let Some((surf, sw, sh)) = self.cache.get(&key) {
                if *sw as u32 == w && *sh as u32 == h {
                    let _ = self.gfx.fill_surface(surf, w, h, &px);
                }
            }
        }
    }

    fn trim(&mut self) {
        if self.cache.len() > 160 {
            self.cache.clear();
        }
    }

    pub fn px(&self, dp: f32) -> f32 {
        dp * self.dpi
    }

    pub fn measure(&self, s: &str, size: f32, weight: i32) -> f32 {
        text::measure(
            s,
            &Style {
                px: (size * self.dpi).round() as i32,
                weight,
            },
        )
        .0 as f32
    }

    pub fn place(
        &self,
        parent: &ContainerVisual,
        s: &CompositionDrawingSurface,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        opacity: f32,
    ) -> Option<SpriteVisual> {
        let go = || -> windows_core::Result<SpriteVisual> {
            let brush = self.comp.CreateSurfaceBrushWithSurface(s)?;
            brush.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&brush)?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 {
                X: x.round(),
                Y: y.round(),
                Z: 0.0,
            })?;
            v.SetOpacity(opacity)?;
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        go().ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        parent: &ContainerVisual,
        s: &str,
        x: f32,
        y: f32,
        size: f32,
        weight: i32,
        rgb: [u8; 3],
        opacity: f32,
        anchor: Anchor,
        max_w: f32,
    ) -> f32 {
        let _span = crate::stall::Span::new("notch.draw.text");
        self.text_v(parent, s, x, y, size, weight, rgb, opacity, anchor, max_w)
            .0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_v(
        &mut self,
        parent: &ContainerVisual,
        s: &str,
        x: f32,
        y: f32,
        size: f32,
        weight: i32,
        rgb: [u8; 3],
        opacity: f32,
        anchor: Anchor,
        max_w: f32,
    ) -> (f32, Option<SpriteVisual>) {
        if s.is_empty() {
            return (0.0, None);
        }
        let px = (size * self.dpi).round() as i32;
        let st = Style { px, weight };
        let (tw, th) = text::measure(s, &st);
        let w = (tw + 2).min(max_w as i32).max(1);
        let key = format!("t|{px}|{weight}|{rgb:?}|{w}|{s}");
        let hit = self.cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                if th <= 0 {
                    return (0.0, None);
                }
                let blank = vec![0u8; (w * th * 4) as usize];
                let Ok(sf) = self.gfx.surface_from_bgra(w as u32, th as u32, &blank) else {
                    return (0.0, None);
                };
                self.trim();
                render_later(TextJob {
                    key: key.clone(),
                    text: s.to_owned(),
                    px,
                    weight,
                    w,
                    h: th,
                    rgb,
                });
                let v = (sf, w, th);
                self.cache.insert(key, v.clone());
                v
            }
        };
        let left = match anchor {
            Anchor::Left => x,
            Anchor::Center => x - w as f32 / 2.0,
            Anchor::Right => x - w as f32,
        };
        let v = self.place(parent, &surf, left, y, w as f32, h as f32, opacity);
        (w as f32, v)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_soft(
        &mut self,
        parent: &ContainerVisual,
        s: &str,
        x: f32,
        y: f32,
        size: f32,
        weight: i32,
        rgb: [u8; 3],
        opacity: f32,
        blur: f32,
    ) -> Option<SpriteVisual> {
        if s.is_empty() {
            return None;
        }
        let r = blur.round().max(0.0) as usize;
        let px = (size * self.dpi).round() as i32;
        let st = Style { px, weight };
        let (tw, th) = text::measure(s, &st);
        let key = format!("tb|{px}|{weight}|{rgb:?}|{r}|{s}");
        let hit = self.cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let bmp = text::render(s, &st, tw + 2, th)?;
                let (bw, bh) = (bmp.w as usize, bmp.h as usize);
                let (w, h) = (bw + 2 * r, bh + 2 * r);
                let src = recolor(&bmp.bgra, rgb);
                let mut out = vec![0u8; w * h * 4];
                for yy in 0..bh {
                    let d0 = ((yy + r) * w + r) * 4;
                    out[d0..d0 + bw * 4].copy_from_slice(&src[yy * bw * 4..(yy + 1) * bw * 4]);
                }
                azr_core::notch::typeset::box_blur(&mut out, w, h, r);
                let sf = self.gfx.surface_from_bgra(w as u32, h as u32, &out).ok()?;
                self.trim();
                let v = (sf, w as i32, h as i32);
                self.cache.insert(key, v.clone());
                v
            }
        };
        self.place(
            parent,
            &surf,
            x - r as f32,
            y - r as f32,
            w as f32,
            h as f32,
            opacity,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sym(
        &mut self,
        parent: &ContainerVisual,
        s: Sym,
        cx: f32,
        cy: f32,
        size: f32,
        rgb: [u8; 3],
        opacity: f32,
    ) {
        let _span = crate::stall::Span::new("notch.draw.sym");
        let n = (size * self.dpi).round().max(8.0) as u32;
        let key = format!("s|{s:?}|{n}|{rgb:?}");
        let hit = self.cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let data = symbols::render(s, n, rgb);
                let Some((cd, cw, ch)) = symbols::crop_ink(&data, n, n) else {
                    return;
                };
                let Ok(sf) = self.gfx.surface_from_bgra(cw, ch, &cd) else {
                    return;
                };
                self.trim();
                let v = (sf, cw as i32, ch as i32);
                self.cache.insert(key, v.clone());
                v
            }
        };
        self.place(
            parent,
            &surf,
            cx - w as f32 / 2.0,
            cy - h as f32 / 2.0,
            w as f32,
            h as f32,
            opacity,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        parent: &ContainerVisual,
        cx: f32,
        cy: f32,
        r: f32,
        w: f32,
        from: f32,
        to: f32,
        rgb: [u8; 3],
        alpha: u8,
    ) -> Option<(SpriteVisual, f32)> {
        let (rp, wp) = (r * self.dpi, w * self.dpi);
        let n = ((rp + wp) * 2.0).ceil() as u32 + 2;
        let key = format!("a|{n}|{rp:.1}|{wp:.1}|{from:.3}|{to:.3}|{rgb:?}|{alpha}");
        let hit = self.cache.get(&key).cloned();
        let surf = match hit {
            Some((s, _, _)) => s,
            None => {
                let data = azr_core::notch::download::arc_bitmap(n, rp, wp, from, to, rgb, alpha);
                let sf = self.gfx.surface_from_bgra(n, n, &data).ok()?;
                self.trim();
                self.cache.insert(key, (sf.clone(), n as i32, n as i32));
                sf
            }
        };
        let half = n as f32 / 2.0;
        self.place(parent, &surf, cx - half, cy - half, n as f32, n as f32, 1.0)
            .map(|v| (v, n as f32))
    }

    pub fn rect(
        &self,
        parent: &ContainerVisual,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        c: Color,
    ) -> Option<SpriteVisual> {
        let go = || -> windows_core::Result<SpriteVisual> {
            let v = self.comp.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetBrush(&self.comp.CreateColorBrushWithColor(c)?)?;
            if radius > 0.0 {
                v.SetClip(&clip(&self.comp, w, h, radius)?)?;
            }
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        go().ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn image(
        &self,
        parent: &ContainerVisual,
        s: &CompositionDrawingSurface,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Option<SpriteVisual> {
        let _span = crate::stall::Span::new("notch.draw.image");
        let go = || -> windows_core::Result<SpriteVisual> {
            let b = self.comp.CreateSurfaceBrushWithSurface(s)?;
            b.SetStretch(CompositionStretch::UniformToFill)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&b)?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            if radius > 0.0 {
                v.SetClip(&clip(&self.comp, w, h, radius)?)?;
            }
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        go().ok()
    }
}

impl Painter {
    pub fn battery(
        &mut self,
        parent: &ContainerVisual,
        x: f32,
        cy: f32,
        pct: u8,
        tint: BatteryTint,
    ) -> f32 {
        let (bw, bh) = (
            (24.0 * self.dpi).round() as u32,
            (11.0 * self.dpi).round() as u32,
        );
        let (rim, fill) = match tint {
            BatteryTint::Charging => (WHITE, [52, 199, 89]),
            BatteryTint::Low => (WHITE, [255, 69, 58]),
            BatteryTint::Saver => (SAVER, SAVER),
            BatteryTint::Plain => (WHITE, WHITE),
        };
        let key = format!("b|{bw}|{bh}|{pct}|{rim:?}|{fill:?}");
        let hit = self.cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let data = azr_core::logo::render_battery(bw, bh, pct, rim, fill);
                let Ok(s) = self.gfx.surface_from_bgra(bw, bh, &data) else {
                    return 0.0;
                };
                self.trim();
                let v = (s, bw as i32, bh as i32);
                self.cache.insert(key, v.clone());
                v
            }
        };
        self.place(
            parent,
            &surf,
            x,
            cy - h as f32 / 2.0,
            w as f32,
            h as f32,
            0.95,
        );
        w as f32
    }

    pub fn fit(&self, s: &str, size: f32, weight: i32, max: f32) -> String {
        if self.measure(s, size, weight) <= max {
            return s.to_string();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let t: String = chars.iter().collect::<String>().trim_end().to_string() + "\u{2026}";
            if self.measure(&t, size, weight) <= max {
                return t;
            }
        }
        String::new()
    }
}

pub fn white(a: u8) -> Color {
    Color {
        A: a,
        R: 255,
        G: 255,
        B: 255,
    }
}

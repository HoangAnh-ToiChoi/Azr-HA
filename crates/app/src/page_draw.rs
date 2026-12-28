//! What the pages that replace the Control Center panel share: where they sit,
//! how they open, and how their text, cards and sliders are drawn.

use crate::popup::Popup;
use crate::{controlcenter as cc, motion, prefs};
use azr_core::symbols::{self, Sym};
use azr_platform::text::{render, Style};
use azr_ui::gfx::Gfx;
use azr_ui::glass::{GlassParams, Tier};
use windows::Win32::Foundation::RECT;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionRoundedRectangleGeometry, CompositionStretch, Compositor,
    ContainerVisual, SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

/// Corner radius of the Control Center panel.
const CC_RADIUS: f32 = 22.0;

pub type Rect = (f32, f32, f32, f32);
pub type SliderParts = (
    SpriteVisual,
    CompositionRoundedRectangleGeometry,
    Vec<SpriteVisual>,
);

/// Scale, tallest allowed height and text colors of a page.
pub struct Frame {
    pub scale: f32,
    pub height_limit: i32,
    pub ink: [u8; 3],
    pub dim_ink: [u8; 3],
}

pub fn panel_top(monitor_top: i32, bar_height: i32, work_top: i32, work_bottom: i32) -> i32 {
    monitor_top
        .saturating_add(bar_height)
        .clamp(work_top, (work_bottom - 1).max(work_top))
}

/// Lower edge of a menu bar `bar_height` px tall on the screen of `work`.
pub fn bar_bottom(work: RECT, bar_height: i32) -> i32 {
    panel_top(monitor_top(work), bar_height, work.top, work.bottom)
}

fn monitor_top(work: RECT) -> i32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: work.left,
                y: work.top,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcMonitor.top
        } else {
            work.top
        }
    }
}

/// Colours and unscaled corner radius of everything opened from Control Center.
pub fn background() -> (azr_core::settings::Look, f32) {
    let style = prefs::get().control_center_style();
    if let Some(look) = prefs::theme_panel() {
        return (look, CC_RADIUS);
    }
    let look = azr_core::settings::page_look(
        style,
        prefs::look(prefs::Role::Themed),
        prefs::look(prefs::Role::Dark),
    );
    let radius = if style == 0 {
        azr_core::controls::QUICK_PANEL_RADIUS
    } else {
        CC_RADIUS
    };
    (look, radius)
}

/// Put the page under the menu bar on the right. `size` is its first height and
/// the least height it needs, both unscaled.
pub fn place(popup: &mut Popup, work: RECT, top: i32, dpi: f32, size: (f32, f32)) -> Option<Frame> {
    let margin = (12.0 * dpi).ceil() as i32;
    let side_gap = (azr_core::controls::POPUP_EDGE_GAP * dpi).round() as i32;
    let y = bar_bottom(work, top);
    let height_limit = (work.bottom - y - margin).max(1);
    let scale = dpi
        .min(
            (work.right - work.left - side_gap * 2).max(1) as f32
                / azr_core::controls::QUICK_PANEL_WIDTH,
        )
        .min(height_limit as f32 / size.1);
    let width = (azr_core::controls::QUICK_PANEL_WIDTH * scale)
        .round()
        .max(1.0) as i32;
    let height = (size.0 * scale).round().max(1.0) as i32;
    let x = azr_core::controls::popup_x(work.left, work.right, width, 0, dpi);
    let tier = prefs::shared_tier();
    let style = prefs::get().control_center_style();
    if !popup.is_visible() {
        prefs::sense_behind(x, y, width, height);
    }
    let (look, radius) = background();
    let radius = radius * scale;
    let ink = azr_core::settings::panel_ink(look.dark);
    let dim_ink = azr_core::settings::panel_muted_ink(look.dark);
    let mut glass = prefs::apply(
        GlassParams::dark((width as f32, height as f32), radius),
        &look,
    );
    if tier == Tier::Full && style == 0 {
        glass.tint.A = glass.tint.A.max(azr_core::settings::READABLE_PANEL_ALPHA);
        glass.blur_sigma = glass.blur_sigma.min(12.0);
    }
    let _ = popup.panel.set_params(glass);
    let _ = popup.panel.set_tier(tier);
    let _ = popup.panel.set_radius(radius);
    if popup.set_rect(x, y, width, height).is_err() {
        return None;
    }
    Some(Frame {
        scale,
        height_limit,
        ink,
        dim_ink,
    })
}

/// Where a page grows from and shrinks to, how small it starts and how far it
/// overshoots: like the Control Center panel, out of its top right corner.
/// The classic style keeps its bounce from the middle.
pub fn motion_of(width: f32, scale: f32) -> (Vector3, f32, f32) {
    let (x, from, over) = if prefs::get().control_center_style() == 0 {
        (width / 2.0, 0.92, 1.02)
    } else {
        (width - 24.0 * scale, 0.95, 1.0)
    };
    (
        Vector3 {
            X: x,
            Y: 0.0,
            Z: 0.0,
        },
        from,
        over,
    )
}

/// Pop the page in and close it (`close_msg`) on a click outside.
pub fn reveal(comp: &Compositor, popup: &Popup, close_msg: u32) {
    let (center, from, over) = motion_of(popup.rect.2 as f32, prefs::ui_scale());
    let _ = motion::pop_in(
        comp,
        popup.root(),
        center,
        from,
        over,
        0,
        motion::CC_OPEN_MS,
    );
    popup.show_active();
    popup.raise();
    crate::panel_shadow::show(
        comp,
        popup.hwnd,
        0,
        popup.panel.radius(),
        prefs::ui_scale() * popup.dpi(),
    );
    let (x, y, width, height) = popup.rect;
    azr_platform::input::begin_dismiss(
        (x, y, x + width, y + height),
        popup.hwnd.0 as isize,
        close_msg,
    );
}

pub trait Paint {
    fn comp(&self) -> &Compositor;
    fn gfx(&self) -> &Gfx;
    fn scale(&self) -> f32;
    fn ink(&self) -> [u8; 3];

    fn shape(
        &self,
        parent: &ContainerVisual,
        r: Rect,
        radius: f32,
        alpha: u8,
        rgb: [u8; 3],
    ) -> Option<SpriteVisual> {
        let v = self.comp().CreateSpriteVisual().ok()?;
        let color = Color {
            A: alpha,
            R: rgb[0],
            G: rgb[1],
            B: rgb[2],
        };
        let brush = self.comp().CreateColorBrushWithColor(color).ok()?;
        v.SetBrush(&brush).ok()?;
        v.SetSize(Vector2 { X: r.2, Y: r.3 }).ok()?;
        v.SetOffset(Vector3 {
            X: r.0,
            Y: r.1,
            Z: 0.0,
        })
        .ok()?;
        let geometry = self.comp().CreateRoundedRectangleGeometry().ok()?;
        geometry.SetSize(Vector2 { X: r.2, Y: r.3 }).ok()?;
        geometry
            .SetCornerRadius(Vector2 {
                X: radius,
                Y: radius,
            })
            .ok()?;
        let clip = self.comp().CreateGeometricClip().ok()?;
        clip.SetGeometry(&geometry).ok()?;
        v.SetClip(&clip).ok()?;
        parent.Children().ok()?.InsertAtTop(&v).ok()?;
        Some(v)
    }

    fn slider_fill(
        &self,
        parent: &ContainerVisual,
        r: Rect,
        radius: f32,
    ) -> Option<(SpriteVisual, CompositionRoundedRectangleGeometry)> {
        let v = self.comp().CreateSpriteVisual().ok()?;
        v.SetBrush(
            &self
                .comp()
                .CreateColorBrushWithColor(Color {
                    A: 240,
                    R: self.ink()[0],
                    G: self.ink()[1],
                    B: self.ink()[2],
                })
                .ok()?,
        )
        .ok()?;
        v.SetSize(Vector2 { X: r.2, Y: r.3 }).ok()?;
        v.SetOffset(Vector3 {
            X: r.0,
            Y: r.1,
            Z: 0.0,
        })
        .ok()?;
        let geometry = self.comp().CreateRoundedRectangleGeometry().ok()?;
        geometry.SetSize(Vector2 { X: r.2, Y: r.3 }).ok()?;
        geometry
            .SetCornerRadius(Vector2 {
                X: radius,
                Y: radius,
            })
            .ok()?;
        let clip = self.comp().CreateGeometricClip().ok()?;
        clip.SetGeometry(&geometry).ok()?;
        v.SetClip(&clip).ok()?;
        parent.Children().ok()?.InsertAtTop(&v).ok()?;
        Some((v, geometry))
    }

    fn image(
        &self,
        parent: &ContainerVisual,
        surface: &CompositionDrawingSurface,
        r: Rect,
    ) -> Option<SpriteVisual> {
        let draw = || -> windows::core::Result<SpriteVisual> {
            let brush = self.comp().CreateSurfaceBrushWithSurface(surface)?;
            brush.SetStretch(CompositionStretch::Uniform)?;
            let v = self.comp().CreateSpriteVisual()?;
            v.SetBrush(&brush)?;
            v.SetSize(Vector2 { X: r.2, Y: r.3 })?;
            v.SetOffset(Vector3 {
                X: r.0,
                Y: r.1,
                Z: 0.0,
            })?;
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        draw().ok()
    }

    fn text(
        &self,
        parent: &ContainerVisual,
        value: &str,
        size: f32,
        weight: i32,
        color: [u8; 3],
        r: Rect,
    ) -> Option<SpriteVisual> {
        let px = (size * self.scale()).round().max(1.0) as i32;
        let style = Style { px, weight };
        let (w, h) = (r.2.max(1.0) as i32, r.3.max(1.0) as i32);
        self.ink_text(parent, render(value, &style, w, h)?, color, r)
    }

    /// Text that must not stay in memory: `render` remembers what it drew.
    fn secret_text(
        &self,
        parent: &ContainerVisual,
        value: &str,
        size: f32,
        weight: i32,
        r: Rect,
    ) -> Option<SpriteVisual> {
        let px = (size * self.scale()).round().max(1.0) as i32;
        let style = Style { px, weight };
        let (w, h) = (r.2.max(1.0) as i32, r.3.max(1.0) as i32);
        let bitmap =
            azr_platform::text::render_face(value, &style, azr_platform::text::text_face(), w, h)?;
        self.ink_text(parent, bitmap, self.ink(), r)
    }

    /// Width of a text on one line.
    fn text_width(&self, value: &str, size: f32, weight: i32) -> f32 {
        let px = (size * self.scale()).round().max(1.0) as i32;
        azr_platform::text::measure(value, &Style { px, weight }).0 as f32
    }

    fn ink_text(
        &self,
        parent: &ContainerVisual,
        bitmap: azr_platform::icons::Bitmap,
        color: [u8; 3],
        r: Rect,
    ) -> Option<SpriteVisual> {
        let (w, h) = (bitmap.w as f32, bitmap.h as f32);
        let surface = self.ink_surface(bitmap, color)?;
        self.image(parent, &surface, (r.0, r.1, w, h))
    }

    /// A text bitmap in `color`, ready to be shown.
    fn ink_surface(
        &self,
        mut bitmap: azr_platform::icons::Bitmap,
        color: [u8; 3],
    ) -> Option<CompositionDrawingSurface> {
        for pixel in bitmap.bgra.chunks_exact_mut(4) {
            let alpha = pixel[3] as u32;
            pixel[0] = (color[2] as u32 * alpha / 255) as u8;
            pixel[1] = (color[1] as u32 * alpha / 255) as u8;
            pixel[2] = (color[0] as u32 * alpha / 255) as u8;
        }
        self.gfx()
            .surface_from_bgra(bitmap.w, bitmap.h, &bitmap.bgra)
            .ok()
    }

    /// Thin line around a card, like the edge of a Control Center tile.
    fn outline(&self, parent: &ContainerVisual, r: Rect, radius: f32) {
        let draw = || -> windows::core::Result<()> {
            let line = self.scale().max(1.0);
            let geometry = self.comp().CreateRoundedRectangleGeometry()?;
            geometry.SetOffset(Vector2 {
                X: line / 2.0,
                Y: line / 2.0,
            })?;
            geometry.SetSize(Vector2 {
                X: r.2 - line,
                Y: r.3 - line,
            })?;
            geometry.SetCornerRadius(Vector2 {
                X: radius,
                Y: radius,
            })?;
            let [red, green, blue] = self.ink();
            let edge = self.comp().CreateSpriteShapeWithGeometry(&geometry)?;
            edge.SetStrokeBrush(&self.comp().CreateColorBrushWithColor(Color {
                A: 28,
                R: red,
                G: green,
                B: blue,
            })?)?;
            edge.SetStrokeThickness(line)?;
            let v = self.comp().CreateShapeVisual()?;
            v.SetSize(Vector2 { X: r.2, Y: r.3 })?;
            v.SetOffset(Vector3 {
                X: r.0,
                Y: r.1,
                Z: 0.0,
            })?;
            v.Shapes()?.Append(&edge)?;
            parent.Children()?.InsertAtTop(&v)
        };
        let _ = draw();
    }

    /// An open ring that keeps turning: work is going on.
    fn spinner(&self, parent: &ContainerVisual, r: Rect, rgb: [u8; 3]) {
        let draw = || -> windows::core::Result<()> {
            let line = 2.2 * self.scale();
            let ring = self.comp().CreateEllipseGeometry()?;
            let half = r.2 / 2.0;
            ring.SetCenter(Vector2 { X: half, Y: half })?;
            ring.SetRadius(Vector2 {
                X: half - line,
                Y: half - line,
            })?;
            ring.SetTrimEnd(0.7)?;
            let stroke = self.comp().CreateSpriteShapeWithGeometry(&ring)?;
            stroke.SetStrokeBrush(&self.comp().CreateColorBrushWithColor(Color {
                A: 255,
                R: rgb[0],
                G: rgb[1],
                B: rgb[2],
            })?)?;
            stroke.SetStrokeThickness(line)?;
            let v = self.comp().CreateShapeVisual()?;
            v.SetSize(Vector2 { X: r.2, Y: r.2 })?;
            v.SetOffset(Vector3 {
                X: r.0,
                Y: r.1,
                Z: 0.0,
            })?;
            v.Shapes()?.Append(&stroke)?;
            parent.Children()?.InsertAtTop(&v)?;
            motion::spin(self.comp(), &v, r.2, 0.0)
        };
        let _ = draw();
    }

    fn symbol(&self, parent: &ContainerVisual, sym: Sym, r: Rect) {
        self.symbol_in(parent, sym, r, self.ink());
    }

    fn symbol_in(&self, parent: &ContainerVisual, sym: Sym, r: Rect, color: [u8; 3]) {
        let px = r.2.round().max(1.0) as u32;
        if let Ok(surface) = self
            .gfx()
            .surface_from_bgra(px, px, &symbols::render(sym, px, color))
        {
            let _ = self.image(parent, &surface, r);
        }
    }

    fn button(&self, parent: &ContainerVisual, sym: Sym, r: Rect) {
        let _ = self.shape(parent, r, r.3 / 2.0, 45, self.ink());
        let size = 17.0 * self.scale();
        self.symbol(
            parent,
            sym,
            (
                r.0 + (r.2 - size) / 2.0,
                r.1 + (r.3 - size) / 2.0,
                size,
                size,
            ),
        );
    }

    /// Rail, fill and knob of a slider standing at `level`.
    fn slider_parts(
        &self,
        parent: &ContainerVisual,
        track: Rect,
        level: f32,
    ) -> Option<SliderParts> {
        let s = self.scale();
        let th = 10.0 * s;
        let y = track.1 + (track.3 - th) / 2.0;
        let r = (track.0, y, track.2, th);
        let _ = self.shape(parent, r, th / 2.0, 45, self.ink());
        let (fill, fill_clip) = self.slider_fill(parent, r, th / 2.0)?;
        let (kw, kh) = (cc::KNOB.0 * s, cc::KNOB.1 * s);
        let thumb: Vec<_> = [-1.0, 0.0, 1.5]
            .into_iter()
            .zip(cc::DROP_IDLE)
            .filter_map(|(inset, c)| {
                let inset = inset * s;
                let h = kh - 2.0 * inset;
                self.shape(
                    parent,
                    (r.0, r.1, kw - 2.0 * inset, h),
                    h / 2.0,
                    c.A,
                    [c.R, c.G, c.B],
                )
            })
            .collect();
        cc::place_slider(&fill, &fill_clip, &thumb, track, level, s);
        Some((fill, fill_clip, thumb))
    }
}

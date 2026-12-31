//! Picture of the Alt+Tab panel next to a game, drawn without the graphics
//! card: `azr_core::panel_paint` for the shapes, icons and text on top.

use azr_core::panel_paint::{self, Canvas, Rect};
use azr_platform::icons::{self, Bitmap};
use azr_platform::text::{self, Style};

const ICON: f32 = 48.0;
const TITLE_PX: f32 = 12.0;
const LETTER_PX: f32 = 40.0;

pub struct Card {
    pub title: String,
    pub icon: Option<Bitmap>,
}

pub struct Picture {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
    /// Each card in screen coordinates (x, y, w, h), for the mouse.
    pub cards: Vec<(i32, i32, i32, i32)>,
}

/// Icon size to load.
pub fn icon_px(dpi: f32) -> i32 {
    (ICON * dpi).round() as i32
}

/// The panel on a screen of this size whose top left is (0, 0).
pub fn panel(
    cards: &[Card],
    selected: Option<usize>,
    screen: (i32, i32),
    dpi: f32,
    light: bool,
) -> Picture {
    let frame = panel_paint::frame(cards.len(), screen, dpi);
    let mut canvas = panel_paint::paint(&frame, selected, light);
    let d = frame.scale;
    let ink = if light { 0xF217_2A44 } else { 0xF2FF_FFFF };
    for ((card, &at), &title) in cards.iter().zip(&frame.cards).zip(&frame.titles) {
        match &card.icon {
            Some(icon) => picture(&mut canvas, at, icon, icon_px(d)),
            None => letter(&mut canvas, at, &card.title, d),
        }
        let style = Style {
            px: (TITLE_PX * d).round().max(1.0) as i32,
            weight: 600,
        };
        line(&mut canvas, title, &card.title, &style, ink);
    }
    let (x, y, w, h) = frame.panel;
    Picture {
        x,
        y,
        w,
        h,
        pixels: canvas.pixels,
        cards: frame
            .cards
            .iter()
            .map(|c| (x + c.0, y + c.1, c.2, c.3))
            .collect(),
    }
}

/// Centered in the card.
fn picture(canvas: &mut Canvas, card: Rect, icon: &Bitmap, px: i32) {
    let px = px.max(1) as u32;
    let smaller;
    // Copied only when it has to shrink: this runs on every Tab.
    let icon = if icon.w > px || icon.h > px {
        smaller = icons::fit(icon.clone(), px);
        &smaller
    } else {
        icon
    };
    let x = card.0 + (card.2 - icon.w as i32) / 2;
    let y = card.1 + (card.3 - icon.h as i32) / 2;
    canvas.image(x, y, icon.w, icon.h, &icon.bgra);
}

fn letter(canvas: &mut Canvas, card: Rect, title: &str, d: f32) {
    let Some(first) = title.trim().chars().next() else {
        return;
    };
    let style = Style {
        px: (LETTER_PX * d).round().max(1.0) as i32,
        weight: 600,
    };
    line(
        canvas,
        card,
        &first.to_uppercase().to_string(),
        &style,
        0xFFFF_FFFF,
    );
}

/// One line centered in `area`, cut with an ellipsis when too long.
fn line(canvas: &mut Canvas, area: Rect, words: &str, style: &Style, color: u32) {
    // A window title may be thousands of characters, or have line breaks.
    let words: String = words
        .chars()
        .take(120)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if words.is_empty() {
        return;
    }
    let (w, h) = text::measure(&words, style);
    let w = (w + 2).min(area.2);
    // Taller than the area is fine: the line stays centered on it.
    if let Some(bitmap) = text::render(&words, style, w, h) {
        let x = area.0 + (area.2 - w) / 2;
        let y = area.1 + (area.3 - h) / 2;
        canvas.mask(x, y, bitmap.w, bitmap.h, &bitmap.bgra, color);
    }
}

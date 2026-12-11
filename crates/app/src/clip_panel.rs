//! Win+V clipboard history as a small, draggable panel (see `core::clip_panel` for the rules).
//! Declared from `spotlight.rs`; uses its private `Spot`, `Geo` and `HitKind`.

use azr_core::clip_panel as rules;

use super::{hit, Geo, HitKind, RKind, Row, Spot};
use crate::prefs;
use azr_platform::clipboard;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, HTCAPTION};
use windows::UI::Color;
use windows::UI::Composition::{CompositionDrawingSurface, ContainerVisual};

/// Top-left of the panel where the user last dropped it (this session only).
static LAST: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// Panel geometry for `Spot::create`; `win` is relative to `work` (the caller adds its origin back).
pub(super) fn geo(dpi: f32, work: RECT) -> Geo {
    let size = rules::clip_panel_size(dpi);
    let last = *LAST.lock().unwrap_or_else(|e| e.into_inner());
    let work_of_last = last.map_or(work, |(x, y)| {
        crate::popup::work_area_at(POINT {
            x: x + size.0 / 2,
            y: y + size.1 / 2,
        })
    });
    let rect = |w: RECT| (w.left, w.top, w.right, w.bottom);
    let at = rules::reopen_rect(last, size, rect(work_of_last), rect(work), 0);
    let h = rules::header_height(dpi) as f32;
    Geo {
        h,
        ws: size.0 as f32,
        cap: size.0 as f32,
        btn: h,
        gap: 0.0,
        gw: size.0 as f32,
        max_h: size.1 as f32,
        win: (at.0 - work.left, at.1 - work.top, size.0, size.1),
    }
}

/// Remember where a drag ended so the next Win+V opens there.
pub(super) fn remember(hwnd: HWND) {
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((r.left, r.top));
    }
}

/// Header area that is not a button acts as the title bar, so Windows runs the move loop.
pub(super) fn nc_hit(s: &Spot, hwnd: HWND, lp: LPARAM) -> Option<LRESULT> {
    if !s.clip_panel {
        return None;
    }
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    let x = ((lp.0 as i16) as i32 - r.left) as f32;
    let y = (((lp.0 >> 16) as i16) as i32 - r.top) as f32;
    let on_button = s.hits.iter().any(|(rc, k)| {
        matches!(k, HitKind::More | HitKind::MoreItem | HitKind::Close) && hit(*rc, x, y)
    });
    (y >= 0.0 && y < s.geo.h && !on_button).then_some(LRESULT(HTCAPTION as isize))
}

/// Small × in the header, left of the "more" button.
pub(super) fn close_button(
    s: &mut Spot,
    body: &ContainerVisual,
    w: f32,
    cy: f32,
    d: f32,
    fg: [u8; 3],
) {
    let r = (w - 80.0 * d, cy - 14.0 * d, 28.0 * d, 28.0 * d);
    let tint = Color {
        A: 26,
        R: fg[0],
        G: fg[1],
        B: fg[2],
    };
    s.rect(body, r, 14.0 * d, tint);
    s.glyph(body, "\u{E711}", r.0 + 14.0 * d, cy, 12.0 * d, fg, 0.85);
    s.hits.push((r, HitKind::Close));
}

/// The panel floats over busy windows, so it uses an almost opaque dark card with light text.
pub(super) fn readable(look: azr_core::settings::Look) -> azr_core::settings::Look {
    crate::prefs::clipboard_panel_look(look)
}

/// Rows of an image start with this; the rest is the image id in `clipboard::images()`.
const IMG_PREFIX: &str = "\u{1}img:";
const PREVIEW_LINES: usize = 3;
const PREVIEW_CHARS: usize = 120;

fn image_id(path: &str) -> Option<u64> {
    path.strip_prefix(IMG_PREFIX)?.parse().ok()
}

/// Clipboard rows (text and pictures, newest first) for the search box text `q`.
/// Pictures have no text, so they only show while the box is empty.
pub(super) fn fill(s: &mut Spot, q: &str) {
    let ql = q.to_lowercase();
    let meta = |kind: &str, at| {
        format!(
            "{} \u{00B7} {} {}",
            kind,
            prefs::tr("Copied"),
            super::clip_time(at)
        )
    };
    let mut rows: Vec<(i64, Row)> = Vec::new();
    for e in clipboard::history() {
        if ql.is_empty() || e.text.to_lowercase().contains(&ql) {
            let row = Row {
                kind: RKind::Clip,
                title: e.text.lines().next().unwrap_or("").trim().to_string(),
                sub: meta(prefs::tr("text"), e.at),
                path: e.text,
            };
            rows.push((e.at, row));
        }
    }
    let images = clipboard::images();
    let kind = if prefs::tr("text") == "text" {
        "image"
    } else {
        "h\u{00EC}nh \u{1EA3}nh"
    };
    let alive: Vec<String> = images
        .iter()
        .map(|i| format!("{IMG_PREFIX}{}", i.id))
        .collect();
    s.thumb_surf
        .retain(|k, _| !k.starts_with(IMG_PREFIX) || alive.contains(k));
    if ql.is_empty() {
        for (i, path) in images.iter().zip(alive) {
            let row = Row {
                kind: RKind::Clip,
                title: String::new(),
                sub: meta(kind, i.at),
                path,
            };
            rows.push((i.at, row));
        }
    }
    rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    s.rows.extend(rows.into_iter().map(|(_, r)| r));
}

/// Puts the row's content back on the clipboard (a picture or text).
pub(super) fn copy(path: &str) -> bool {
    match image_id(path) {
        Some(id) => clipboard::copy_image(id),
        None => clipboard::copy_text(path),
    }
}

/// Replaces the clipboard, restores the window that was focused before Quick Search,
/// then sends Ctrl+V. If focus cannot be restored, the content still remains copied.
pub(super) fn paste(path: &str, target: isize) {
    if !copy(path) {
        azr_platform::log::line("clipboard", "selected item could not be copied");
        return;
    }
    if !azr_platform::wins::focus::is_alive(target)
        || !azr_platform::wins::focus::force_foreground(target)
        || azr_platform::wins::focus::foreground() != target
    {
        azr_platform::log::line("clipboard", "copied item; paste target unavailable");
        return;
    }
    if !azr_platform::keys::paste() {
        azr_platform::log::line("clipboard", "copied item; Ctrl+V input was not accepted");
    }
}

/// Height of a row: clipboard rows follow their content, every other row is `base`.
pub(super) fn row_h(row: &Row, d: f32, base: f32) -> f32 {
    if row.kind != RKind::Clip {
        return base;
    }
    let lines = rules::preview_lines(&row.path, PREVIEW_LINES, PREVIEW_CHARS).len();
    rules::row_height_dp(lines, image_id(&row.path).is_some()) * d
}

/// Draws one clipboard row: up to three lines of text (or the thumbnail) and the dim meta line.
pub(super) fn draw_row(
    s: &mut Spot,
    area: &ContainerVisual,
    row: &Row,
    meta: &str,
    (w, ry): (f32, f32),
    fg: [u8; 3],
) {
    let d = s.dpi;
    let left = 22.0 * d;
    let max_w = w - left - 64.0 * d;
    let px = |v: f32| (v * d).round() as i32;
    // Card behind the row, lighter than the panel: ~9% of fg on dark, ~5% on light.
    let light_text = fg.iter().map(|c| *c as u32).sum::<u32>() > 384;
    let h = row_h(row, d, 0.0);
    s.rect(
        area,
        (8.0 * d, ry + 2.0 * d, w - 16.0 * d, h - 6.0 * d),
        10.0 * d,
        tint(fg, if light_text { 24 } else { 13 }),
    );
    if image_id(&row.path).is_some() {
        let h = rules::row_height_dp(1, true) * d;
        let (bw, bh) = (96.0 * d, 68.0 * d);
        let cy = ry + (h - 2.0 * d) / 2.0;
        s.rect(area, (left, cy - bh / 2.0, bw, bh), 6.0 * d, tint(fg, 22));
        if let Some((surf, iw, ih)) = thumb(s, &row.path) {
            let k = (bw / iw as f32).min(bh / ih as f32);
            let (tw, th) = (iw as f32 * k, ih as f32 * k);
            s.sprite(
                area,
                &surf,
                left + (bw - tw) / 2.0,
                cy - th / 2.0,
                tw,
                th,
                1.0,
            );
        }
        let x = left + bw + 14.0 * d;
        s.text(area, meta, x, cy, px(12.0), 400, fg, 0.72, w - x - 64.0 * d);
        return;
    }
    let lines = rules::preview_lines(&row.path, PREVIEW_LINES, PREVIEW_CHARS);
    for (i, line) in lines.iter().enumerate() {
        let cy = ry + (18.0 + 20.0 * i as f32) * d;
        s.text(area, line, left, cy, px(16.0), 500, fg, 1.0, max_w);
    }
    let cy = ry + (17.0 + 20.0 * lines.len().max(1) as f32) * d;
    s.text(area, meta, left, cy, px(11.0), 400, fg, 0.68, max_w);
}

fn tint(fg: [u8; 3], a: u8) -> Color {
    Color {
        A: a,
        R: fg[0],
        G: fg[1],
        B: fg[2],
    }
}

/// GPU copy of an image row's thumbnail, made once and kept in `thumb_surf`.
fn thumb(s: &mut Spot, path: &str) -> Option<(CompositionDrawingSurface, u32, u32)> {
    if !s.thumb_surf.contains_key(path) {
        let id = image_id(path)?;
        let img = clipboard::images().into_iter().find(|i| i.id == id)?;
        let surf = s.gfx.surface_from_bgra(img.w, img.h, &img.thumb).ok()?;
        s.thumb_surf.insert(path.to_string(), (surf, img.w, img.h));
    }
    s.thumb_surf.get(path).cloned()
}

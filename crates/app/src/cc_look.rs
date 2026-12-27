//! Control Center look for `cc_style` 1..3: the active look, dark-ink mapping
//! and tile tint. The numbers live in `azr_core::controls::cc_look`.

use azr_core::controls::{cc_look, CcLook};
use azr_core::settings::Look;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static STYLE: AtomicU8 = AtomicU8::new(0);
static DARK_INK: AtomicBool = AtomicBool::new(false);
static ON_ACCENT: AtomicBool = AtomicBool::new(false);

pub fn current() -> CcLook {
    cc_look(crate::prefs::get().control_center_style())
}

/// Remembers the look used for drawing; true when the style changed since the last call.
pub fn activate(style: u8) -> bool {
    DARK_INK.store(cc_look(style).light_text, Ordering::Relaxed);
    STYLE.swap(style, Ordering::Relaxed) != style
}

/// Near-white text/icons become dark on the light panel.
pub fn ink(rgb: [u8; 3]) -> [u8; 3] {
    azr_core::controls::cc_ink(
        DARK_INK.load(Ordering::Relaxed),
        rgb,
        ON_ACCENT.load(Ordering::Relaxed),
    )
}

/// Draw `f` with white left white (icons sitting on an accent-coloured active tile).
pub fn on_accent<R>(accent: bool, f: impl FnOnce() -> R) -> R {
    ON_ACCENT.store(accent, Ordering::Relaxed);
    let r = f();
    ON_ACCENT.store(false, Ordering::Relaxed);
    r
}

/// Tile glass for the solid and light styles (style 1 keeps the plain dark glass).
pub fn tile_look(look: &mut Look, style: u8) {
    match style {
        2 => {
            look.tint = [40, 255, 255, 255];
            look.solid = [255, 52, 52, 52];
        }
        3 => {
            look.dark = false;
            look.tint = [200, 255, 255, 255];
            look.solid = [255, 255, 255, 255];
        }
        _ => {}
    }
}

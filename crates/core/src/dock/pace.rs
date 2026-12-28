//! How fast the Dock's icons answer the mouse.

/// Damping and period (ms) of the spring that raises the icons when the mouse
/// comes in and lowers them when it leaves. The magnification itself has no
/// spring: it sits exactly under the mouse. These are the values of vip pro 6,
/// whose Dock kept up with the hand; slower ones left the icons behind.
pub const RISE: (f32, u32) = (0.72, 85);

/// Share of its full size an icon has reached `ms` after the mouse came in.
pub fn risen(ms: f32) -> f32 {
    let (damping, period) = RISE;
    let w = std::f32::consts::TAU / period as f32;
    let wd = w * (1.0 - damping * damping).sqrt();
    let fade = (-damping * w * ms).exp();
    1.0 - fade * ((wd * ms).cos() + damping * w / wd * (wd * ms).sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweeping_quickly_over_the_dock_still_finds_the_icons_grown() {
        assert!(risen(40.0) > 0.9, "only {} after 40 ms", risen(40.0));
    }

    #[test]
    fn the_icons_hardly_bounce_past_their_size() {
        assert!((0..400).all(|ms| risen(ms as f32) < 1.05));
        assert!(risen(0.0).abs() < 0.001);
    }
}

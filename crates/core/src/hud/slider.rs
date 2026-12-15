pub fn value_at(pos: f32, start: f32, len: f32, inverted: bool) -> f32 {
    if len <= 0.0 {
        return 0.0;
    }
    let f = ((pos - start) / len).clamp(0.0, 1.0);
    if inverted {
        1.0 - f
    } else {
        f
    }
}

/// Map the pointer using the same travel range as a slider with a thumb.
/// `len` is the track length, while `thumb` is the thumb length along that axis.
pub fn value_at_thumb(pos: f32, start: f32, len: f32, thumb: f32, inverted: bool) -> f32 {
    let travel = (len - thumb).max(1.0);
    let value = ((pos - start - thumb / 2.0) / travel).clamp(0.0, 1.0);
    if inverted {
        1.0 - value
    } else {
        value
    }
}

pub fn pos_of(v: f32, start: f32, len: f32, inverted: bool) -> f32 {
    let v = v.clamp(0.0, 1.0);
    start + len * if inverted { 1.0 - v } else { v }
}

pub fn percent(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// Centre of a horizontal knob on a track: the knob never leaves the track,
/// so the centre travels `len - knob` starting half a knob in.
pub fn knob_center(start: f32, len: f32, knob: f32, frac: f32) -> f32 {
    start + knob / 2.0 + (len - knob).max(0.0) * frac.clamp(0.0, 1.0)
}

/// "42%" text shared by the HUD and the Control Center sliders.
pub fn percent_label(v: f32) -> String {
    format!("{}%", percent(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cc_sound_slider_opens_at_the_current_volume() {
        // Track 200 wide, knob 42: volume 50% puts the knob in the middle,
        // 0% hugs the left end, 100% the right end (never past the track).
        assert_eq!(knob_center(10.0, 200.0, 42.0, 0.5), 110.0);
        assert_eq!(knob_center(10.0, 200.0, 42.0, 0.0), 31.0);
        assert_eq!(knob_center(10.0, 200.0, 42.0, 1.0), 189.0);
        assert_eq!(knob_center(10.0, 200.0, 42.0, 7.0), 189.0);
        // Round trip with the pointer mapping used while dragging.
        let c = knob_center(10.0, 200.0, 42.0, 0.3);
        assert!((value_at_thumb(c, 10.0, 200.0, 42.0, false) - 0.3).abs() < 1e-5);
        // Track narrower than the knob does not go negative.
        assert_eq!(knob_center(0.0, 20.0, 42.0, 1.0), 21.0);
    }

    #[test]
    fn percent_label_rounds_like_the_hud() {
        assert_eq!(percent_label(0.0), "0%");
        assert_eq!(percent_label(0.756), "76%");
        assert_eq!(percent_label(0.994), "99%");
        assert_eq!(percent_label(1.5), "100%");
        assert_eq!(percent_label(-1.0), "0%");
    }

    #[test]
    fn horizontal_maps_and_clamps() {
        assert_eq!(value_at(50.0, 0.0, 100.0, false), 0.5);
        assert_eq!(value_at(-30.0, 0.0, 100.0, false), 0.0);
        assert_eq!(value_at(400.0, 0.0, 100.0, false), 1.0);
    }

    #[test]
    fn vertical_is_inverted_so_top_is_full() {
        assert_eq!(value_at(0.0, 0.0, 200.0, true), 1.0);
        assert_eq!(value_at(200.0, 0.0, 200.0, true), 0.0);
        assert_eq!(value_at(50.0, 0.0, 200.0, true), 0.75);
    }

    #[test]
    fn position_and_value_round_trip() {
        for inv in [false, true] {
            for v in [0.0, 0.25, 0.6, 1.0] {
                let p = pos_of(v, 10.0, 120.0, inv);
                assert!((value_at(p, 10.0, 120.0, inv) - v).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn degenerate_track_is_safe() {
        assert_eq!(value_at(5.0, 0.0, 0.0, false), 0.0);
        assert_eq!(percent(0.756), 76);
        assert_eq!(percent(2.0), 100);
    }

    #[test]
    fn thumb_travel_matches_control_center_at_both_ends_and_midpoint() {
        assert_eq!(value_at_thumb(21.0, 0.0, 100.0, 42.0, false), 0.0);
        assert_eq!(value_at_thumb(50.0, 0.0, 100.0, 42.0, false), 0.5);
        assert_eq!(value_at_thumb(79.0, 0.0, 100.0, 42.0, false), 1.0);
        assert_eq!(value_at_thumb(21.0, 0.0, 100.0, 42.0, true), 1.0);
        assert_eq!(value_at_thumb(79.0, 0.0, 100.0, 42.0, true), 0.0);
    }
}

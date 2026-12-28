use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Greeting,
    Clock,
    Date,
    Battery,
}

pub const ROTATE_MS: u32 = 9000;

pub fn date_label(year: i32, month: u32, day: u32, lang: Lang) -> String {
    use crate::island::calendar;
    let weekday = calendar::weekday(year, month, day) as usize;
    let days = crate::i18n::weekday_labels(lang, false, calendar::weekday_labels(false));
    let month = calendar::month_short(month, lang == Lang::En);
    format!("{}, {day} {month}", days[weekday])
}

pub fn items(has_battery: bool) -> Vec<Item> {
    let mut v = vec![Item::Greeting, Item::Clock, Item::Date];
    if has_battery {
        v.push(Item::Battery);
    }
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryTint {
    Plain,
    Charging,
    Saver,
    Low,
}

/// Battery saver shows the same colour here as on the menu bar: yellow, or red
/// once the battery is low.
pub fn battery_tint(percent: u8, plugged: bool, charging: bool, saver: bool) -> BatteryTint {
    if saver {
        if percent < 20 || (percent == 20 && !charging) {
            BatteryTint::Low
        } else {
            BatteryTint::Saver
        }
    } else if plugged {
        BatteryTint::Charging
    } else if percent <= 10 {
        BatteryTint::Low
    } else {
        BatteryTint::Plain
    }
}

pub fn next(i: usize, n: usize) -> usize {
    if n == 0 {
        0
    } else {
        (i + 1) % n
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Daypart {
    Morning,
    Noon,
    Afternoon,
    Night,
}

pub fn daypart(hour: u32) -> Daypart {
    match hour % 24 {
        4..=10 => Daypart::Morning,
        11..=14 => Daypart::Noon,
        15..=17 => Daypart::Afternoon,
        _ => Daypart::Night,
    }
}

pub fn greeting(hour: u32, lang: Lang) -> &'static str {
    match (daypart(hour), lang) {
        (Daypart::Morning, Lang::Vi) => "Chào buổi sáng",
        (Daypart::Noon, Lang::Vi) => "Chào buổi trưa",
        (Daypart::Afternoon, Lang::Vi) => "Chào buổi chiều",
        (Daypart::Night, Lang::Vi) => "Chào buổi tối",
        (Daypart::Morning, Lang::En) => "Good morning",
        (Daypart::Noon | Daypart::Afternoon, Lang::En) => "Good afternoon",
        (Daypart::Night, Lang::En) => "Good evening",
    }
}

pub fn greeting_text(custom: &str, name: &str, hour: u32, lang: Lang) -> String {
    let custom = custom.trim();
    if !custom.is_empty() {
        return custom.to_string();
    }
    let name = name.trim();
    let g = greeting(hour, lang);
    if name.is_empty() {
        g.to_string()
    } else {
        format!("{g}, {name}")
    }
}

pub fn clock(hour: u32, minute: u32, h24: bool, lang: Lang) -> String {
    if h24 {
        let sep = if lang == Lang::Vi { ':' } else { ':' };
        format!("{hour:02}{sep}{minute:02}")
    } else {
        let h = match hour % 12 {
            0 => 12,
            h => h,
        };
        format!("{h}:{minute:02} {}", if hour < 12 { "AM" } else { "PM" })
    }
}

/// Text for the middle of the compact track pill: "title · channel", never empty.
pub fn media_label(title: &str, artist: &str, lang: Lang) -> String {
    match (title.trim(), artist.trim()) {
        ("", "") => match lang {
            Lang::Vi => "Đang phát".to_string(),
            Lang::En => "Now playing".to_string(),
        },
        (t, "") => t.to_string(),
        ("", a) => a.to_string(),
        (t, a) => format!("{t} · {a}"),
    }
}

/// Where the icon and the text of an info row go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub icon_x: f32,
    pub text_x: f32,
    pub text_max: f32,
}

/// Left edge of a text in the middle of the island, kept between `lo` and `hi`
/// where something else stands at its sides.
pub fn centered_text(x0: f32, w: f32, text_w: f32, lo: f32, hi: f32) -> f32 {
    (x0 + (w - text_w) / 2.0).min(hi - text_w).max(lo)
}

/// Centers the text in the island, with the icon standing to its left and not
/// counted; text that does not fit is given the room left after the padding.
pub fn centered_row(x0: f32, w: f32, pad: f32, icon_w: f32, gap: f32, text_w: f32) -> Row {
    let text_max = (w - 2.0 * pad - icon_w - gap).max(0.0);
    let first = x0 + pad + icon_w + gap;
    let text_x = centered_text(x0, w, text_w.min(text_max), first, x0 + w - pad);
    Row {
        icon_x: text_x - gap - icon_w,
        text_x,
        text_max,
    }
}

/// Left/right padding (dp) between island content and its rounded edge.
pub const EDGE_PAD: f32 = 16.0;
/// Distance (dp) from the right edge to the first mic/camera dot centre.
pub const DOT_EDGE: f32 = 14.0;
/// Distance between dot centres, dot radius, and the gap before other content.
const DOT_STEP: f32 = 9.0;
const DOT_R: f32 = 3.0;
const DOT_GAP: f32 = 12.0;

/// How far (dp) from the right edge right-side content must end, so it never
/// touches the rounded edge or the mic/camera dots.
pub fn right_reserve(mic: bool, cam: bool) -> f32 {
    match (mic as u8) + (cam as u8) {
        0 => EDGE_PAD + 2.0,
        n => DOT_EDGE + DOT_STEP * (n - 1) as f32 + DOT_R + DOT_GAP,
    }
}

/// Thumbnail box filling the island height: square for covers, up to 16:9 for videos.
pub fn thumb_box(frame_h: f32, pad: f32, aspect: f32) -> (f32, f32) {
    let h = (frame_h - 2.0 * pad).max(0.0);
    let aspect = if aspect.is_finite() {
        aspect.clamp(1.0, 16.0 / 9.0)
    } else {
        1.0
    };
    (h * aspect, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_keeps_clear_of_the_rounded_edge_and_the_mic_camera_dots() {
        // Nothing within 18dp of the right edge; dots sit 14dp in, 12dp gap before content.
        assert_eq!(right_reserve(false, false), 18.0);
        assert_eq!(right_reserve(true, false), 14.0 + 3.0 + 12.0);
        assert_eq!(right_reserve(true, true), 14.0 + 9.0 + 3.0 + 12.0);
        assert!(EDGE_PAD >= 16.0);
    }

    #[test]
    fn the_time_sits_in_the_middle_and_its_icon_only_stands_beside_it() {
        // Island 200 wide at x=100; icon 16, gap 8, text 40.
        let r = centered_row(100.0, 200.0, 14.0, 16.0, 8.0, 40.0);
        assert_eq!(r.text_x + 20.0, 200.0);
        assert_eq!(r.icon_x, r.text_x - 24.0);
        // A wider icon (the battery) does not move the text.
        let wide = centered_row(100.0, 200.0, 14.0, 24.0, 8.0, 40.0);
        assert_eq!(wide.text_x, r.text_x);
    }

    #[test]
    fn a_short_song_title_is_centered_and_a_long_one_keeps_clear_of_cover_and_button() {
        // Cover ends at 60, button starts at 260, island 0..300.
        assert_eq!(centered_text(0.0, 300.0, 80.0, 60.0, 260.0), 110.0);
        assert_eq!(centered_text(0.0, 300.0, 200.0, 60.0, 260.0), 60.0);
        // Would touch the button when centered: pushed left just enough.
        assert_eq!(centered_text(0.0, 300.0, 150.0, 60.0, 200.0), 60.0);
        assert_eq!(centered_text(0.0, 300.0, 100.0, 60.0, 190.0), 90.0);
        // Longer than its room: starts at the cover.
        assert_eq!(centered_text(0.0, 300.0, 400.0, 60.0, 260.0), 60.0);
    }

    #[test]
    fn long_text_shrinks_but_keeps_the_side_padding() {
        let r = centered_row(0.0, 100.0, 10.0, 16.0, 8.0, 500.0);
        assert_eq!(r.text_max, 100.0 - 20.0 - 16.0 - 8.0);
        assert_eq!(r.icon_x, 10.0);
    }

    #[test]
    fn island_too_narrow_never_gives_negative_text_room() {
        let r = centered_row(0.0, 20.0, 10.0, 16.0, 8.0, 30.0);
        assert_eq!(r.text_max, 0.0);
    }

    #[test]
    fn video_thumbnail_gets_a_wide_box_filling_the_island_height() {
        let (w, h) = thumb_box(32.0, 4.0, 16.0 / 9.0);
        assert_eq!(h, 24.0);
        assert!((w - 24.0 * 16.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn album_cover_stays_square_and_odd_shapes_are_clamped() {
        assert_eq!(thumb_box(32.0, 4.0, 1.0), (24.0, 24.0));
        assert_eq!(thumb_box(32.0, 4.0, 0.5), (24.0, 24.0));
        let (w, _) = thumb_box(32.0, 4.0, 5.0);
        assert!((w - 24.0 * 16.0 / 9.0).abs() < 0.01);
        assert_eq!(thumb_box(32.0, 4.0, f32::NAN), (24.0, 24.0));
    }

    #[test]
    fn battery_saver_turns_the_island_battery_yellow_like_the_menu_bar() {
        assert_eq!(battery_tint(56, false, false, true), BatteryTint::Saver);
        assert_eq!(battery_tint(56, true, true, true), BatteryTint::Saver);
        assert_eq!(battery_tint(20, true, true, true), BatteryTint::Saver);
        assert_eq!(battery_tint(20, false, false, true), BatteryTint::Low);
        assert_eq!(battery_tint(12, false, false, true), BatteryTint::Low);
        // Plugged in at a charge limit: the menu bar is red at 20 % too.
        assert_eq!(battery_tint(20, true, false, true), BatteryTint::Low);
    }

    #[test]
    fn without_battery_saver_the_island_battery_keeps_its_colours() {
        assert_eq!(battery_tint(56, false, false, false), BatteryTint::Plain);
        assert_eq!(battery_tint(11, false, false, false), BatteryTint::Plain);
        assert_eq!(battery_tint(10, false, false, false), BatteryTint::Low);
        assert_eq!(battery_tint(5, true, true, false), BatteryTint::Charging);
    }

    #[test]
    fn rotation_skips_battery_on_desktops_and_wraps() {
        assert_eq!(items(false), vec![Item::Greeting, Item::Clock, Item::Date]);
        assert_eq!(items(true).len(), 4);
        assert_eq!(next(2, 3), 0);
        assert_eq!(next(0, 4), 1);
        assert_eq!(next(5, 0), 0);
    }

    #[test]
    fn dayparts_follow_local_hours() {
        assert_eq!(daypart(4), Daypart::Morning);
        assert_eq!(daypart(10), Daypart::Morning);
        assert_eq!(daypart(11), Daypart::Noon);
        assert_eq!(daypart(15), Daypart::Afternoon);
        assert_eq!(daypart(18), Daypart::Night);
        assert_eq!(daypart(3), Daypart::Night);
        assert_eq!(greeting(22, Lang::Vi), "Chào buổi tối");
        assert_eq!(greeting(13, Lang::En), "Good afternoon");
    }

    #[test]
    fn custom_text_wins_and_name_is_optional() {
        assert_eq!(
            greeting_text("", "Rani", 22, Lang::Vi),
            "Chào buổi tối, Rani"
        );
        assert_eq!(greeting_text("  ", "", 8, Lang::En), "Good morning");
        assert_eq!(
            greeting_text("Chúc bạn làm việc vui vẻ!", "Rani", 8, Lang::Vi),
            "Chúc bạn làm việc vui vẻ!"
        );
    }

    #[test]
    fn clock_formats() {
        assert_eq!(clock(22, 5, true, Lang::Vi), "22:05");
        assert_eq!(clock(9, 41, true, Lang::En), "09:41");
        assert_eq!(clock(0, 7, false, Lang::En), "12:07 AM");
        assert_eq!(clock(13, 30, false, Lang::Vi), "1:30 PM");
    }
}

#[cfg(test)]
mod media_label_tests {
    use super::*;

    #[test]
    fn playing_video_shows_title_and_channel_in_the_middle() {
        assert_eq!(
            media_label("Restream hôm qua", "MixiGaming", Lang::Vi),
            "Restream hôm qua · MixiGaming"
        );
    }

    #[test]
    fn missing_channel_shows_just_the_title() {
        assert_eq!(
            media_label("Restream hôm qua", "  ", Lang::Vi),
            "Restream hôm qua"
        );
    }

    #[test]
    fn missing_title_shows_the_channel() {
        assert_eq!(media_label("", "MixiGaming", Lang::En), "MixiGaming");
    }

    #[test]
    fn the_middle_is_never_empty() {
        assert_eq!(media_label("", "", Lang::Vi), "Đang phát");
        assert_eq!(media_label(" ", "\t", Lang::En), "Now playing");
    }
}

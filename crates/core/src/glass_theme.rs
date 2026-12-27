//! One glass theme shared by the Dock, Control Center, its pages and the
//! clipboard panel. `Custom` keeps the separate knobs of Settings.

use crate::settings::Look;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GlassTheme {
    #[default]
    Custom,
    Dark,
    Raised,
    Crystal,
}

/// What the glass is behind: icons only, text, or a tile lying on a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Dock,
    Panel,
    Tile,
}

/// Unscaled soft shadow of a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub blur: f32,
    pub drop: f32,
    pub opacity: f32,
}

/// Cover that keeps white text readable even over a white window.
const SAFE_COVER: u8 = 190;
/// Brightness behind a panel where its glass starts, and stops, getting denser.
const LUMA_CLEAR: f32 = 0.25;
const LUMA_BRIGHT: f32 = 0.6;

impl GlassTheme {
    pub const ALL: [GlassTheme; 4] = [Self::Custom, Self::Dark, Self::Raised, Self::Crystal];

    pub fn key(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::Dark => "dark",
            Self::Raised => "raised",
            Self::Crystal => "crystal",
        }
    }

    pub fn parse(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == v)
    }

    /// Whether the brightness behind a panel changes its glass.
    pub fn adapts(self) -> bool {
        matches!(self, Self::Raised | Self::Crystal)
    }
}

/// The look of `part`, or `None` when the user mixes the surfaces by hand.
/// `luma` is the brightness behind it (0..1); unknown counts as bright.
pub fn look(theme: GlassTheme, part: Part, luma: Option<f32>) -> Option<Look> {
    let (dock, panel, blur_sigma, saturation, rim, highlight) = match theme {
        GlassTheme::Custom => return None,
        GlassTheme::Dark => (200, 200, 36.0, 1.1, 34, 0.0),
        GlassTheme::Raised => (110, 143, 22.0, 1.7, 130, 0.55),
        GlassTheme::Crystal => (70, 122, 9.0, 1.75, 215, 0.35),
    };
    let base = Look {
        dark: true,
        blur_sigma,
        saturation,
        tint: [dock, 24, 25, 31],
        rim: [rim, 255, 255, 255],
        solid: [245, 28, 28, 32],
        highlight,
        fg: [255, 255, 255],
        liquify: theme == GlassTheme::Crystal,
    };
    Some(match part {
        Part::Dock => base,
        Part::Panel => {
            let mut l = base;
            l.tint[0] = cover(panel, luma);
            l
        }
        // A light film: glass on top of glass would look muddy.
        Part::Tile => Look {
            blur_sigma: 0.5,
            saturation: 1.0,
            tint: [30, 255, 255, 255],
            rim: [26, 255, 255, 255],
            solid: [255, 52, 52, 56],
            highlight: 0.0,
            liquify: false,
            ..base
        },
    })
}

fn cover(clear: u8, luma: Option<f32>) -> u8 {
    let safe = clear.max(SAFE_COVER);
    let k = luma.map_or(1.0, |l| {
        ((l - LUMA_CLEAR) / (LUMA_BRIGHT - LUMA_CLEAR)).clamp(0.0, 1.0)
    });
    (clear as f32 + (safe - clear) as f32 * k).round() as u8
}

/// Shadow under a panel, or under the Dock, whose window has little room around it.
pub fn shadow(theme: GlassTheme, part: Part) -> Option<Shadow> {
    if !theme.adapts() || part == Part::Tile {
        return None;
    }
    Some(if part == Part::Dock {
        Shadow {
            blur: 14.0,
            drop: 3.0,
            opacity: 0.45,
        }
    } else {
        Shadow {
            blur: 34.0,
            drop: 12.0,
            opacity: 0.5,
        }
    })
}

/// Room to keep around the Dock's glass for its shadow, unscaled. The last
/// faint bit is cut, so the Dock takes few clicks from the apps beside it.
pub fn dock_room(theme: GlassTheme) -> f32 {
    shadow(theme, Part::Dock).map_or(0.0, |s| (s.blur * 0.7 + s.drop).ceil())
}

/// Whether the surfaces that share one background show real glass or a flat
/// colour. One answer for all: the Dock kept its glass on battery saver while
/// the widgets next to it turned solid grey, so battery saver changes nothing.
pub fn keeps_glass(transparency: bool, remote_session: bool, _battery_saver: bool) -> bool {
    transparency && !remote_session
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEMES: [GlassTheme; 3] = [GlassTheme::Dark, GlassTheme::Raised, GlassTheme::Crystal];

    /// WCAG contrast of white text on a `tint` film over a grey of `behind` (0..1).
    fn white_text_contrast(films: &[[u8; 4]], behind: f32) -> f32 {
        let mut c = behind;
        for f in films {
            let a = f[0] as f32 / 255.0;
            c = c * (1.0 - a) + f[1] as f32 / 255.0 * a;
        }
        let lin = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        1.05 / (lin + 0.05)
    }

    #[test]
    fn without_a_theme_every_surface_keeps_the_users_own_settings() {
        for part in [Part::Dock, Part::Panel, Part::Tile] {
            assert_eq!(look(GlassTheme::Custom, part, None), None);
            assert_eq!(shadow(GlassTheme::Custom, part), None);
        }
    }

    #[test]
    fn white_text_reads_on_every_theme_over_any_window() {
        for t in THEMES {
            let tile = look(t, Part::Tile, None).unwrap().tint;
            for step in 0..=20 {
                let luma = step as f32 / 20.0;
                let panel = look(t, Part::Panel, Some(luma)).unwrap().tint;
                let c = white_text_contrast(&[panel, tile], luma);
                assert!(c >= 4.5, "{t:?} over {luma}: {c}");
            }
        }
    }

    #[test]
    fn a_widget_with_the_docks_glass_still_reads_on_a_mid_grey_wallpaper() {
        for t in THEMES {
            let dock = look(t, Part::Dock, None).unwrap().tint;
            assert!(white_text_contrast(&[dock], 0.5) >= 4.5, "{t:?}");
        }
    }

    #[test]
    fn unplugging_the_laptop_keeps_the_same_glass_everywhere() {
        assert!(keeps_glass(true, false, false));
        assert!(keeps_glass(true, false, true), "battery saver");
        assert!(
            !keeps_glass(false, false, false),
            "transparency switched off"
        );
        assert!(!keeps_glass(true, true, false), "remote session");
    }

    #[test]
    fn unknown_brightness_behind_a_panel_is_treated_as_a_white_window() {
        for t in THEMES {
            assert_eq!(look(t, Part::Panel, None), look(t, Part::Panel, Some(1.0)));
        }
    }

    #[test]
    fn only_crystal_has_the_red_to_blue_edge() {
        for part in [Part::Dock, Part::Panel] {
            let edge = |t| look(t, part, Some(0.0)).unwrap().liquify;
            assert!(edge(GlassTheme::Crystal));
            assert!(!edge(GlassTheme::Dark) && !edge(GlassTheme::Raised));
        }
    }

    #[test]
    fn each_theme_lets_more_of_the_wallpaper_through_than_the_one_before() {
        for part in [Part::Dock, Part::Panel] {
            let l = THEMES.map(|t| look(t, part, Some(0.0)).unwrap());
            assert!(l[0].tint[0] > l[1].tint[0] && l[1].tint[0] > l[2].tint[0]);
            assert!(l[0].blur_sigma > l[1].blur_sigma && l[1].blur_sigma > l[2].blur_sigma);
        }
    }

    #[test]
    fn dark_theme_is_flat_and_the_other_two_float_on_a_shadow() {
        assert_eq!(shadow(GlassTheme::Dark, Part::Panel), None);
        for t in [GlassTheme::Raised, GlassTheme::Crystal] {
            assert!(shadow(t, Part::Panel).is_some() && shadow(t, Part::Dock).is_some());
            assert_eq!(shadow(t, Part::Tile), None);
        }
    }

    #[test]
    fn the_dock_shadow_has_room_and_no_theme_takes_none() {
        assert_eq!(dock_room(GlassTheme::Custom), 0.0);
        assert_eq!(dock_room(GlassTheme::Dark), 0.0);
        let room = dock_room(GlassTheme::Raised);
        assert!((10.0..=16.0).contains(&room), "{room}");
    }

    #[test]
    fn a_broken_theme_name_is_refused() {
        assert_eq!(GlassTheme::parse("neon"), None);
        for t in GlassTheme::ALL {
            assert_eq!(GlassTheme::parse(t.key()), Some(t));
        }
    }
}

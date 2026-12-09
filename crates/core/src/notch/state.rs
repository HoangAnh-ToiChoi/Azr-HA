#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Play,
    Shelf,
    Timer,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Play, Tab::Shelf, Tab::Timer];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Play => "Play",
            Tab::Shelf => "Shelf",
            Tab::Timer => "Timer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenOn {
    Hover,
    Click,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Rest,
    Peek,
    Open(Tab),
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Enter,
    Leave,
    Dwell,
    Click,
    SelectTab(Tab),
    DragEnter,
    DragLeave,
    Dropped,
    Escape,
}

pub fn step(mode: Mode, ev: Event, open_on: OpenOn, hovering: bool) -> Mode {
    let rest = if hovering { Mode::Peek } else { Mode::Rest };
    match (mode, ev) {
        (_, Event::DragEnter) => Mode::Drop,
        (Mode::Drop, Event::DragLeave) => rest,
        (Mode::Drop, Event::Dropped) => Mode::Open(Tab::Shelf),
        (Mode::Drop, _) => Mode::Drop,
        (Mode::Rest, Event::Enter) => Mode::Peek,
        (Mode::Peek, Event::Leave) => Mode::Rest,
        (Mode::Peek, Event::Dwell) if open_on == OpenOn::Hover => Mode::Open(Tab::Play),
        (Mode::Rest | Mode::Peek, Event::Click) => Mode::Open(Tab::Play),
        (Mode::Open(_), Event::SelectTab(t)) => Mode::Open(t),
        (Mode::Open(_), Event::Leave) => Mode::Rest,
        (Mode::Open(_), Event::Escape) => rest,
        (m, _) => m,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    TimerEnding,
    Download,
    Player,
    Lyrics,
    Music,
    GlanceMedia,
    Charging,
    Timer,
    Shelf,
    Glance,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live {
    pub media: bool,
    pub playing: bool,
    pub lyric_line: bool,
    pub lyrics_on: bool,
    pub timer_left_s: Option<i64>,
    pub charging_fresh: bool,
    pub shelf: usize,
    pub glance: bool,
    pub download: bool,
    pub wide_music: bool,
    pub glance_media: bool,
    pub paused_for_ms: i64,
}

pub const PAUSE_GRACE_MS: i64 = 5000;

pub fn activity(l: &Live) -> Option<Activity> {
    if l.timer_left_s.is_some_and(|s| s <= 60) {
        return Some(Activity::TimerEnding);
    }
    if l.download {
        return Some(Activity::Download);
    }
    if l.media && l.wide_music {
        return Some(Activity::Player);
    }
    let stale = l.glance_media && l.paused_for_ms > PAUSE_GRACE_MS;
    let media = l.media && !stale;
    if media && l.glance_media {
        return Some(Activity::GlanceMedia);
    }
    if media && l.playing && l.lyrics_on && l.lyric_line {
        return Some(Activity::Lyrics);
    }
    if media {
        return Some(Activity::Music);
    }
    if l.charging_fresh {
        return Some(Activity::Charging);
    }
    if l.timer_left_s.is_some() {
        return Some(Activity::Timer);
    }
    if l.shelf > 0 {
        return Some(Activity::Shelf);
    }
    if l.glance {
        return Some(Activity::Glance);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Rest,
    Compact(Activity),
    Open(Tab),
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub view: View,
    pub peek: bool,
}

pub fn look(mode: Mode, act: Option<Activity>) -> Look {
    let collapsed = |peek| Look {
        view: act.map_or(View::Rest, View::Compact),
        peek,
    };
    match mode {
        Mode::Rest => collapsed(false),
        Mode::Peek => collapsed(true),
        Mode::Open(t) => Look {
            view: View::Open(t),
            peek: false,
        },
        Mode::Drop => Look {
            view: View::Drop,
            peek: false,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

/// Hover only widens the island, so it never pokes below the menu bar.
pub const PEEK_GROW: (f32, f32) = (16.0, 0.0);

pub fn size(l: Look, dpi: f32) -> Size {
    let (mut w, mut h, mut r): (f32, f32, f32) = match l.view {
        View::Rest => (184.0, 30.0, 15.0),
        // Collapsed views stay as tall as the menu bar (30); they only widen.
        View::Compact(Activity::Lyrics) => (440.0, 30.0, 15.0),
        View::Compact(Activity::Glance) => (220.0, 30.0, 15.0),
        View::Compact(Activity::GlanceMedia) => (340.0, 30.0, 15.0),
        View::Compact(Activity::Music) => (300.0, 30.0, 15.0),
        View::Compact(Activity::Download) => (300.0, 30.0, 15.0),
        View::Compact(Activity::Player) => (540.0, 100.0, 30.0),
        View::Compact(_) => (292.0, 30.0, 15.0),
        View::Open(Tab::Play) => (600.0, 214.0, 28.0),
        View::Open(_) => (600.0, 176.0, 28.0),
        View::Drop => (520.0, 120.0, 28.0),
    };
    if l.peek && matches!(l.view, View::Rest | View::Compact(_)) {
        w += PEEK_GROW.0;
        h += PEEK_GROW.1;
        r += PEEK_GROW.1 / 2.0;
    }
    Size {
        w: w * dpi,
        h: h * dpi,
        radius: r * dpi,
    }
}

pub fn shadow(l: Look) -> (f32, f32, f32) {
    let strong = l.peek || matches!(l.view, View::Open(_) | View::Drop);
    if strong {
        (18.0, 4.0, 0.34)
    } else {
        (18.0, 4.0, 0.24)
    }
}

pub mod motion {
    pub const DWELL_MS: u32 = 300;
    pub const PEEK_RATIO: f32 = 0.9;
    pub const PEEK_PERIOD_MS: u32 = 120;
    pub const OPEN_RATIO: f32 = 0.86;
    pub const OPEN_PERIOD_MS: u32 = 180;
    pub const CLOSE_RATIO: f32 = 1.0;
    pub const CLOSE_PERIOD_MS: u32 = 145;
    pub const SWAP_RATIO: f32 = 0.9;
    pub const SWAP_PERIOD_MS: u32 = 160;
    pub const CONTENT_DELAY_MS: u32 = 60;
    pub const CONTENT_FADE_MS: u32 = 210;
    pub const CONTENT_SCALE_FROM: f32 = 0.98;
    pub const CONTENT_RISE_DP: f32 = 4.0;
    pub const CLOSE_FADE_MS: u32 = 90;
    pub const SWAP_FADE_MS: u32 = 120;
    pub const LYRIC_SWAP_MS: u32 = 220;
    pub const LYRIC_RISE_DP: f32 = 8.0;
    pub const LEAVE_GRACE_MS: u32 = 260;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_island_is_always_as_tall_as_the_menu_bar() {
        let rest = size(look(Mode::Rest, None), 1.0);
        for act in [
            Activity::Glance,
            Activity::GlanceMedia,
            Activity::Music,
            Activity::Lyrics,
            Activity::Download,
            Activity::Charging,
        ] {
            for mode in [Mode::Rest, Mode::Peek] {
                let s = size(look(mode, Some(act)), 1.0);
                assert_eq!(s.h, rest.h, "{act:?} {mode:?} must not change height");
            }
        }
        assert_eq!(
            size(look(Mode::Peek, None), 1.0).h,
            rest.h,
            "hover only widens"
        );
    }

    #[test]
    fn hover_peeks_then_dwell_opens_play_and_leaving_closes() {
        let m = step(Mode::Rest, Event::Enter, OpenOn::Hover, true);
        assert_eq!(m, Mode::Peek);
        let m = step(m, Event::Dwell, OpenOn::Hover, true);
        assert_eq!(m, Mode::Open(Tab::Play));
        assert_eq!(step(m, Event::Leave, OpenOn::Hover, false), Mode::Rest);
    }

    #[test]
    fn click_mode_ignores_dwell_but_opens_on_click() {
        let m = step(Mode::Peek, Event::Dwell, OpenOn::Click, true);
        assert_eq!(m, Mode::Peek);
        assert_eq!(
            step(m, Event::Click, OpenOn::Click, true),
            Mode::Open(Tab::Play)
        );
    }

    #[test]
    fn dragging_files_shows_drop_zones_and_dropping_opens_the_shelf() {
        for from in [Mode::Rest, Mode::Peek, Mode::Open(Tab::Timer)] {
            assert_eq!(
                step(from, Event::DragEnter, OpenOn::Hover, false),
                Mode::Drop
            );
        }
        assert_eq!(
            step(Mode::Drop, Event::Leave, OpenOn::Hover, false),
            Mode::Drop,
            "keluar biasa diabaikan selama menyeret"
        );
        assert_eq!(
            step(Mode::Drop, Event::DragLeave, OpenOn::Hover, false),
            Mode::Rest
        );
        assert_eq!(
            step(Mode::Drop, Event::DragLeave, OpenOn::Hover, true),
            Mode::Peek
        );
        assert_eq!(
            step(Mode::Drop, Event::Dropped, OpenOn::Hover, true),
            Mode::Open(Tab::Shelf)
        );
    }

    #[test]
    fn tabs_switch_only_while_open_and_escape_collapses() {
        assert_eq!(
            step(
                Mode::Open(Tab::Play),
                Event::SelectTab(Tab::Shelf),
                OpenOn::Hover,
                true
            ),
            Mode::Open(Tab::Shelf)
        );
        assert_eq!(
            step(
                Mode::Rest,
                Event::SelectTab(Tab::Shelf),
                OpenOn::Hover,
                false
            ),
            Mode::Rest
        );
        assert_eq!(
            step(Mode::Open(Tab::Shelf), Event::Escape, OpenOn::Hover, true),
            Mode::Peek
        );
        assert_eq!(
            step(Mode::Open(Tab::Shelf), Event::Escape, OpenOn::Hover, false),
            Mode::Rest
        );
    }

    #[test]
    fn activity_priority() {
        let base = Live {
            media: true,
            playing: true,
            lyric_line: true,
            lyrics_on: true,
            timer_left_s: Some(30),
            charging_fresh: true,
            shelf: 2,
            glance: true,
            download: true,
            wide_music: false,
            ..Live::default()
        };
        assert_eq!(activity(&base), Some(Activity::TimerEnding));
        assert_eq!(
            activity(&Live {
                timer_left_s: Some(300),
                ..base
            }),
            Some(Activity::Download),
            "unduhan di atas lirik dan musik"
        );
        let l = Live {
            timer_left_s: Some(300),
            download: false,
            ..base
        };
        assert_eq!(
            activity(&Live {
                wide_music: true,
                ..l
            }),
            Some(Activity::Player),
            "lebar menggantikan lirik/musik ringkas"
        );
        assert_eq!(
            activity(&Live {
                wide_music: true,
                playing: false,
                ..l
            }),
            Some(Activity::Player),
            "dijeda: tetap tampil"
        );
        assert_eq!(
            activity(&Live {
                wide_music: true,
                media: false,
                playing: false,
                charging_fresh: false,
                timer_left_s: None,
                shelf: 0,
                glance: false,
                ..l
            }),
            None,
            "tanpa lagu: notch kosong"
        );
        assert_eq!(
            activity(&Live {
                wide_music: true,
                download: true,
                ..l
            }),
            Some(Activity::Download)
        );
        assert_eq!(activity(&l), Some(Activity::Lyrics));
        assert_eq!(
            activity(&Live {
                lyrics_on: false,
                ..l
            }),
            Some(Activity::Music)
        );
        assert_eq!(
            activity(&Live {
                playing: false,
                ..l
            }),
            Some(Activity::Music),
            "dijeda: lirik ringkas tidak tampil"
        );
        let no_media = Live {
            media: false,
            playing: false,
            ..l
        };
        assert_eq!(activity(&no_media), Some(Activity::Charging));
        assert_eq!(
            activity(&Live {
                charging_fresh: false,
                ..no_media
            }),
            Some(Activity::Timer)
        );
        assert_eq!(
            activity(&Live {
                charging_fresh: false,
                timer_left_s: None,
                ..no_media
            }),
            Some(Activity::Shelf)
        );
        let idle = Live {
            charging_fresh: false,
            timer_left_s: None,
            shelf: 0,
            ..no_media
        };
        assert_eq!(
            activity(&idle),
            Some(Activity::Glance),
            "sapaan & info hanya bila tidak ada apa-apa lagi"
        );
        assert_eq!(
            activity(&Live {
                glance: false,
                ..idle
            }),
            None
        );
        assert_eq!(activity(&Live::default()), None);
    }

    fn greeting_live() -> Live {
        Live {
            glance: true,
            glance_media: true,
            media: true,
            playing: true,
            ..Live::default()
        }
    }

    #[test]
    fn greeting_mode_shows_compact_track_info_while_playing() {
        assert_eq!(activity(&greeting_live()), Some(Activity::GlanceMedia));
        let paused_briefly = Live {
            playing: false,
            paused_for_ms: 3000,
            ..greeting_live()
        };
        assert_eq!(activity(&paused_briefly), Some(Activity::GlanceMedia));
    }

    #[test]
    fn video_title_has_room_to_read_in_the_island() {
        let m = size(look(Mode::Rest, Some(Activity::GlanceMedia)), 1.0);
        assert!(m.w >= 320.0, "only {} wide", m.w);
    }

    #[test]
    fn greeting_mode_grows_for_the_video_thumbnail_while_playing() {
        for peek in [Mode::Rest, Mode::Peek] {
            let g = size(look(peek, Some(Activity::Glance)), 1.5);
            let m = size(look(peek, Some(Activity::GlanceMedia)), 1.5);
            assert!(m.h == g.h && m.w > g.w, "wider, never taller");
        }
    }

    #[test]
    fn greeting_returns_after_playback_stops() {
        let stopped = Live {
            playing: false,
            paused_for_ms: PAUSE_GRACE_MS + 1,
            ..greeting_live()
        };
        assert_eq!(activity(&stopped), Some(Activity::Glance));
        let gone = Live {
            media: false,
            playing: false,
            ..greeting_live()
        };
        assert_eq!(activity(&gone), Some(Activity::Glance));
    }

    #[test]
    fn default_greeting_mode_is_unchanged() {
        let l = Live {
            glance_media: false,
            ..greeting_live()
        };
        assert_eq!(activity(&l), Some(Activity::Music));
        let paused = Live {
            playing: false,
            paused_for_ms: 60_000,
            ..l
        };
        assert_eq!(activity(&paused), Some(Activity::Music));
    }

    #[test]
    fn pause_grace_boundary_is_inclusive() {
        let at = Live {
            playing: false,
            paused_for_ms: PAUSE_GRACE_MS,
            ..greeting_live()
        };
        assert_eq!(activity(&at), Some(Activity::GlanceMedia));
        let past = Live {
            paused_for_ms: PAUSE_GRACE_MS + 1,
            ..at
        };
        assert_eq!(activity(&past), Some(Activity::Glance));
    }

    #[test]
    fn music_mode_still_expands() {
        let l = Live {
            glance: false,
            glance_media: false,
            wide_music: true,
            ..greeting_live()
        };
        assert_eq!(activity(&l), Some(Activity::Player));
    }

    #[test]
    fn glance_media_yields_to_timer_ending_and_download() {
        let t = Live {
            timer_left_s: Some(10),
            ..greeting_live()
        };
        assert_eq!(activity(&t), Some(Activity::TimerEnding));
        let d = Live {
            download: true,
            ..greeting_live()
        };
        assert_eq!(activity(&d), Some(Activity::Download));
    }

    #[test]
    fn glance_media_works_without_artwork_and_ignores_idle_nothing() {
        // artwork lives in the app; the rule only needs `media`
        assert_eq!(activity(&greeting_live()), Some(Activity::GlanceMedia));
        // idle mode = Nothing: app leaves glance_media false -> old behaviour
        let nothing = Live {
            glance: false,
            glance_media: false,
            ..greeting_live()
        };
        assert_eq!(activity(&nothing), Some(Activity::Music));
    }

    #[test]
    fn sizes_follow_the_view_and_peek_grows_only_when_collapsed() {
        let rest = size(look(Mode::Rest, None), 1.0);
        let peek = size(look(Mode::Peek, None), 1.0);
        assert_eq!((rest.w, rest.h), (184.0, 30.0));
        assert_eq!((peek.w - rest.w, peek.h - rest.h), PEEK_GROW);
        let glance = size(look(Mode::Rest, Some(Activity::Glance)), 1.0);
        assert!(
            glance.w > rest.w && glance.w < 240.0 && glance.h == rest.h,
            "sapaan & info sedikit lebih lebar dari notch kosong"
        );
        let player = size(look(Mode::Rest, Some(Activity::Player)), 1.0);
        assert!(
            player.w > 500.0 && player.w < 600.0 && player.h > 80.0 && player.h < 214.0,
            "lebar: lebih kecil dari panel terbuka"
        );
        let dl = size(look(Mode::Rest, Some(Activity::Download)), 1.0);
        assert!(
            dl.h == rest.h && dl.w > rest.w,
            "unduhan sedikit lebih tinggi untuk busur + angka"
        );
        let music = size(look(Mode::Rest, Some(Activity::Music)), 1.0);
        let lyr = size(look(Mode::Rest, Some(Activity::Lyrics)), 1.0);
        assert!(music.w > rest.w && music.h == rest.h);
        assert!(
            lyr.w > music.w && lyr.h >= music.h && lyr.h < 40.0,
            "lirik ringkas: satu baris yang lebih lebar"
        );
        let open = size(look(Mode::Open(Tab::Play), Some(Activity::Music)), 1.0);
        assert_eq!((open.w, open.h, open.radius), (600.0, 214.0, 28.0));
        for t in Tab::ALL {
            assert_eq!(size(look(Mode::Open(t), None), 1.0).w, 600.0);
        }
        let b = size(look(Mode::Open(Tab::Play), None), 1.5);
        assert_eq!((b.w, b.radius), (900.0, 42.0));
    }

    #[test]
    fn shadow_keeps_its_shape_and_only_deepens_when_active() {
        let (b0, y0, o0) = shadow(look(Mode::Rest, None));
        let (b1, y1, o1) = shadow(look(Mode::Open(Tab::Play), None));
        assert!(o0 < 0.3 && o1 > o0);
        assert_eq!((b0, y0), (b1, y1));
    }
}

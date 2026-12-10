//! Pure fullscreen state machine: decides whether Azr must stay completely out
//! of the way (exclusive game) or merely hide Dock/menu bar (video/F11).
//! The app feeds one `Tick` per poll; no Windows calls in here.

/// Exclusive games leave only after the foreground has settled elsewhere this long.
pub const OTHER_SETTLE_MS: u64 = 700;
/// Brief geometry / foreground loss (display-mode switch) is ridden out this long.
pub const EXCLUSIVE_LOST_MS: u64 = 1500;
/// Video fullscreen (browser F11) ends this soon after the geometry is gone.
pub const VIDEO_LOST_MS: u64 = 300;
/// Consecutive D3D-fullscreen ticks needed before a game is believed.
pub const EXCLUSIVE_TICKS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    /// A window covers the monitor (browser video, F11). Dock/bar hidden, hotkeys still work.
    VideoFullscreen,
    /// A game owns the display. Azr shows, raises and creates nothing.
    ExclusiveGame,
}

/// One poll's view of the world.
#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub now_ms: u64,
    /// Foreground process (0 = none), and Azr's own pid.
    pub pid: u32,
    pub own_pid: u32,
    /// Foreground window frame covers its monitor.
    pub geometry: bool,
    /// Shell reports QUNS_RUNNING_D3D_FULL_SCREEN.
    pub d3d: bool,
    /// Shell reports QUNS_BUSY (also true for browser video: weak evidence).
    pub busy: bool,
    /// Large, uncaptioned foreground window (game-like).
    pub candidate: bool,
    /// Foreground window is maximized (a maximized browser is not a game).
    pub zoomed: bool,
    /// Foreground is a browser/UWP host window (F11 video is not a game).
    pub browser: bool,
    /// The tracked process (`tracked_pid()`) is still alive.
    pub tracked_alive: bool,
    /// Monitor handle of the foreground window (0 = unknown, keep previous).
    pub monitor: isize,
}

#[derive(Debug, Default)]
pub struct FullscreenState {
    mode: Mode,
    owner: u32,
    monitor: isize,
    streak_pid: u32,
    streak: u32,
    lost_since: Option<u64>,
    other_since: Option<u64>,
    game_pid: u32,
}

impl FullscreenState {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn monitor(&self) -> isize {
        if self.mode == Mode::Normal {
            0
        } else {
            self.monitor
        }
    }

    /// Process whose death ends the current mode (0 = none).
    pub fn tracked_pid(&self) -> u32 {
        self.owner
    }

    /// Last confirmed game pid; kept after leaving until the process dies.
    pub fn game_pid(&self) -> u32 {
        self.game_pid
    }

    pub fn forget_game(&mut self) {
        self.game_pid = 0;
    }

    /// Advance one poll; returns the (possibly new) mode.
    pub fn tick(&mut self, t: Tick) -> Mode {
        let foreign = t.pid != 0 && t.pid != t.own_pid;
        if self.mode != Mode::Normal && self.owner != 0 && !t.tracked_alive {
            self.reset();
        }
        let d3d_fs = foreign && (t.d3d || (t.busy && t.candidate && !t.zoomed && !t.browser));
        if d3d_fs {
            if self.streak_pid == t.pid {
                self.streak += 1;
            } else {
                self.streak_pid = t.pid;
                self.streak = 1;
            }
            if self.streak >= EXCLUSIVE_TICKS {
                self.enter(Mode::ExclusiveGame, t);
                self.game_pid = t.pid;
                return self.mode;
            }
        } else {
            self.streak = 0;
            self.streak_pid = 0;
        }
        if self.mode == Mode::ExclusiveGame {
            self.exclusive_step(t, foreign);
        }
        if self.mode != Mode::ExclusiveGame {
            self.video_step(t, foreign);
        }
        self.mode
    }

    fn exclusive_step(&mut self, t: Tick, foreign: bool) {
        let owner_front = t.pid == self.owner;
        let lost = t.pid == 0 || t.pid == t.own_pid || (owner_front && !t.geometry && !t.d3d);
        let other_gone = foreign && !owner_front && !t.candidate && !t.geometry;
        if lost {
            let since = *self.lost_since.get_or_insert(t.now_ms);
            self.other_since = None;
            if t.now_ms.saturating_sub(since) >= EXCLUSIVE_LOST_MS {
                self.reset();
            }
        } else if other_gone {
            let since = *self.other_since.get_or_insert(t.now_ms);
            self.lost_since = None;
            if t.now_ms.saturating_sub(since) >= OTHER_SETTLE_MS {
                self.reset();
            }
        } else {
            // owner back in front, own window, or a helper that still looks like the game.
            self.lost_since = None;
            self.other_since = None;
            if foreign && t.pid != self.owner && (t.candidate || t.geometry) {
                self.owner = t.pid;
            }
        }
    }

    fn video_step(&mut self, t: Tick, foreign: bool) {
        if foreign && t.geometry && !t.d3d {
            self.enter(Mode::VideoFullscreen, t);
            return;
        }
        if foreign && t.d3d {
            // a D3D-fullscreen tick is a game in the making, never video.
            return;
        }
        if self.mode != Mode::VideoFullscreen {
            return;
        }
        if t.pid == t.own_pid {
            // User is interacting with Azr itself: keep the state.
            self.lost_since = None;
            return;
        }
        let since = *self.lost_since.get_or_insert(t.now_ms);
        if t.now_ms.saturating_sub(since) >= VIDEO_LOST_MS {
            self.reset();
        }
    }

    fn enter(&mut self, mode: Mode, t: Tick) {
        self.mode = mode;
        self.owner = t.pid;
        if t.monitor != 0 {
            self.monitor = t.monitor;
        }
        self.lost_since = None;
        self.other_since = None;
    }

    fn reset(&mut self) {
        self.mode = Mode::Normal;
        self.owner = 0;
        self.monitor = 0;
        self.lost_since = None;
        self.other_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: u32 = 99;

    fn t(now_ms: u64, pid: u32) -> Tick {
        Tick {
            now_ms,
            pid,
            own_pid: OWN,
            geometry: false,
            d3d: false,
            busy: false,
            candidate: false,
            zoomed: false,
            browser: false,
            tracked_alive: true,
            monitor: 1,
        }
    }
    fn chrome(now_ms: u64, geometry: bool) -> Tick {
        Tick {
            geometry,
            busy: true,
            candidate: geometry,
            zoomed: true,
            ..t(now_ms, 7)
        }
    }
    fn game(now_ms: u64, pid: u32) -> Tick {
        Tick {
            geometry: true,
            d3d: true,
            candidate: true,
            ..t(now_ms, pid)
        }
    }
    fn enter_game(s: &mut FullscreenState) {
        s.tick(game(0, 7));
        assert_eq!(s.tick(game(120, 7)), Mode::ExclusiveGame);
    }

    #[test]
    fn chrome_leaving_video_fullscreen_shows_dock_again() {
        let mut s = FullscreenState::default();
        assert_eq!(s.tick(chrome(0, true)), Mode::VideoFullscreen);
        assert_eq!(s.tick(chrome(120, true)), Mode::VideoFullscreen);
        assert_eq!(s.tick(chrome(240, false)), Mode::VideoFullscreen);
        assert_eq!(s.tick(chrome(600, false)), Mode::Normal);
        assert_eq!(s.monitor(), 0);
    }

    #[test]
    fn chrome_busy_signal_without_d3d_is_not_exclusive() {
        let mut s = FullscreenState::default();
        for i in 0..20 {
            assert_eq!(s.tick(chrome(i * 120, true)), Mode::VideoFullscreen);
        }
        // BUSY alone on a plain window is not even fullscreen
        let mut s = FullscreenState::default();
        let busy_only = Tick {
            busy: true,
            ..t(0, 7)
        };
        assert_eq!(s.tick(busy_only), Mode::Normal);
    }

    #[test]
    fn single_d3d_tick_is_not_believed() {
        let mut s = FullscreenState::default();
        assert_ne!(s.tick(game(0, 7)), Mode::ExclusiveGame);
        assert_ne!(s.tick(t(120, 5)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(600, 5)), Mode::Normal);
    }

    #[test]
    fn lol_pid_flip_during_mode_switch_stays_exclusive() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        // helper process in front, no signal but still game-like
        let helper = |ms| Tick {
            candidate: true,
            ..t(ms, 8)
        };
        assert_eq!(s.tick(helper(240)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(360, 0)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(1100, 7)), Mode::ExclusiveGame);
        assert_eq!(s.tick(game(1220, 7)), Mode::ExclusiveGame);
        // ownership followed the helper; its death (not the flip) ends it
        assert_eq!(s.tracked_pid(), 7);
    }

    #[test]
    fn pid_zero_grace_does_not_flap() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        let mut changes = 0;
        let mut last = s.mode();
        for i in 0..12u64 {
            let pid = if i % 2 == 0 { 0 } else { 7 };
            let m = s.tick(t(200 + i * 100, pid));
            if m != last {
                changes += 1;
                last = m;
            }
        }
        assert_eq!(changes, 0);
        // the game coming back resets the grace; a really absent foreground
        // then ends it only after a full 1.5 s
        assert_eq!(s.tick(game(1400, 7)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(1500, 0)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(2900, 0)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(3100, 0)), Mode::Normal);
    }

    #[test]
    fn game_death_leaves_exclusive_immediately() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        let dead = Tick {
            tracked_alive: false,
            ..t(240, 7)
        };
        assert_eq!(s.tick(dead), Mode::Normal);
    }

    #[test]
    fn alt_tab_to_another_app_leaves_after_it_settles() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        assert_eq!(s.tick(t(300, 13)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(600, 13)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(1000, 13)), Mode::Normal);
    }

    #[test]
    fn azr_own_window_briefly_in_front_does_not_end_exclusive() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        assert_eq!(s.tick(t(500, OWN)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(1200, OWN)), Mode::ExclusiveGame);
        assert_eq!(s.tick(game(1300, 7)), Mode::ExclusiveGame);
    }

    #[test]
    fn own_window_foreground_does_not_pin_exclusive() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        assert_eq!(s.tick(t(500, OWN)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(60000, OWN)), Mode::Normal);
    }

    #[test]
    fn f11_browser_video_is_video_not_game() {
        let mut s = FullscreenState::default();
        for i in 0..10 {
            let f11 = Tick {
                geometry: true,
                busy: true,
                candidate: true,
                zoomed: false,
                browser: true,
                ..t(i * 120, 7)
            };
            assert_eq!(s.tick(f11), Mode::VideoFullscreen);
        }
        // a real D3D signal still wins even from such a window
        let d3d = Tick {
            d3d: true,
            geometry: true,
            browser: true,
            ..t(2000, 7)
        };
        s.tick(d3d);
        assert_eq!(
            s.tick(Tick {
                now_ms: 2120,
                ..d3d
            }),
            Mode::ExclusiveGame
        );
    }

    #[test]
    fn windowed_game_stops_being_exclusive_after_grace() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        assert_eq!(s.tick(t(1000, 7)), Mode::ExclusiveGame);
        assert_eq!(s.tick(t(2600, 7)), Mode::Normal);
    }

    #[test]
    fn video_fullscreen_survives_own_window_focus() {
        let mut s = FullscreenState::default();
        s.tick(chrome(0, true));
        assert_eq!(s.tick(t(5000, OWN)), Mode::VideoFullscreen);
    }

    #[test]
    fn dead_video_owner_ends_video_at_once() {
        let mut s = FullscreenState::default();
        s.tick(chrome(0, true));
        let dead = Tick {
            tracked_alive: false,
            ..t(50, 0)
        };
        assert_eq!(s.tick(dead), Mode::Normal);
    }

    #[test]
    fn game_pid_is_remembered_until_forgotten() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        s.tick(Tick {
            tracked_alive: false,
            ..t(300, 13)
        });
        assert_eq!(s.mode(), Mode::Normal);
        assert_eq!(s.game_pid(), 7);
        s.forget_game();
        assert_eq!(s.game_pid(), 0);
    }

    #[test]
    fn league_game_with_d3d_is_exclusive_not_video() {
        let mut s = FullscreenState::default();
        // first d3d tick is not yet believed, but must not become video either
        assert_eq!(s.tick(game(0, 11936)), Mode::Normal);
        assert_eq!(s.tick(game(120, 11936)), Mode::ExclusiveGame);
        assert_eq!(s.game_pid(), 11936);
    }

    #[test]
    fn video_requires_no_d3d() {
        let mut s = FullscreenState::default();
        let d3d_geo = Tick {
            geometry: true,
            d3d: true,
            candidate: true,
            ..t(0, 5)
        };
        assert_ne!(s.tick(d3d_geo), Mode::VideoFullscreen);
        // a different pid each tick never builds a streak, still never video
        assert_ne!(
            s.tick(Tick {
                pid: 6,
                now_ms: 120,
                ..d3d_geo
            }),
            Mode::VideoFullscreen
        );
    }

    #[test]
    fn alt_tab_out_of_league_does_not_flap_to_normal() {
        let mut s = FullscreenState::default();
        enter_game(&mut s);
        // alt-tab: pid 0, Azr, a shell helper, back and forth for 1.4 s
        let seq = [0, OWN, 0, 13, 0, OWN, 0, 0, OWN, 0, 0, OWN, 0];
        for (i, pid) in seq.iter().enumerate() {
            let now = 200 + i as u64 * 100;
            let m = s.tick(if *pid == 13 {
                Tick {
                    candidate: true,
                    ..t(now, 13)
                }
            } else {
                t(now, *pid)
            });
            assert_eq!(m, Mode::ExclusiveGame, "tick {i}");
        }
    }
}

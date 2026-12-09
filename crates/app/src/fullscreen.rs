use azr_platform::wins::{focus, overlap, tracker};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const WM_FULLSCREEN: u32 = WM_APP + 243;
static ACTIVE_MONITOR: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_GAME_PID: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct FullscreenDetection {
    exclusive_owner: Option<u32>,
    latched_pid: Option<u32>,
    lost_since: Option<Instant>,
    other_since: Option<Instant>,
}

/// One poll's view of the world, for the pure latch decision.
struct Frame {
    pid: u32,
    own_pid: u32,
    detected: bool,
    game_alive: bool,
    now: Instant,
}

const WINDOWED_GRACE: Duration = Duration::from_secs(1);
/// Fullscreen games can briefly hand foreground to the shell or a helper while
/// changing display mode. Keep Stage and other topmost layers suppressed during
/// that handoff; a real Alt+Tab settles after this short grace period.
const FOREGROUND_GRACE: Duration = Duration::from_millis(700);

impl FullscreenDetection {
    /// Keeps "fullscreen" once detected until the game process exits, focus has
    /// settled on another app, or the game stays windowed for a long while.
    /// Fullscreen transitions can replace or hide the game's HWND temporarily,
    /// so HWND validity/iconic state is not a reliable process-lifetime signal.
    fn latch(&mut self, f: Frame) -> bool {
        if f.detected && f.pid != 0 && f.pid != f.own_pid {
            self.latched_pid = Some(f.pid);
            self.lost_since = None;
            self.other_since = None;
            return true;
        }
        let Some(game) = self.latched_pid else {
            return f.detected && f.pid != f.own_pid;
        };
        if !f.game_alive {
            self.latched_pid = None;
            self.lost_since = None;
            self.other_since = None;
            self.exclusive_owner = None;
            return false;
        }
        if f.pid != 0 && f.pid != f.own_pid && f.pid != game {
            let since = *self.other_since.get_or_insert(f.now);
            if f.now.saturating_duration_since(since) >= FOREGROUND_GRACE {
                self.latched_pid = None;
                self.lost_since = None;
                self.other_since = None;
                self.exclusive_owner = None;
                return false;
            }
            return true;
        }
        if f.pid == 0 {
            // Windows may briefly report no foreground window during an
            // exclusive-mode/display-mode switch. Bound this grace so a real
            // minimize or desktop switch still restores the normal desktop.
            let since = *self.other_since.get_or_insert(f.now);
            if f.now.saturating_duration_since(since) >= FOREGROUND_GRACE {
                self.latched_pid = None;
                self.lost_since = None;
                self.other_since = None;
                self.exclusive_owner = None;
                return false;
            }
            self.lost_since = None;
            return true;
        }
        self.other_since = None;
        if f.pid == f.own_pid {
            // Keep fullscreen suppression while the user interacts with Azr.
            self.lost_since = None;
            return true;
        }
        let since = *self.lost_since.get_or_insert(f.now);
        if f.now.saturating_duration_since(since) >= WINDOWED_GRACE {
            self.latched_pid = None;
            self.lost_since = None;
            return false;
        }
        true
    }

    fn observe(
        &mut self,
        foreground_pid: u32,
        geometry: bool,
        exclusive_signal: bool,
        exclusive_candidate: bool,
    ) -> bool {
        if foreground_pid == 0 {
            return geometry;
        }
        // Exclusive games can be letterboxed (for example, 4:3 inside 16:9),
        // so their frame need not cover the full monitor rectangle. A fresh
        // shell signal plus a large, uncaptioned foreground window is stronger
        // evidence than a prior PID: games can hand off to a helper/recreated
        // process while changing display mode.
        if exclusive_signal && exclusive_candidate {
            self.exclusive_owner = Some(foreground_pid);
        }
        geometry || self.exclusive_owner == Some(foreground_pid)
    }
}

thread_local! {
    static DETECTION: std::cell::RefCell<FullscreenDetection> =
        std::cell::RefCell::new(FullscreenDetection::default());
}

pub fn active() -> bool {
    ACTIVE_MONITOR.load(Ordering::Relaxed) != 0
}

/// Keep Stage from managing a process that has entered exclusive fullscreen.
/// Retain the PID until that process exits so a delayed minimize/focus event
/// cannot send the game through Stage after the fullscreen latch is released.
pub fn is_game_window(hwnd: isize) -> bool {
    let game_pid = ACTIVE_GAME_PID.load(Ordering::Relaxed);
    if game_pid == 0 || hwnd == 0 {
        return false;
    }
    let mut window_pid = 0u32;
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            HWND(hwnd as *mut _),
            Some(&mut window_pid),
        );
    }
    window_pid == game_pid
}

pub fn on_window(hwnd: HWND) -> bool {
    let monitor = ACTIVE_MONITOR.load(Ordering::Relaxed);
    monitor != 0 && unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).0 as isize == monitor }
}

pub fn on_point(point: POINT) -> bool {
    let monitor = ACTIVE_MONITOR.load(Ordering::Relaxed);
    monitor != 0 && unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL).0 as isize == monitor }
}

pub fn on_selected() -> bool {
    if !active() {
        return false;
    }
    let (x, y) = crate::display::selected().origin();
    on_point(POINT { x, y })
}

pub fn on_pointer() -> bool {
    if !active() {
        return false;
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).is_ok() && on_point(point) }
}

pub fn foreground_for_overlap() -> isize {
    let foreground = focus::foreground();
    if crate::topmost::is_own_window(foreground) {
        tracker::external_foreground()
    } else {
        foreground
    }
}

#[path = "display_guard.rs"]
pub mod display_guard;

pub fn poll() {
    display_guard::tick();
    let candidate = focus::foreground();
    let geometry = overlap::foreground_fullscreen(candidate);
    let exclusive_signal = unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_BUSY));
    let mut pid = 0u32;
    if candidate != 0 {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                windows::Win32::Foundation::HWND(candidate as *mut _),
                Some(&mut pid),
            );
        }
    }
    let exclusive_candidate =
        exclusive_signal && overlap::foreground_exclusive_candidate(candidate);
    if exclusive_candidate && pid != 0 && pid != std::process::id() {
        ACTIVE_GAME_PID.store(pid, Ordering::Relaxed);
    }
    let protected_game = ACTIVE_GAME_PID.load(Ordering::Relaxed);
    if protected_game != 0 && !azr_platform::process::is_alive(protected_game) {
        let _ = ACTIVE_GAME_PID.compare_exchange(
            protected_game,
            0,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }
    let fullscreen = DETECTION.with(|state| {
        let mut state = state.borrow_mut();
        let detected = state.observe(pid, geometry, exclusive_signal, exclusive_candidate);
        let game_alive = state
            .latched_pid
            .is_none_or(azr_platform::process::is_alive);
        if !game_alive {
            state.exclusive_owner = None;
        }
        let own_pid = std::process::id();
        let latched = state.latch(Frame {
            pid,
            own_pid,
            detected,
            game_alive,
            now: Instant::now(),
        });
        if detected && pid != own_pid && candidate != 0 {
            unsafe {
                MonitorFromWindow(HWND(candidate as *mut _), MONITOR_DEFAULTTONULL).0 as isize
            }
        } else if latched || (detected && pid == own_pid) {
            ACTIVE_MONITOR.load(Ordering::Relaxed)
        } else {
            0
        }
    });
    if ACTIVE_MONITOR.swap(fullscreen, Ordering::Relaxed) == fullscreen {
        return;
    }
    if fullscreen != 0 {
        crate::spotlight::close_for_fullscreen();
        crate::mission::close_for_fullscreen();
        crate::controlcenter::close_for_fullscreen();
        crate::soundmenu::close(false);
    }
    // pid + both detection signals, so a flickering game can be diagnosed from the log.
    azr_platform::log::line(
        "fullscreen",
        &format!(
            "{} pid={pid} exclusive={exclusive_signal} candidate={exclusive_candidate} geometry={geometry}",
            if fullscreen != 0 { "entered" } else { "left" }
        ),
    );
    crate::prefs::broadcast_message(WM_FULLSCREEN);
    if fullscreen == 0 {
        crate::topmost::raise_if_pending();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_f11_video_shows_azr_again_within_a_second() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(100))));
        assert!(!s.latch(frame(7, false, true, t + Duration::from_millis(1200))));
    }

    #[test]
    fn game_flicker_shorter_than_the_grace_keeps_fullscreen() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(100))));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(600))));
        assert!(s.latch(frame(7, true, true, t + Duration::from_millis(900))));
        // detection resets the timer: a new drop gets a fresh grace
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(950))));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(1800))));
    }

    #[test]
    fn detected_on_azr_own_window_is_not_a_game() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(!s.latch(frame(99, true, true, t)));
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(99, true, true, t + Duration::from_millis(50))));
    }

    #[test]
    fn grace_is_not_measured_from_a_stale_timestamp() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(100))));
        assert!(s.latch(frame(99, false, true, t + Duration::from_millis(500))));
        // back to the game, 1.5 s after the first drop but only 0 ms after Azr focus
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(1600))));
        assert!(!s.latch(frame(7, false, true, t + Duration::from_millis(2700))));
    }

    #[test]
    fn latch_always_recovers_once_game_is_gone_or_another_app_is_foreground() {
        let pids = [0u32, 7, 13, 99];
        for pid in pids {
            let mut s = FullscreenDetection::default();
            let t = Instant::now();
            assert!(s.latch(frame(7, true, true, t)));
            // game window gone and nothing detected: always released
            assert!(!s.latch(frame(pid, false, false, t + Duration::from_millis(10))));
            assert!(!s.latch(frame(pid, false, true, t + Duration::from_millis(20))));
        }
        // short focus handoffs must not release fullscreen; a settled switch does
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(13, false, true, t + Duration::from_millis(10))));
        for i in 0..50u64 {
            let pid = [0u32, 99, 7][(i % 3) as usize];
            assert!(s.latch(frame(pid, false, true, t + Duration::from_millis(20 + i))));
        }
        assert!(s.latch(frame(13, false, true, t + Duration::from_millis(1000))));
        assert!(!s.latch(frame(13, false, true, t + Duration::from_millis(1700))));
    }

    #[test]
    fn shell_exclusive_hint_cannot_claim_an_unconfirmed_foreground_window() {
        let mut state = FullscreenDetection::default();
        assert!(!state.observe(13, false, true, false));
        assert!(state.observe(7, false, true, true));
        assert!(!state.observe(13, false, true, false));
    }

    #[test]
    fn exclusive_signal_does_not_follow_alt_tab_to_another_app() {
        let mut state = FullscreenDetection::default();
        assert!(state.observe(7, true, true, true));
        assert!(!state.observe(13, false, true, false));
        assert!(!state.observe(13, false, true, false));
        assert!(state.observe(7, false, true, true));
        assert!(!state.observe(13, false, false, false));
    }

    fn frame(pid: u32, detected: bool, alive: bool, now: Instant) -> Frame {
        Frame {
            pid,
            own_pid: 99,
            detected,
            game_alive: alive,
            now,
        }
    }

    #[test]
    fn game_stays_fullscreen_when_it_briefly_loses_foreground() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        // foreground becomes 0 / nothing for a few hundred ms
        assert!(s.latch(frame(0, false, true, t + Duration::from_millis(400))));
        assert!(s.latch(frame(7, false, true, t + Duration::from_millis(900))));
        assert!(s.latch(frame(7, true, true, t + Duration::from_millis(1200))));
    }

    #[test]
    fn game_stays_fullscreen_when_the_shell_hint_flickers() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.observe(7, true, true, true));
        assert!(s.latch(frame(7, true, true, t)));
        // hint flips off and geometry misses: the confirmed exclusive owner remains latched
        assert!(s.observe(7, false, false, false));
        assert!(s.latch(frame(7, false, true, t + Duration::from_secs(1))));
        assert!(s.observe(7, true, true, true));
        assert!(s.latch(frame(7, true, true, t + Duration::from_secs(2))));
    }

    #[test]
    fn confirmed_game_fullscreen_is_released_when_another_app_takes_focus() {
        let mut s = FullscreenDetection::default();
        assert!(s.observe(7, true, true, true));
        assert!(s.observe(7, false, false, false));
        assert!(!s.observe(13, false, false, false));
    }

    #[test]
    fn switching_to_another_app_ends_fullscreen() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(13, false, true, t + Duration::from_millis(300))));
        assert!(!s.latch(frame(13, false, true, t + Duration::from_millis(1000))));
        // After the switch has settled, returning to a windowed game stays off.
        assert!(!s.latch(frame(7, false, true, t + Duration::from_millis(1300))));
    }

    #[test]
    fn minimizing_the_game_ends_fullscreen() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(!s.latch(frame(0, false, false, t + Duration::from_millis(100))));
    }

    #[test]
    fn azr_own_windows_taking_foreground_do_not_end_fullscreen() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(99, false, true, t + Duration::from_secs(1))));
        assert!(s.latch(frame(99, false, true, t + Duration::from_secs(30))));
    }

    #[test]
    fn game_that_stays_windowed_for_long_stops_being_fullscreen() {
        let mut s = FullscreenDetection::default();
        let t = Instant::now();
        assert!(s.latch(frame(7, true, true, t)));
        assert!(s.latch(frame(7, false, true, t + Duration::from_secs(1))));
        assert!(!s.latch(frame(7, false, true, t + Duration::from_secs(7))));
    }
}

use azr_core::visibility::fullscreen_state::{FullscreenState, Mode, Tick};
use azr_platform::wins::{focus, overlap, tracker};
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const WM_FULLSCREEN: u32 = WM_APP + 243;
static ACTIVE_MONITOR: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_GAME_PID: AtomicU32 = AtomicU32::new(0);
static MODE: AtomicU8 = AtomicU8::new(0);
static START: OnceLock<Instant> = OnceLock::new();

// A Mutex, not a thread_local: `poll()` runs from the timer and from the WinEvent
// hook, which may fire on another thread. Never held across Win32 calls.
static STATE: Mutex<Option<FullscreenState>> = Mutex::new(None);

fn mode_from(v: u8) -> Mode {
    match v {
        1 => Mode::VideoFullscreen,
        2 => Mode::ExclusiveGame,
        _ => Mode::Normal,
    }
}

/// Current fullscreen mode (plain atomic read, safe from any thread/hook).
pub fn state() -> Mode {
    mode_from(MODE.load(Ordering::Relaxed))
}

/// True while a game owns the display: Azr must show, raise and create nothing.
pub fn exclusive() -> bool {
    state() == Mode::ExclusiveGame
}

/// Any fullscreen (video or game): Dock/menu bar hidden.
pub fn active() -> bool {
    ACTIVE_MONITOR.load(Ordering::Relaxed) != 0
}

/// THE answer to "is a game holding the screen?" for every surface: the
/// detector's fullscreen state, or a window of another program covering the
/// whole screen in front (the detector can miss a match, e.g. Azr started
/// mid-match; rebuilding then steals the game's focus, LoL 11/12/2026).
pub fn game_holds_screen() -> bool {
    active() || game_in_front()
}

/// The window in front is a game: the remembered game process, or another
/// program's window covering the whole screen (not the desktop or taskbar).
pub fn game_in_front() -> bool {
    let front = focus::foreground();
    if front == 0 || crate::topmost::is_own_window(front) {
        return false;
    }
    if is_game_window(front) {
        return true;
    }
    let class = azr_platform::wins::enumerate::class_of_window(front);
    !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
        && azr_platform::wins::overlap::primary_fullscreen(front)
}

/// Keep Stage from managing a process that has entered exclusive fullscreen.
/// Retain the PID until that process exits so a delayed minimize/focus event
/// cannot send the game through Stage after the fullscreen state is released.
pub fn is_game_window(hwnd: isize) -> bool {
    let game_pid = ACTIVE_GAME_PID.load(Ordering::Relaxed);
    let arrived = display_guard::arrived_pid();
    if (game_pid == 0 && arrived == 0) || hwnd == 0 {
        return false;
    }
    let mut window_pid = 0u32;
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            HWND(hwnd as *mut _),
            Some(&mut window_pid),
        );
    }
    azr_core::gamemode::game_process(window_pid, game_pid, arrived)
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
#[path = "gamemode.rs"]
pub mod gamemode;

pub fn poll() {
    {
        let _s = crate::stall::Span::new("poll.guard");
        display_guard::tick();
    }
    let candidate = focus::foreground();
    // Read the foreground class once and reuse one overlap/monitor pass for
    // fullscreen geometry, game sizing, browser classification and monitor.
    let class = if candidate != 0 {
        azr_platform::wins::enumerate::class_of_window(candidate)
    } else {
        String::new()
    };
    let foreground = {
        let _s = crate::stall::Span::new("poll.front");
        overlap::foreground_status(candidate, &class)
    };
    let geometry = foreground.is_some_and(|window| window.fullscreen);
    let (d3d, busy) = {
        let _s = crate::stall::Span::new("poll.shell_state");
        crate::shell_state::read((candidate, geometry))
    };
    let mut pid = 0u32;
    if candidate != 0 {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                HWND(candidate as *mut _),
                Some(&mut pid),
            );
        }
    }
    // Windows' own surfaces (the Alt+Tab view covering the screen during a
    // match, Start, the desktop) are never the fullscreen game: explorer.exe
    // never exits, so as "the game" it kept game mode on and the Dock hidden.
    // The fullscreen machine sees them as nothing in front. A browser is never
    // the game either (Windows' D3D flag lags after Alt+Tab to Chrome), but
    // keeps its geometry so a fullscreen video is still seen.
    let shell = candidate != 0 && {
        // Only a CoreWindow needs the exe (Start vs a Game Pass game).
        let exe = if class == "Windows.UI.Core.CoreWindow" {
            azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default()
        } else {
            String::new()
        };
        let file = exe.rsplit(['\\', '/']).next().unwrap_or("");
        azr_core::gamemode::shell_window(&class, file)
    };
    let browser_front = azr_core::gamemode::browser_like(&class);
    let (pid, geometry, d3d, busy) = if shell {
        (0, false, false, false)
    } else if !azr_core::window_dots::may_be_game(
        browser_front,
        crate::window_dots::stretched(candidate),
    ) {
        (pid, geometry, false, false)
    } else {
        (pid, geometry, d3d, busy)
    };
    let exclusive_candidate =
        (d3d || busy) && foreground.is_some_and(|window| window.exclusive_candidate);
    let monitor = if candidate != 0 {
        foreground.map_or_else(
            || unsafe {
                MonitorFromWindow(HWND(candidate as *mut _), MONITOR_DEFAULTTONULL).0 as isize
            },
            |window| window.monitor,
        )
    } else {
        0
    };
    let own_pid = std::process::id();
    let zoomed = foreground.map_or_else(
        || overlap::foreground_zoomed(candidate),
        |window| window.zoomed,
    );
    let browser = overlap::browser_class(&class);
    {
        let _s = crate::stall::Span::new("poll.game");
        gamemode::tick(
            candidate,
            ACTIVE_GAME_PID.load(Ordering::Relaxed),
            d3d,
            &class,
        );
    }
    crate::pointer::tick(gamemode::active(), display_guard::busy());
    let after = crate::stall::Span::new("poll.state");
    let tracked = STATE
        .lock()
        .map(|g| g.as_ref().map_or(0, |s| s.tracked_pid()))
        .unwrap_or(0);
    let game = STATE
        .lock()
        .map(|g| g.as_ref().map_or(0, |s| s.game_pid()))
        .unwrap_or(0);
    let tracked_alive = tracked == 0 || azr_platform::process::is_alive(tracked);
    let game_alive = game == 0 || azr_platform::process::is_alive(game);
    let now_ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let (mode, mon, game_pid) = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let st = guard.get_or_insert_with(FullscreenState::default);
        if !game_alive {
            st.forget_game();
        }
        let mode = st.tick(Tick {
            now_ms,
            pid,
            own_pid,
            geometry,
            d3d,
            busy,
            candidate: exclusive_candidate,
            zoomed,
            browser,
            tracked_alive,
            monitor,
        });
        (mode, st.monitor(), st.game_pid())
    };
    drop(after);
    ACTIVE_GAME_PID.store(game_pid, Ordering::Relaxed);
    crate::game_rest::tick(gamemode::front() && (geometry || d3d), pid, now_ms);
    let prev_mode = mode_from(MODE.swap(mode as u8, Ordering::Relaxed));
    let prev = ACTIVE_MONITOR.swap(mon, Ordering::Relaxed);
    if prev_mode == mode && prev == mon {
        return;
    }
    if prev_mode == Mode::ExclusiveGame && mode != Mode::ExclusiveGame {
        // Surfaces asked to show during the game were ignored: one reconfigure re-syncs them.
        display_guard::owe_reconfigure();
    }
    if mon != 0 {
        crate::spotlight::close_for_fullscreen();
        crate::mission::close_for_fullscreen();
        crate::controlcenter::close_for_fullscreen();
        crate::soundmenu::close(false);
        crate::cc_page::close(false);
        crate::clock_page::close();
    }
    // pid + both detection signals, so a flickering game can be diagnosed from the log.
    azr_platform::log::line(
        "fullscreen",
        &format!(
            "{mode:?} (was {prev_mode:?}) pid={pid} d3d={d3d} busy={busy} candidate={exclusive_candidate} geometry={geometry}"
        ),
    );
    crate::prefs::broadcast_message(WM_FULLSCREEN);
    if mon == 0 || (prev_mode == Mode::ExclusiveGame && mode != Mode::ExclusiveGame) {
        crate::topmost::raise_if_pending();
    }
}

/// Must the volume popup and keys stay with Windows? Like `game_in_front`,
/// but a browser or Electron window covering the screen is video, not a game.
pub fn game_blocks_hud() -> bool {
    let front = focus::foreground();
    // A game session (loading screen, windowed match, Alt+Tab out) leaves the
    // popup to Windows throughout, not only while it is fullscreen.
    // Checked first: this runs on the keyboard hook thread, keep it short.
    // (Game sessions exist only with "pause Stage in games" on.)
    let session = gamemode::active();
    if session {
        return true;
    }
    if front == 0 || crate::topmost::is_own_window(front) {
        return session || exclusive();
    }
    let class = azr_platform::wins::enumerate::class_of_window(front);
    let covers = !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
        && azr_platform::wins::overlap::primary_fullscreen(front);
    azr_core::hud::keys::game_keeps_windows_popup(
        session,
        exclusive(),
        is_game_window(front),
        covers,
        &class,
    )
}

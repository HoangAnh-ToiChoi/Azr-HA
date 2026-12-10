//! Game mode: scores the foreground window with a few cheap signals (Windows'
//! game list, clipped/hidden cursor, exclusive fullscreen, game-library path)
//! and tells Stage and `focus` to keep off while a judged game lives.
//! Rules live in `azr_core::gamemode`; probes in `azr_platform::gamesignals`.
use azr_core::gamemode::{
    exclusive_signal, in_game_library, is_game, stage_is_paused, GameSession, Judged, Signals,
};
use azr_platform::gamesignals;
use azr_platform::wins::focus;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::HWND;

static PAUSED: AtomicBool = AtomicBool::new(false);
/// A judged game is running (whatever the Stage setting says).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// S1 list, filled once by a one-shot thread (empty set until loaded).
static WINDOWS_LIST: OnceLock<HashSet<String>> = OnceLock::new();
static LOADING: AtomicBool = AtomicBool::new(false);

struct Tracker {
    session: GameSession,
    judged: Judged,
    /// Foreground pid whose exe was looked up (one lookup per change).
    last_pid: u32,
    last_path: String,
    last_library: bool,
    /// What the last "on" log line said.
    last_log: String,
}

static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);

/// True while a game runs. Azr's Alt+Tab panel then takes the foreground
/// itself (see `mission::show_mode`), or it would stay behind the game.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// True while Stage must do nothing (setting on and a game is running).
pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

fn window_pid(hwnd: isize) -> u32 {
    let mut pid = 0u32;
    if hwnd != 0 {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                HWND(hwnd as *mut _),
                Some(&mut pid),
            );
        }
    }
    pid
}

fn exe_file(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Loads the S1 list once, on a short-lived thread that exits right after.
fn load_windows_list_once() {
    if WINDOWS_LIST.get().is_none() && !LOADING.swap(true, Ordering::Relaxed) {
        let _ = std::thread::Builder::new()
            .name("azr-gamelist".into())
            .spawn(|| {
                let _ = WINDOWS_LIST.set(gamesignals::windows_game_list());
            });
    }
}

/// Called from the 120 ms fullscreen poll. `covers` = foreground covers its
/// monitor (borderless or exclusive). Cheap: one exe lookup per foreground
/// change; two cursor probes per tick only while a covering window is unjudged.
pub fn tick(foreground: isize, exclusive_game_pid: u32, d3d: bool, covers: bool, browser: bool) {
    let setting = crate::prefs::get().game_mode_pause_stage;
    let mut guard = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    let t = guard.get_or_insert_with(|| Tracker {
        session: GameSession::default(),
        judged: Judged::default(),
        last_pid: 0,
        last_path: String::new(),
        last_library: false,
        last_log: String::new(),
    });
    let was_active = t.session.active();
    if !setting {
        t.session.clear();
    } else {
        load_windows_list_once();
        let own = std::process::id();
        let pid = window_pid(foreground);
        if pid != 0 && pid != own && pid != t.last_pid {
            t.last_pid = pid;
            t.last_path = azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default();
            t.last_library = in_game_library(&t.last_path);
        }
        let exclusive = exclusive_signal(exclusive_game_pid != 0 && exclusive_game_pid == pid, d3d);
        if exclusive && !t.session.is_marked(exclusive_game_pid) {
            t.session.mark(exclusive_game_pid);
            t.last_log = format!("on ({}) signals=S4", exe_file(&t.last_path));
        }
        if pid != 0 && pid != own && !t.session.is_marked(pid) && covers && !browser {
            let listed = WINDOWS_LIST
                .get()
                .is_some_and(|l| l.contains(&t.last_path.to_ascii_lowercase()));
            let s = Signals {
                windows_list: listed,
                cursor_clipped: gamesignals::cursor_clipped_in(foreground),
                cursor_hidden: gamesignals::cursor_hidden(),
                exclusive,
                game_library: t.last_library,
            };
            if t.judged.is_known(&t.last_path) || is_game(&s, covers, browser) {
                t.judged.remember(&t.last_path);
                t.session.mark(pid);
                t.last_log = format!("on ({}) signals={}", exe_file(&t.last_path), s.labels());
            }
        }
        t.session.refresh(azr_platform::process::is_alive);
    }
    let active = t.session.active();
    let log = std::mem::take(&mut t.last_log);
    drop(guard);
    if active != was_active {
        if active {
            azr_platform::log::line("gamemode", &log);
        } else {
            azr_platform::log::line("gamemode", "off");
        }
    }
    ACTIVE.store(active, Ordering::Relaxed);
    focus::set_game_mode(active);
    let paused = stage_is_paused(setting, active);
    if PAUSED.swap(paused, Ordering::Relaxed) != paused {
        // Turn Stage fully off/on instead of freezing it with windows parked.
        crate::stage::resync();
    }
}

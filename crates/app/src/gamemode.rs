//! Game mode: a window in exclusive fullscreen drawing with Direct3D is a
//! game; while its process lives Stage and `focus` keep off. Windows' own
//! surfaces (the Alt+Tab view, Start) never count, so the mode ends when the
//! game exits. Rules live in `azr_core::gamemode`.
use azr_core::gamemode::{exclusive_signal, stage_is_paused, starts_game, GameSession};
use azr_platform::wins::focus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::Win32::Foundation::HWND;

static PAUSED: AtomicBool = AtomicBool::new(false);
/// A game is running (whatever the Stage setting says).
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The window in front belongs to a running game.
static FRONT: AtomicBool = AtomicBool::new(false);

/// The game marked last.
static GAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

static SESSION: Mutex<Option<GameSession>> = Mutex::new(None);

/// True while a game runs. Azr's Alt+Tab panel then takes the foreground
/// itself (see `mission::show_mode`), or it would stay behind the game.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The game marked last, 0 before the first.
pub fn game_pid() -> u32 {
    GAME.load(Ordering::Relaxed)
}

/// As of the last `tick`.
pub fn front() -> bool {
    FRONT.load(Ordering::Relaxed)
}

/// True while Stage must do nothing (setting on and a game is running).
pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub(crate) fn window_pid(hwnd: isize) -> u32 {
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

/// Azr was opened again while the game it closed for still runs: Stage must
/// not take the game for one more window to put aside. Before `stage::init`.
pub fn resume(pid: u32) {
    if !crate::prefs::get().game_mode_pause_stage {
        return;
    }
    SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(GameSession::default)
        .mark(pid);
    super::display_guard::remember_game(pid);
    ACTIVE.store(true, Ordering::Relaxed);
    PAUSED.store(stage_is_paused(true, true), Ordering::Relaxed);
    focus::set_game_mode(true);
    azr_platform::log::line("gamemode", &format!("on again for game pid={pid}"));
    alt_tab_panel(pid);
}

/// Alt+Tab in the match before Azr closes for it. Its keys come from Azr's hook.
fn alt_tab_panel(game: u32) {
    if crate::prefs::get().overview_alt_tab {
        crate::game_panel::start(game, false);
    }
}

/// Called from the 120 ms fullscreen poll. Cheap: one class lookup and one
/// exe lookup only when a new game process is marked.
pub fn tick(foreground: isize, exclusive_game_pid: u32, d3d: bool, class: &str) {
    let setting = crate::prefs::get().game_mode_pause_stage;
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let session = guard.get_or_insert_with(GameSession::default);
    let was_active = session.active();
    let mut marked = None;
    if !setting {
        session.clear();
    } else {
        let pid = window_pid(foreground);
        let exclusive = exclusive_signal(exclusive_game_pid != 0 && exclusive_game_pid == pid, d3d);
        if pid != 0
            && !session.is_marked(pid)
            && (starts_game(exclusive, class)
                || (azr_core::gamemode::windowed_game_class(class)
                    && azr_core::gamemode::windowed_game(
                        class,
                        azr_platform::wins::overlap::primary_fullscreen(foreground),
                    )))
        {
            session.mark(pid);
            marked = Some((pid, class.to_string()));
        }
        // Seen taking the screen while still loading behind another window:
        // game mode starts now, not once the game is in front.
        let arrived = super::display_guard::arrived_pid();
        if arrived != 0 && !session.is_marked(arrived) {
            session.mark(arrived);
            marked = Some((arrived, "took the screen".to_string()));
        }
        session.refresh(azr_platform::process::is_alive);
    }
    let active = session.active();
    let game_front = session.is_marked(window_pid(foreground));
    drop(guard);
    if let Some((pid, class)) = marked {
        GAME.store(pid, Ordering::Relaxed);
        alt_tab_panel(pid);
        let exe = azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default();
        let file = exe.rsplit(['\\', '/']).next().unwrap_or("?").to_string();
        azr_platform::log::line("gamemode", &format!("game pid={pid} {file} ({class})"));
    }
    if active != was_active {
        azr_platform::log::line("gamemode", if active { "on" } else { "off" });
        if !active {
            crate::game_panel::end();
        }
    }
    ACTIVE.store(active, Ordering::Relaxed);
    FRONT.store(game_front, Ordering::Relaxed);
    focus::set_game_mode(active);
    crate::game_typing::tick(active, game_front, foreground);
    let paused = stage_is_paused(setting, active);
    if PAUSED.swap(paused, Ordering::Relaxed) != paused {
        // Turn Stage fully off/on instead of freezing it with windows parked.
        crate::stage::resync();
    }
    // After Stage gave its windows back.
    crate::game_windows::tick(
        active && !was_active,
        active,
        game_front.then_some(foreground),
    );
}

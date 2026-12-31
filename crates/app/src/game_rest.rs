//! Azr closes itself for a game and leaves a small process behind, without a
//! window, hook or graphics, that opens it again. The rule is in
//! `azr_core::game_sleep`.
use crate::{game_typing, prefs, single_instance};
use azr_core::game_sleep::{Entering, Leaving};
use azr_core::window_homes::Waiting;
use azr_platform::{log, process, shell::guard_spawn::spawn_detached, wins::focus};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const ARG: &str = "--game-rest";
/// Given to the Azr opened again: the game when it still runs, else 0.
pub const AFTER: &str = "--after-game";

const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Once the match is left.
const LOOK_AWAY: Duration = Duration::from_millis(100);
/// While the user chooses in the Alt+Tab panel, or has just chosen.
const LOOK_CHOOSING: Duration = Duration::from_millis(30);
/// Windows gets a second between two looks at the other windows.
const HOMES_EVERY: Duration = Duration::from_secs(1);
/// Closing gives the windows and the taskbar back first.
const CLOSING: Duration = Duration::from_secs(20);
/// UniKey's switch back to Vietnamese runs on a thread of this process.
const LAST_SWITCH: Duration = Duration::from_secs(6);

static ENTERING: Mutex<Option<Entering>> = Mutex::new(None);

/// Called from the fullscreen poll; `pid` is the process in front.
pub fn tick(in_game: bool, pid: u32, now_ms: u64) {
    let close = ENTERING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Entering::default)
        .close_now(prefs::get().game_sleep, in_game, now_ms);
    if !close {
        return;
    }
    // Steam's Big Picture covers the screen too, and Steam never closes.
    let exe = azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default();
    if azr_core::gamemode::game_launcher(&exe) {
        return;
    }
    match start(&[ARG, &pid.to_string()]) {
        Ok(()) => {
            crate::window_home::leave();
            log::line(
                "rest",
                &format!("game pid={pid} on: closing until it is left"),
            );
            crate::mainwin::request_quit();
        }
        // Nobody would open Azr again: stay.
        Err(e) => log::line("rest", &format!("no waiting process ({e}), staying open")),
    }
}

fn start(args: &[&str]) -> std::io::Result<()> {
    let args: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_ref()).collect();
    spawn_detached(&std::env::current_exe()?, &args)
}

/// Azr's first steps after a game, before anything looks at the windows.
pub fn take_over(after_game: &Option<String>) {
    let Some(game) = after_game else {
        // Opened by hand during the match: the places are still good. Without
        // a waiting process the file is from another day.
        if single_instance::resting() {
            crate::window_home::take_back();
        }
        return;
    };
    // Switched on later, it must still ask.
    if prefs::get().overview_alt_tab {
        crate::admin_helper::do_not_ask();
    }
    crate::window_home::take_back();
    match game.parse() {
        Ok(pid) if pid != 0 && process::is_alive(pid) => {
            *ENTERING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Entering::again());
            crate::fullscreen::gamemode::resume(pid);
        }
        _ => {}
    }
}

/// The waiting process.
pub fn run(game: u32) {
    log::init(crate::paths::log());
    // The one before may still be finishing: back in the game right after Azr
    // was opened again.
    let asked = Instant::now();
    while !single_instance::first_to_rest() {
        if asked.elapsed() > 2 * LAST_SWITCH {
            log::line("rest", "another one is already waiting");
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    prefs::init();
    // For the threads that read UniKey's icon.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    // Before any window is measured: the sizes must be the real ones.
    unsafe {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let started = Instant::now();
    while single_instance::running() {
        // A slow close is waited for as long as there is a game to come back from.
        if started.elapsed() > CLOSING && !process::is_alive(game) {
            log::line("rest", "Azr did not close");
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if prefs::get().overview_alt_tab {
        crate::game_panel::start(game, true);
    }
    game_typing::resume();
    let mut leaving = Leaving::default();
    let mut homes = crate::window_home::left();
    let mut waiting = homes.as_ref().map(Waiting::new).unwrap_or_default();
    let mut homes_at: Option<Instant> = None;
    let still_on = loop {
        // Opened by hand meanwhile.
        if single_instance::running() {
            return;
        }
        let running = process::is_alive(game);
        let front = focus::foreground();
        let in_front = crate::fullscreen::gamemode::window_pid(front) == game;
        game_typing::tick(running, in_front, front);
        if let Some(homes) = &mut homes {
            if homes_at.is_none_or(|t| t.elapsed() >= HOMES_EVERY) {
                homes_at = Some(Instant::now());
                crate::window_home::while_waiting(&mut waiting, homes, running && in_front);
            }
        }
        // Azr starts once the choice is made, not under the panel.
        if crate::game_panel::open() {
            std::thread::sleep(LOOK_CHOOSING);
            continue;
        }
        // With the game gone its resolution is still changing: wait as usual.
        if crate::game_panel::take_left() && running && !in_front {
            break running;
        }
        if leaving.open_now(running, in_front, started.elapsed().as_millis() as u64) {
            break running;
        }
        std::thread::sleep(if leaving.away() {
            LOOK_AWAY
        } else {
            LOOK_EVERY
        });
    };
    if let Some(homes) = &homes {
        crate::window_home::hand_over(&waiting, homes);
    }
    let game = if still_on { game } else { 0 };
    match start(&[AFTER, &game.to_string()]) {
        Ok(()) => log::line("rest", "game left: Azr opened again"),
        Err(e) => log::line("rest", &format!("Azr could not be opened: {e}")),
    }
    std::thread::sleep(LAST_SWITCH);
    // A choice begun just now is finished first.
    while crate::game_panel::open() {
        std::thread::sleep(LOOK_CHOOSING);
    }
}

//! English in a game, Vietnamese after it, for UniKey and EVKey. The rule is in
//! `azr_core::game_typing`; reading the keyboard's tray icon takes tens of
//! milliseconds, so it runs on a thread of its own, once per way in or out.
use crate::fullscreen::gamemode::window_pid;
use azr_core::game_typing::{must_switch, GameTyping};
use azr_platform::{keys, log, tray, wins::focus};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static STATE: Mutex<Option<GameTyping>> = Mutex::new(None);
/// Only the newest order counts: a game may close while the first one waits.
static ORDER: AtomicU32 = AtomicU32::new(0);
/// UniKey follows the front window, and Explorer the icon, with a short lag.
const SETTLE: Duration = Duration::from_millis(1_200);

/// This process goes on for an Azr that closed during a match.
pub fn resume() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(GameTyping::in_match());
}

/// Called from the fullscreen poll: only a comparison unless the game comes to
/// the front or leaves it.
pub fn tick(running: bool, game_front: bool, foreground: isize) {
    let enabled = crate::prefs::get().game_english;
    let wanted = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(GameTyping::default)
        .next(enabled, running, game_front);
    let Some(wanted) = wanted else { return };
    let order = ORDER.fetch_add(1, Ordering::Relaxed) + 1;
    let game = if wanted == 'E' {
        window_pid(foreground)
    } else {
        0
    };
    let _ = std::thread::Builder::new()
        .name("azr-game-typing".into())
        .spawn(move || {
            let result = switch(wanted, order, game);
            log::line("typing", &format!("{wanted}: {result}"));
            crate::menubar::hint_input();
        });
}

/// `game` is the process to wait for: a game often swaps its first window for
/// another while loading. 0 waits for nothing.
fn switch(wanted: char, order: u32, game: u32) -> &'static str {
    let mut left = 100;
    loop {
        std::thread::sleep(SETTLE);
        if ORDER.load(Ordering::Relaxed) != order {
            return "replaced by a newer switch";
        }
        if game == 0 || window_pid(focus::foreground()) == game {
            break;
        }
        left -= 1;
        if left == 0 {
            return "the game did not stay in front";
        }
    }
    let Some(app) = keys::input_utility() else {
        return "no UniKey or EVKey running";
    };
    let now = keys::input_utility_mode(&app);
    if !must_switch(now, wanted) {
        return if now.is_some() {
            "already there"
        } else {
            "language not readable, left alone"
        };
    }
    if !tray::switch_input_mode(&app) {
        return "not switched: unknown version, or it runs as administrator";
    }
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(100));
        if keys::input_utility_mode(&app) == Some(wanted) {
            return "switched";
        }
    }
    "clicked, not confirmed"
}

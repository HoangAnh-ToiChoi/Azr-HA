//! Writes to the log what changes on screen after Caps Lock is pressed in a
//! game. It only looks: the key goes on to the game untouched.
use azr_core::caps_trace::{changes, EVERY_MS, WATCH_MS};
use azr_platform::{log, screen_look};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const VK_CAPITAL: u32 = 0x14;
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Called on the keyboard hook thread: hands over at once. A held key repeats;
/// one watch at a time.
pub fn pressed() {
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("azr-caps-trace".into())
        .spawn(|| {
            if crate::fullscreen::game_blocks_hud() {
                watch();
            }
            WATCHING.store(false, Ordering::Relaxed);
        });
    if started.is_err() {
        WATCHING.store(false, Ordering::Relaxed);
    }
}

fn watch() {
    let start = Instant::now();
    let mut last = screen_look::look();
    log::line(
        "caps",
        &format!(
            "pressed in {}: brightness {:?} gamma {:?} screen {:?}",
            last.front, last.brightness, last.gamma, last.screen
        ),
    );
    let mut any = false;
    while start.elapsed() < Duration::from_millis(WATCH_MS) {
        std::thread::sleep(Duration::from_millis(EVERY_MS));
        let now = screen_look::look();
        if let Some(what) = changes(&last, &now) {
            any = true;
            log::line(
                "caps",
                &format!("+{} ms {what}", start.elapsed().as_millis()),
            );
            last = now;
        }
    }
    if !any {
        log::line("caps", "nothing changed");
    }
}

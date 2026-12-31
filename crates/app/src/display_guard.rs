//! While a fullscreen game is active its display-mode flips (2560x1440 <->
//! 1680x1050) must not rebuild or move Azr's windows. Surfaces ask `hold()`
//! before reconfiguring; one reconfigure is owed and fired by `tick()` after the
//! game is left and the mode has been stable for `DISPLAY_SETTLE_MS`.
use azr_core::visibility::game_arrival::{covers, fits, needs_whole_screen, Arrival};
use azr_core::visibility::policy::{reconfigure_now, Reconfig};
use azr_platform::shell::appbar;
use azr_platform::wins::{focus, overlap};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static PENDING: AtomicBool = AtomicBool::new(false);
/// The owed reconfigure comes from a game (its mode flips or its end), not
/// from a fullscreen video: only then do the surfaces wait hidden for it.
static OWED_BY_GAME: AtomicBool = AtomicBool::new(false);
static LAST_CHANGE_MS: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
/// The game that switched the display mode, seen before it is in front.
/// Never held across Win32 calls.
static ARRIVAL: Mutex<Option<Arrival>> = Mutex::new(None);
/// Its process, kept until it exits: minimized or left, it is still a game.
static ARRIVED_PID: AtomicU32 = AtomicU32::new(0);

/// The process last seen taking the screen, 0 when none.
pub fn arrived_pid() -> u32 {
    ARRIVED_PID.load(Ordering::Relaxed)
}

/// A game known from before this run.
pub fn remember_game(pid: u32) {
    ARRIVED_PID.store(pid, Ordering::Relaxed);
}

fn arrival() -> Arrival {
    ARRIVAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}

/// Looks for a game window covering the Azr screen and gives it the menu
/// bar's strip: CS2 otherwise lands that much too low and clicks miss.
fn watch_arrival() {
    let (now, changed) = (now_ms(), LAST_CHANGE_MS.load(Ordering::Relaxed));
    let before = arrival();
    if !before.looking(now, changed) {
        return;
    }
    let origin = crate::display::selected().origin();
    let covering =
        |c: &overlap::Cover| covers(&c.class, c.window, c.monitor, c.maximized, c.minimized);
    let found = overlap::cover_of(before.window(), origin)
        .filter(covering)
        .or_else(|| {
            overlap::covers_of_classes(&azr_core::gamemode::GAME_CLASSES, origin)
                .into_iter()
                .find(covering)
        });
    let front = focus::foreground();
    let (after, fit, note) = {
        let mut guard = ARRIVAL.lock().unwrap_or_else(|e| e.into_inner());
        let a = guard.get_or_insert_with(Arrival::default);
        a.step(now, changed, found.as_ref().map(|c| c.hwnd), front);
        // Before `fit_now`: a correction restarts the settling time.
        let note = a.note_now(now);
        let fit = found.as_ref().is_some_and(|c| {
            needs_whole_screen(&c.class) && a.fit_now(now, fits(c.offset, c.window, c.monitor))
        });
        (*a, fit, note)
    };
    if let Some(c) = found.as_ref().filter(|_| note) {
        azr_platform::log::line(
            "fullscreen",
            &format!(
                "game window {} {} in front: {:?} at {:?} on {:?}",
                c.hwnd, c.class, c.window, c.offset, c.monitor
            ),
        );
    }
    if let Some(c) = found.as_ref().filter(|_| fit) {
        let ok = overlap::fit_to_monitor(c.hwnd, origin, c.monitor);
        azr_platform::log::line(
            "fullscreen",
            &format!(
                "game window {} is {:?} at {:?} on {:?}: asked to fit, sent={ok}",
                c.hwnd, c.window, c.offset, c.monitor
            ),
        );
    }
    if after.window() != 0 && after.window() != before.window() {
        let pid = crate::fullscreen::gamemode::window_pid(after.window());
        let exe = azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default();
        if !azr_core::gamemode::game_launcher(&exe) {
            ARRIVED_PID.store(pid, Ordering::Relaxed);
        }
    }
    // Checked on every poll: the same window can be left and come back to.
    let whole =
        found.is_some_and(|c| needs_whole_screen(&c.class)) && after.wants_strip(now, front);
    let switched = if whole {
        appbar::pause_top()
    } else {
        appbar::resume_top()
    };
    if switched || after.window() != before.window() {
        azr_platform::log::line(
            "fullscreen",
            &format!(
                "game window {} -> {}, top strip {}",
                before.window(),
                after.window(),
                if whole { "given to the game" } else { "ours" }
            ),
        );
    }
}

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn game_owns_screen() -> bool {
    arriving() || crate::fullscreen::game_holds_screen()
}

/// A game that switched the display mode is in front or still loading.
fn arriving() -> bool {
    arrival().holding(now_ms(), focus::foreground())
}

fn decision() -> Reconfig {
    let since = now_ms().saturating_sub(LAST_CHANGE_MS.load(Ordering::Relaxed));
    reconfigure_now(game_owns_screen(), PENDING.load(Ordering::Relaxed), since)
}

fn mark_pending() {
    if !PENDING.swap(true, Ordering::Relaxed) {
        azr_platform::log::line("fullscreen", "reconfigure deferred");
    }
}

/// Call from every WM_DISPLAYCHANGE handler (cheap, idempotent).
pub fn note_change() {
    crate::monitor_follow::on_display_change();
    crate::pointer::may_be_reset();
    LAST_CHANGE_MS.store(now_ms(), Ordering::Relaxed);
    watch_arrival();
    if game_owns_screen() {
        OWED_BY_GAME.store(true, Ordering::Relaxed);
        mark_pending();
    }
}

/// True = skip this reconfigure/rebuild now (a later `tick` re-broadcasts once).
pub fn hold() -> bool {
    if decision() == Reconfig::Defer {
        mark_pending();
        true
    } else {
        false
    }
}

/// Owe one WM_PREFS reconfigure (fired by `tick` after fullscreen ends and settles).
pub fn owe_reconfigure() {
    OWED_BY_GAME.store(true, Ordering::Relaxed);
    mark_pending();
}

/// True = a fullscreen app owns the selected display, so Azr must not create or
/// show surfaces now. One reconfigure is owed and fired by `tick` after it ends.
pub fn defer_if_fullscreen() -> bool {
    // Only while the game really holds the screen: tabbed out to the desktop
    // (game still running) Azr must lay out again for the real resolution, or
    // the Dock and menu bar keep the game's size (seen in a LoL match).
    if arriving()
        || crate::fullscreen::on_selected()
        || crate::fullscreen::exclusive()
        || crate::fullscreen::game_in_front()
    {
        mark_pending();
        true
    } else {
        false
    }
}

/// Whether a surface must stay hidden: the game covers it, or the rebuild
/// owed after the game has not run yet (`tick` fires it, then WM_PREFS shows
/// the surfaces again at the real size).
pub fn hides_surfaces(fullscreen_here: bool) -> bool {
    use azr_core::visibility::policy::{owed_by_game, surfaces_hidden};
    surfaces_hidden(
        fullscreen_here,
        owed_by_game(
            PENDING.load(Ordering::Relaxed),
            OWED_BY_GAME.load(Ordering::Relaxed),
        ),
    )
}

/// True while Azr should leave Stage/windows alone (game up, or mode unsettled).
pub fn busy() -> bool {
    game_owns_screen() || PENDING.load(Ordering::Relaxed)
}

/// Polled with the fullscreen detector: fires the single owed reconfigure.
pub fn tick() {
    let pid = arrived_pid();
    if pid != 0 && !azr_platform::process::is_alive(pid) {
        ARRIVED_PID.store(0, Ordering::Relaxed);
    }
    watch_arrival();
    if PENDING.load(Ordering::Relaxed)
        && decision() == Reconfig::Apply
        && PENDING.swap(false, Ordering::Relaxed)
    {
        OWED_BY_GAME.store(false, Ordering::Relaxed);
        azr_platform::log::line("fullscreen", "reconfigure applied");
        crate::prefs::broadcast_message(crate::prefs::WM_PREFS);
    }
}

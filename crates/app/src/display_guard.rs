//! While a fullscreen game is active its display-mode flips (2560x1440 <->
//! 1680x1050) must not rebuild or move Azr's windows. Surfaces ask `hold()`
//! before reconfiguring; one reconfigure is owed and fired by `tick()` after the
//! game is left and the mode has been stable for `DISPLAY_SETTLE_MS`.
use azr_core::visibility::policy::{reconfigure_now, Reconfig};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

static PENDING: AtomicBool = AtomicBool::new(false);
/// The owed reconfigure comes from a game (its mode flips or its end), not
/// from a fullscreen video: only then do the surfaces wait hidden for it.
static OWED_BY_GAME: AtomicBool = AtomicBool::new(false);
static LAST_CHANGE_MS: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn game_owns_screen() -> bool {
    crate::fullscreen::game_holds_screen()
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
    LAST_CHANGE_MS.store(now_ms(), Ordering::Relaxed);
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
    if crate::fullscreen::on_selected()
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
    if PENDING.load(Ordering::Relaxed)
        && decision() == Reconfig::Apply
        && PENDING.swap(false, Ordering::Relaxed)
    {
        OWED_BY_GAME.store(false, Ordering::Relaxed);
        azr_platform::log::line("fullscreen", "reconfigure applied");
        crate::prefs::broadcast_message(crate::prefs::WM_PREFS);
    }
}

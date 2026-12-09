//! While a fullscreen game is active its display-mode flips (2560x1440 <->
//! 1680x1050) must not rebuild or move Azr's windows. Surfaces ask `hold()`
//! before reconfiguring; one reconfigure is owed and fired by `tick()` after the
//! game is left and the mode has been stable for `DISPLAY_SETTLE_MS`.
use azr_core::visibility::policy::{reconfigure_now, Reconfig};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

static PENDING: AtomicBool = AtomicBool::new(false);
static LAST_CHANGE_MS: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn decision() -> Reconfig {
    let since = now_ms().saturating_sub(LAST_CHANGE_MS.load(Ordering::Relaxed));
    reconfigure_now(
        crate::fullscreen::active(),
        PENDING.load(Ordering::Relaxed),
        since,
    )
}

fn mark_pending() {
    if !PENDING.swap(true, Ordering::Relaxed) {
        azr_platform::log::line("fullscreen", "reconfigure deferred");
    }
}

/// Call from every WM_DISPLAYCHANGE handler (cheap, idempotent).
pub fn note_change() {
    LAST_CHANGE_MS.store(now_ms(), Ordering::Relaxed);
    if crate::fullscreen::active() {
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

/// True while Azr should leave Stage/windows alone (game up, or mode unsettled).
pub fn busy() -> bool {
    crate::fullscreen::active() || PENDING.load(Ordering::Relaxed)
}

/// Polled with the fullscreen detector: fires the single owed reconfigure.
pub fn tick() {
    if PENDING.load(Ordering::Relaxed)
        && decision() == Reconfig::Apply
        && PENDING.swap(false, Ordering::Relaxed)
    {
        azr_platform::log::line("fullscreen", "reconfigure applied");
        crate::prefs::broadcast_message(crate::prefs::WM_PREFS);
    }
}

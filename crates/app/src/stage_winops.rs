//! Moves of other apps' windows (park, unpark, bring to front) run here, in
//! order, on one worker thread. Each waits for that app to answer (10-30 ms
//! measured, more for a busy app), which froze Azr's animations when done on
//! the UI thread. One FIFO queue keeps "park then bring back" in order.

use azr_platform::wins::park;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub(super) enum Op {
    /// Park a window (minimized or on screen); the result comes back with `WM_PARKED`.
    Park(isize, String),
    /// Restore a just-minimized window while Stage classifies its minimize event.
    RestoreMinimized(isize),
    /// Complete the user's minimize when Stage declines or cannot queue it.
    MinimizeAgain(isize),
    /// Capture a window's card image (before it is parked).
    Shot(isize, String),
    Unpark(park::Parked),
    Front(isize),
    /// Write the parked-window list (restored on the next start).
    Save(Vec<(park::Parked, String)>),
    /// Load an app's queue-card icon ahead of time (exe icon extraction is
    /// slow the first time, and it used to happen while a card was clicked).
    Icon(String, i32),
    /// Draw the name under an app's queue card ahead of time (name, size).
    Title(String, i32),
    /// Asks Windows, ahead of the first minimize, what is slow only the first
    /// time (~50 ms for live pictures): see `St::warm_queue`.
    Warm(i32),
    /// Answers once every op queued before it has run (see [`flush`]).
    Barrier(std::sync::mpsc::SyncSender<()>),
}

static TX: OnceLock<Mutex<Sender<Op>>> = OnceLock::new();
static CTL: AtomicIsize = AtomicIsize::new(0);
/// Parks done by the worker, waiting for the UI thread.
static PARKED: Mutex<Vec<(isize, String, Option<park::Parked>)>> = Mutex::new(Vec::new());

fn sender(ctl: isize) -> &'static Mutex<Sender<Op>> {
    CTL.store(ctl, Ordering::Relaxed);
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Op>();
        let _ = std::thread::Builder::new()
            .name("azr-winops".into())
            .spawn(move || {
                // Icon extraction uses the shell (COM), like `icons::spawn_worker`.
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(
                        None,
                        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                    );
                }
                for op in rx {
                    match op {
                        Op::RestoreMinimized(hwnd) => {
                            let _ = park::restore_minimize_for_queue(hwnd);
                        }
                        Op::MinimizeAgain(hwnd) => park::minimize_after_early_restore(hwnd),
                        Op::Park(hwnd, app) => {
                            // A window that does not stay parked is put back (refused).
                            let p = park::park_minimized(hwnd).and_then(|p| {
                                if park::is_parked(hwnd) {
                                    Some(p)
                                } else {
                                    park::unpark(&p);
                                    None
                                }
                            });
                            PARKED
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((hwnd, app, p));
                            post_done();
                        }
                        Op::Shot(hwnd, app) => {
                            let b = azr_platform::wins::snapshot::capture(hwnd, 3)
                                .map(|s| crate::window_dots::dress(hwnd, s).bmp);
                            SHOTS
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((app, hwnd, b));
                            post_done();
                        }
                        Op::Unpark(p) => park::unpark(&p),
                        Op::Save(list) => park::save_apps(&super::parked_file(), &list),
                        Op::Title(name, px) => {
                            crate::bar_letters::draw_ahead(name, px, super::TITLE_WEIGHT)
                        }
                        Op::Icon(app, px) => {
                            let b = azr_platform::icons::load(&app, px);
                            ICONS
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((app, px, b));
                            post_done();
                        }
                        Op::Warm(px) => {
                            let _ = azr_ui::capture::supported();
                            // The font of the card names; this thread lives as
                            // long as Azr, so Windows keeps it loaded.
                            let style = azr_platform::text::Style { px, weight: 600 };
                            azr_platform::text::prewarm(&[style], "Azr Ag 09");
                        }
                        Op::Barrier(done) => {
                            let _ = done.send(());
                        }
                        // Windows lets only the UI thread take the foreground:
                        // hand it back there, after the moves queued before it.
                        Op::Front(hwnd) => {
                            // Before the flying picture goes away.
                            crate::window_dots::arrived(hwnd);
                            let ctl = HWND(CTL.load(Ordering::Relaxed) as *mut _);
                            unsafe {
                                let _ = PostMessageW(
                                    Some(ctl),
                                    super::WM_FRONT,
                                    WPARAM(hwnd as usize),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
            });
        Mutex::new(tx)
    })
}

/// Start the worker during Stage initialization so the first minimize does
/// not pay for thread creation on the UI message that begins its animation.
pub(super) fn init(ctl: isize) {
    let _ = sender(ctl);
}

pub(super) fn send(ctl: isize, op: Op) {
    let tx = sender(ctl);
    let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(op);
}

/// Card images taken by the worker, waiting for the UI thread.
static SHOTS: Mutex<Vec<(String, isize, Option<azr_platform::icons::Bitmap>)>> =
    Mutex::new(Vec::new());

/// Icons loaded by the worker, waiting for the UI thread.
static ICONS: Mutex<Vec<(String, i32, Option<azr_platform::icons::Bitmap>)>> =
    Mutex::new(Vec::new());

pub(super) fn take_icons() -> Vec<(String, i32, Option<azr_platform::icons::Bitmap>)> {
    std::mem::take(&mut *ICONS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn post_done() {
    let ctl = HWND(CTL.load(Ordering::Relaxed) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(ctl), super::WM_PARKED, WPARAM(0), LPARAM(0));
    }
}

/// Waits (at most 2 s) until every queued move has run. Turning Stage off
/// must not unpark windows while a park is still queued: that park would run
/// afterwards and leave the window off screen.
pub(super) fn flush() {
    if TX.get().is_none() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    send(CTL.load(Ordering::Relaxed), Op::Barrier(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}

pub(super) fn take_shots() -> Vec<(String, isize, Option<azr_platform::icons::Bitmap>)> {
    std::mem::take(&mut *SHOTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A park finished on the worker that Stage has not taken in yet.
pub(super) fn park_waiting(hwnd: isize) -> bool {
    PARKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(h, _, _)| *h == hwnd)
}

pub(super) fn take_parked() -> Vec<(isize, String, Option<park::Parked>)> {
    std::mem::take(&mut *PARKED.lock().unwrap_or_else(|e| e.into_inner()))
}

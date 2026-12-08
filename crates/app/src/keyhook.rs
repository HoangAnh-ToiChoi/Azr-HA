//! Low-level keyboard hooks on their own thread so a busy UI never lets Windows drop them. Owned by task I.
//!
//! A WH_KEYBOARD_LL hook runs on the thread that installed it and must answer within
//! `LowLevelHooksTimeout`. The UI thread is often busy (animations, window enumeration),
//! so the hooks live on a dedicated high-priority thread with its own message loop.
//! Hook procs only do fast work: atomics, tap state, `SendInput`, `PostMessageW`.
use crate::{launchpad, switcher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WIN_TAP: u32 = 1;
pub const ALT_TAB: u32 = 2;

const WM_SYNC: u32 = WM_APP + 190;
const CHECK_MS: u32 = 30_000;
const REINSTALL_EVERY: Duration = Duration::from_secs(120);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(5);

static WANTED: AtomicU32 = AtomicU32::new(0);

struct Worker {
    thread_id: u32,
    join: JoinHandle<()>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

/// Whether the hook should be installed again: right after a failed install
/// (after a short pause), or periodically in case Windows silently dropped it.
pub fn reinstall_due(since_install: Duration, install_failed: bool) -> bool {
    if install_failed {
        since_install >= RETRY_AFTER_FAILURE
    } else {
        since_install >= REINSTALL_EVERY
    }
}

/// The hook thread is needed exactly while someone wants a hook.
pub fn thread_needed(wanted: u32) -> bool {
    wanted & (WIN_TAP | ALT_TAB) != 0
}

pub fn enable(kind: u32) {
    WANTED.fetch_or(kind, Ordering::Relaxed);
    let mut worker = WORKER.lock().unwrap();
    if worker.is_none() {
        *worker = spawn();
    }
    notify(worker.as_ref());
}

pub fn disable(kind: u32) {
    let wanted = WANTED.fetch_and(!kind, Ordering::Relaxed) & !kind;
    let mut worker = WORKER.lock().unwrap();
    if thread_needed(wanted) {
        notify(worker.as_ref());
        return;
    }
    if let Some(w) = worker.take() {
        unsafe {
            let _ = PostThreadMessageW(w.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = w.join.join();
    }
}

fn notify(worker: Option<&Worker>) {
    if let Some(w) = worker {
        unsafe {
            let _ = PostThreadMessageW(w.thread_id, WM_SYNC, WPARAM(0), LPARAM(0));
        }
    }
}

fn spawn() -> Option<Worker> {
    let (tx, rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("azr-keyhook".into())
        .spawn(move || run(tx))
        .ok()?;
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(thread_id) => Some(Worker { thread_id, join }),
        Err(_) => {
            azr_platform::log::line("keyhook", "hook thread did not start");
            None
        }
    }
}

fn install() -> Option<HHOOK> {
    unsafe {
        let module = GetModuleHandleW(None).ok().map(Into::into);
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) {
            Ok(hook) => Some(hook),
            Err(e) => {
                azr_platform::log::line("keyhook", &format!("install failed: {e}"));
                None
            }
        }
    }
}

fn run(ready: mpsc::Sender<u32>) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg = MSG::default();
        // Touch the queue so PostThreadMessageW from the UI thread has somewhere to land.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let mut hook = install();
        let mut installed_at = Instant::now();
        SetTimer(None, 0, CHECK_MS, None);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_SYNC => {
                    if WANTED.load(Ordering::Relaxed) & WIN_TAP == 0 {
                        launchpad::reset_tap();
                    }
                }
                WM_TIMER if reinstall_due(installed_at.elapsed(), hook.is_none()) => {
                    // Install the new hook before dropping the old one so there is no gap.
                    let fresh = install();
                    if fresh.is_some() {
                        if let Some(old) = hook.take() {
                            let _ = UnhookWindowsHookEx(old);
                        }
                        azr_platform::log::line("keyhook", "hook reinstalled");
                        hook = fresh;
                    }
                    installed_at = Instant::now();
                }
                _ => {}
            }
        }
        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let key = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let wanted = WANTED.load(Ordering::Relaxed);
        if wanted & WIN_TAP != 0 && launchpad::on_key(key, wp) {
            return LRESULT(1);
        }
        if wanted & ALT_TAB != 0 && switcher::on_key(key, wp) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_hook_is_left_alone_until_the_periodic_refresh() {
        assert!(!reinstall_due(Duration::from_secs(30), false));
        assert!(!reinstall_due(Duration::from_secs(119), false));
        assert!(reinstall_due(Duration::from_secs(120), false));
    }

    #[test]
    fn failed_install_is_retried_soon_but_not_in_a_tight_loop() {
        assert!(!reinstall_due(Duration::from_secs(1), true));
        assert!(reinstall_due(Duration::from_secs(5), true));
    }

    #[test]
    fn hook_thread_lives_only_while_a_hook_is_wanted() {
        assert!(!thread_needed(0));
        assert!(thread_needed(WIN_TAP));
        assert!(thread_needed(ALT_TAB));
        assert!(thread_needed(WIN_TAP | ALT_TAB));
    }
}

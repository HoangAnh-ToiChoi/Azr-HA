//! Looks up a new window's app ahead of the UI thread. The first look at an
//! app reads its exe's name from disk and walks the process list (15-30 ms);
//! the answers are remembered, so the window lists that follow take ~1 ms.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::OnceLock;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetWindowThreadProcessId, IsWindowVisible, GA_ROOT,
};

/// Windows handed to the worker and not looked up yet.
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// Whether the worker is still reading: a window list taken now would read
/// the same app a second time, on the caller's thread.
pub fn busy() -> bool {
    WAITING.load(Ordering::Relaxed) > 0
}

/// Returns at once. When the worker is behind, the window is skipped: the UI
/// thread then looks it up itself, as it always did.
pub fn window(hwnd: isize) {
    let h = HWND(hwnd as *mut _);
    // Child windows show by the hundred while an app opens: only its real
    // window may take a place in the queue.
    if unsafe { !IsWindowVisible(h).as_bool() || GetAncestor(h, GA_ROOT) != h } {
        return;
    }
    static WORKER: OnceLock<Option<SyncSender<isize>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = sync_channel::<isize>(64);
        std::thread::Builder::new()
            .name("azr-app-names".into())
            .spawn(move || {
                for hwnd in rx {
                    look_up(hwnd);
                    WAITING.fetch_sub(1, Ordering::Relaxed);
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = worker {
        // Counted before the worker can see it, so it never goes below zero.
        WAITING.fetch_add(1, Ordering::Relaxed);
        if tx.try_send(hwnd).is_err() {
            WAITING.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Whether a window list can name this window without the slow first look.
/// Also true when there is nothing to look up (no process, or a hidden one).
pub fn ready(hwnd: isize) -> bool {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return true;
    }
    let Some(path) = super::enumerate::exe_path_of_pid(pid) else {
        return true;
    };
    crate::process::known_brain(pid, &path)
        .is_some_and(|brain| super::names::known(&brain.unwrap_or(path)))
}

fn look_up(hwnd: isize) {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return;
    }
    let Some(path) = super::enumerate::exe_path_of_pid(pid) else {
        return;
    };
    let app = crate::process::brain_image(pid, &path).unwrap_or(path);
    super::names::friendly(&app);
}

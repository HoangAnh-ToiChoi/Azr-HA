use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PeekMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_MOUSE_LL, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_USER, WM_XBUTTONDOWN,
};

/// The thread that listens, 0 while nothing does.
static LISTENER: AtomicU32 = AtomicU32::new(0);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicU32 = AtomicU32::new(0);
static RECT: [std::sync::atomic::AtomicI32; 4] =
    [const { std::sync::atomic::AtomicI32::new(0) }; 4];

unsafe extern "system" fn proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = wp.0 as u32;
        if matches!(
            m,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            let pt = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
            let (l, t, r, b) = (
                RECT[0].load(Ordering::Relaxed),
                RECT[1].load(Ordering::Relaxed),
                RECT[2].load(Ordering::Relaxed),
                RECT[3].load(Ordering::Relaxed),
            );
            let inside = pt.x >= l && pt.x < r && pt.y >= t && pt.y < b;
            if !inside {
                let packed = ((pt.y as i16 as u16 as u32) << 16) | (pt.x as i16 as u16 as u32);
                let _ = PostMessageW(
                    Some(HWND(TARGET.load(Ordering::Relaxed) as *mut _)),
                    MESSAGE.load(Ordering::Relaxed),
                    WPARAM(0),
                    LPARAM(packed as isize),
                );
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

pub fn begin_dismiss(rect: (i32, i32, i32, i32), target: isize, msg: u32) {
    end_dismiss();
    TARGET.store(target, Ordering::Relaxed);
    MESSAGE.store(msg, Ordering::Relaxed);
    update_dismiss_for(rect, target, msg);
    listen();
}

/// Windows asks the listening thread about every move of the mouse and waits
/// for it: on the interface thread, a busy Azr made the pointer stutter.
fn listen() {
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new()
        .name("azr-mouse".into())
        .spawn(move || unsafe {
            let mut msg = MSG::default();
            // The queue must exist before anyone posts WM_QUIT to it.
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(proc), None, 0);
            let _ = tx.send(hook.is_ok().then(|| GetCurrentThreadId()));
            let Ok(hook) = hook else { return };
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        });
    if started.is_ok() {
        if let Ok(Some(thread)) = rx.recv() {
            LISTENER.store(thread, Ordering::Relaxed);
        }
    }
}

pub fn update_dismiss_for(rect: (i32, i32, i32, i32), target: isize, msg: u32) {
    if TARGET.load(Ordering::Relaxed) != target || MESSAGE.load(Ordering::Relaxed) != msg {
        return;
    }
    RECT[0].store(rect.0, Ordering::Relaxed);
    RECT[1].store(rect.1, Ordering::Relaxed);
    RECT[2].store(rect.2, Ordering::Relaxed);
    RECT[3].store(rect.3, Ordering::Relaxed);
}

pub fn end_dismiss_for(target: isize, msg: u32) {
    if TARGET.load(Ordering::Relaxed) == target && MESSAGE.load(Ordering::Relaxed) == msg {
        end_dismiss();
    }
}

pub fn end_dismiss() {
    let thread = LISTENER.swap(0, Ordering::Relaxed);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

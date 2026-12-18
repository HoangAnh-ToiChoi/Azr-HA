use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, RegisterWindowMessageW};

static BOTTOM: AtomicIsize = AtomicIsize::new(0);
static TOP: AtomicIsize = AtomicIsize::new(0);
/// A game needs the whole screen: the top strip is given back meanwhile.
static TOP_PAUSED: AtomicBool = AtomicBool::new(false);
/// The last top strip asked for (window, screen width, height), put back by
/// `resume_top`.
static TOP_WANTED: Mutex<Option<(isize, i32, i32)>> = Mutex::new(None);

fn want_top(v: Option<(isize, i32, i32)>) {
    *TOP_WANTED.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

fn data(h: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: h,
        ..Default::default()
    }
}

fn reserve(
    slot: &AtomicIsize,
    hwnd: HWND,
    top_edge: bool,
    screen_w: i32,
    screen_h: i32,
    strip_h: i32,
) -> Option<i32> {
    unsafe {
        let mut abd = data(hwnd);
        abd.uCallbackMessage = RegisterWindowMessageW(w!("AzrAppBar"));
        if slot.load(Ordering::Relaxed) != hwnd.0 as isize {
            let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
            if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
                return None;
            }
            slot.store(hwnd.0 as isize, Ordering::Relaxed);
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let bounds = if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcMonitor
        } else {
            RECT {
                left: 0,
                top: 0,
                right: screen_w,
                bottom: screen_h,
            }
        };
        if top_edge {
            abd.uEdge = ABE_TOP;
            abd.rc = RECT {
                bottom: bounds.top + strip_h,
                ..bounds
            };
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.bottom = abd.rc.top + strip_h;
            SHAppBarMessage(ABM_SETPOS, &mut abd);
            Some(abd.rc.bottom)
        } else {
            abd.uEdge = ABE_BOTTOM;
            abd.rc = RECT {
                top: bounds.bottom - strip_h,
                ..bounds
            };
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.top = abd.rc.bottom - strip_h;
            SHAppBarMessage(ABM_SETPOS, &mut abd);
            Some(abd.rc.top)
        }
    }
}

pub fn reserve_bottom(hwnd: HWND, screen_w: i32, screen_h: i32, strip_h: i32) -> Option<i32> {
    reserve(&BOTTOM, hwnd, false, screen_w, screen_h, strip_h)
}

pub fn reserve_top(hwnd: HWND, screen_w: i32, strip_h: i32) -> Option<i32> {
    want_top(Some((hwnd.0 as isize, screen_w, strip_h)));
    if TOP_PAUSED.load(Ordering::Relaxed) {
        return None;
    }
    reserve(&TOP, hwnd, true, screen_w, 0, strip_h)
}

/// Gives the top strip back while a game holds the screen; whoever asks for
/// it meanwhile gets it on `resume_top`. True when this call changed it.
pub fn pause_top() -> bool {
    if TOP_PAUSED.swap(true, Ordering::Relaxed) {
        return false;
    }
    remove(&TOP);
    true
}

/// Takes the top strip again if its window still wants it.
pub fn resume_top() -> bool {
    if !TOP_PAUSED.swap(false, Ordering::Relaxed) {
        return false;
    }
    let wanted = *TOP_WANTED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((hwnd, screen_w, strip_h)) = wanted {
        let hwnd = HWND(hwnd as *mut _);
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            reserve(&TOP, hwnd, true, screen_w, 0, strip_h);
        }
    }
    true
}

fn remove(slot: &AtomicIsize) {
    let h = slot.swap(0, Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let mut abd = data(HWND(h as *mut _));
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
    }
}

pub fn release_top() {
    want_top(None);
    remove(&TOP);
}

pub fn release_bottom() {
    remove(&BOTTOM);
}

pub fn release() {
    want_top(None);
    remove(&BOTTOM);
    remove(&TOP);
}

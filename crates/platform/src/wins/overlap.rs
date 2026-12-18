use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, IsZoomed, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_TOOLWINDOW,
    WS_THICKFRAME,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlap {
    pub overlapped: bool,
    pub fullscreen: bool,
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn is_shell_class(c: &str) -> bool {
    matches!(
        c,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "SimpleWindow"
    )
}

fn frame_rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
        {
            return Some(r);
        }
        GetWindowRect(h, &mut r).ok()?;
    }
    Some(r)
}

fn intersects(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

pub fn visible_on_display(hwnd: isize, display: RECT) -> bool {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
            && !super::enumerate::cloaked(hwnd.0 as isize)
            && frame_rect(hwnd).is_some_and(|frame| intersects(display, frame))
    }
}

fn fullscreen_frame(frame: RECT, monitor: RECT, maximized: bool, style: u32) -> bool {
    const BORDER_TOLERANCE: i32 = 8;
    let captioned = style & WS_CAPTION.0 == WS_CAPTION.0;
    let resizable = style & WS_THICKFRAME.0 != 0;
    !captioned
        && !(maximized && resizable)
        && frame.left <= monitor.left + BORDER_TOLERANCE
        && frame.top <= monitor.top + BORDER_TOLERANCE
        && frame.right >= monitor.right - BORDER_TOLERANCE
        && frame.bottom >= monitor.bottom - BORDER_TOLERANCE
}

#[derive(Clone, Copy)]
pub struct ForegroundStatus {
    frame: RECT,
    pub fullscreen: bool,
    pub exclusive_candidate: bool,
    pub zoomed: bool,
    pub monitor: isize,
}

fn exclusive_candidate_frame(frame: RECT, monitor: RECT, maximized: bool, style: u32) -> bool {
    let captioned = style & WS_CAPTION.0 == WS_CAPTION.0;
    let resizable = style & WS_THICKFRAME.0 != 0;
    let (mw, mh) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    if captioned || (maximized && resizable) || mw <= 0 || mh <= 0 {
        return false;
    }
    let (left, top) = (frame.left.max(monitor.left), frame.top.max(monitor.top));
    let (right, bottom) = (
        frame.right.min(monitor.right),
        frame.bottom.min(monitor.bottom),
    );
    let (w, h) = ((right - left).max(0) as i64, (bottom - top).max(0) as i64);
    let monitor_area = mw as i64 * mh as i64;
    let fills_axis = w * 100 >= mw as i64 * 65 || h * 100 >= mh as i64 * 65;
    // Accept letterboxed and pillarboxed game surfaces without assuming one
    // monitor ratio: common 4:3 through ultrawide modes fill one axis, while
    // ordinary floating windows cover too little of the monitor.
    fills_axis && w * h * 100 >= monitor_area * 20
}

fn on_monitor(fg: isize, monitor: HMONITOR, class: Option<&str>) -> Option<ForegroundStatus> {
    let h = HWND(fg as *mut _);
    unsafe {
        if fg == 0
            || monitor.is_invalid()
            || !IsWindowVisible(h).as_bool()
            || IsIconic(h).as_bool()
            || (class.is_none() && MonitorFromWindow(h, MONITOR_DEFAULTTONULL) != monitor)
        {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let class = class.map(str::to_owned).unwrap_or_else(|| class_of(h));
        if pid == std::process::id() || is_shell_class(&class) {
            return None;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4)
            .is_ok()
            && cloaked != 0
        {
            return None;
        }
        let frame = frame_rect(h)?;
        let maximized = IsZoomed(h).as_bool();
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let got_monitor = GetMonitorInfoW(monitor, &mut info).as_bool();
        let fullscreen = got_monitor && fullscreen_frame(frame, info.rcMonitor, maximized, style);
        let exclusive_candidate =
            got_monitor && exclusive_candidate_frame(frame, info.rcMonitor, maximized, style);
        if !fullscreen && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        Some(ForegroundStatus {
            frame,
            fullscreen,
            exclusive_candidate,
            zoomed: maximized,
            monitor: monitor.0 as isize,
        })
    }
}

/// Collect all foreground geometry used by fullscreen polling in one pass.
/// `class` is supplied by the caller so class lookup is shared with its other
/// foreground classification instead of repeating GetClassNameW.
pub fn foreground_status(fg: isize, class: &str) -> Option<ForegroundStatus> {
    if fg == 0 {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(HWND(fg as *mut _), MONITOR_DEFAULTTONULL) };
    on_monitor(fg, monitor, Some(class))
}

pub fn foreground_fullscreen(fg: isize) -> bool {
    let monitor = unsafe { MonitorFromWindow(HWND(fg as *mut _), MONITOR_DEFAULTTONULL) };
    on_monitor(fg, monitor, None).is_some_and(|window| window.fullscreen)
}

pub fn foreground_exclusive_candidate(fg: isize) -> bool {
    let monitor = unsafe { MonitorFromWindow(HWND(fg as *mut _), MONITOR_DEFAULTTONULL) };
    on_monitor(fg, monitor, None).is_some_and(|window| window.exclusive_candidate)
}

/// True when the foreground window is maximized (a maximized browser is not a game).
pub fn foreground_zoomed(fg: isize) -> bool {
    fg != 0 && unsafe { IsZoomed(HWND(fg as *mut _)).as_bool() }
}

/// Browser / UWP host windows: BUSY there means video, not a game.
pub fn browser_class(class: &str) -> bool {
    matches!(
        class,
        "Chrome_WidgetWin_1" | "MozillaWindowClass" | "ApplicationFrameWindow"
    )
}

pub fn foreground_is_browser(fg: isize) -> bool {
    fg != 0 && browser_class(&class_of(HWND(fg as *mut _)))
}

/// What tells a game covering its monitor from an ordinary window.
#[derive(Clone, Debug)]
pub struct Cover {
    pub hwnd: isize,
    pub class: String,
    /// From the monitor's top-left corner.
    pub offset: (i32, i32),
    pub window: (i32, i32),
    pub monitor: (i32, i32),
    pub maximized: bool,
    pub minimized: bool,
}

/// `hwnd` as seen on the monitor at `origin`; None when it is gone, hidden or
/// on another monitor.
pub fn cover_of(hwnd: isize, origin: (i32, i32)) -> Option<Cover> {
    let h = HWND(hwnd as *mut _);
    unsafe {
        if hwnd == 0 || !IsWindowVisible(h).as_bool() {
            return None;
        }
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if monitor.is_invalid() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let m = info.rcMonitor;
        if (m.left, m.top) != origin {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        Some(Cover {
            hwnd,
            class: class_of(h),
            offset: (r.left - m.left, r.top - m.top),
            window: (r.right - r.left, r.bottom - r.top),
            monitor: (m.right - m.left, m.bottom - m.top),
            maximized: IsZoomed(h).as_bool(),
            minimized: IsIconic(h).as_bool(),
        })
    }
}

/// Puts a game's window exactly on its monitor, without waiting for the game.
pub fn fit_to_monitor(hwnd: isize, origin: (i32, i32), size: (i32, i32)) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER,
    };
    unsafe {
        SetWindowPos(
            HWND(hwnd as *mut _),
            None,
            origin.0,
            origin.1,
            size.0,
            size.1,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
        .is_ok()
    }
}

/// Top-level windows of `classes` on the monitor at `origin`.
pub fn covers_of_classes(classes: &[&str], origin: (i32, i32)) -> Vec<Cover> {
    let mut out = Vec::new();
    for class in classes {
        let name = windows::core::HSTRING::from(*class);
        let mut after = None;
        // Bounded: a window list changing underneath must not loop forever.
        for _ in 0..64 {
            let Ok(h) = (unsafe { FindWindowExW(None, after, &name, None) }) else {
                break;
            };
            out.extend(cover_of(h.0 as isize, origin));
            after = Some(h);
        }
    }
    out
}

pub fn primary_fullscreen(fg: isize) -> bool {
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    on_monitor(fg, monitor, None).is_some_and(|window| window.fullscreen)
}

pub fn evaluate(fg: isize, surface: HWND, area: (i32, i32, i32, i32)) -> Overlap {
    let monitor = unsafe { MonitorFromWindow(surface, MONITOR_DEFAULTTONULL) };
    let Some(window) = on_monitor(fg, monitor, None) else {
        return Overlap::default();
    };
    let bounds = RECT {
        left: area.0,
        top: area.1,
        right: area.2,
        bottom: area.3,
    };
    Overlap {
        overlapped: intersects(window.frame, bounds),
        fullscreen: window.fullscreen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_classification_uses_the_cached_foreground_class() {
        assert!(browser_class("Chrome_WidgetWin_1"));
        assert!(browser_class("MozillaWindowClass"));
        assert!(browser_class("ApplicationFrameWindow"));
        assert!(!browser_class("RiotWindowClass"));
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_window_on_an_adjacent_monitor_does_not_cover_the_dock_display() {
        let display = rect(0, 0, 1920, 1080);
        assert!(!intersects(display, rect(1920, -88, 3360, 812)));
        assert!(intersects(display, rect(1880, -88, 3360, 812)));
        assert!(!intersects(display, rect(-960, -720, 0, 0)));
    }

    #[test]
    fn accepts_small_borderless_gaps_but_not_a_window_leaving_the_taskbar_space() {
        let monitor = rect(-1920, 0, 0, 1080);
        assert!(fullscreen_frame(
            rect(-1918, 1, -3, 1077),
            monitor,
            false,
            0
        ));
        assert!(!fullscreen_frame(
            rect(-1920, 0, 0, 1040),
            monitor,
            false,
            0
        ));
        assert!(!fullscreen_frame(
            rect(-1918, 1, -3, 1077),
            monitor,
            true,
            WS_CAPTION.0
        ));
    }

    #[test]
    fn maximized_custom_chrome_does_not_become_fullscreen_when_the_taskbar_is_hidden() {
        let monitor = rect(0, 1080, 1920, 2160);
        // A maximized WinUI window has a resize frame but no system caption.
        assert!(!fullscreen_frame(
            rect(0, 1080, 1920, 2158),
            monitor,
            true,
            0x15070000
        ));
        assert!(fullscreen_frame(monitor, monitor, false, 0x94020000));
    }

    #[test]
    fn detects_borderless_fullscreen_on_negative_origin_monitor() {
        let monitor = rect(-1920, -200, 0, 880);
        assert!(fullscreen_frame(monitor, monitor, false, 0));
        assert!(fullscreen_frame(
            rect(-1928, -208, 8, 888),
            monitor,
            true,
            0
        ));
    }

    #[test]
    fn rejects_maximized_captioned_windows_and_partial_coverage() {
        let monitor = rect(0, 0, 1920, 1080);
        assert!(!fullscreen_frame(monitor, monitor, true, WS_CAPTION.0));
        assert!(!fullscreen_frame(rect(0, 0, 1920, 1040), monitor, false, 0));
    }
}

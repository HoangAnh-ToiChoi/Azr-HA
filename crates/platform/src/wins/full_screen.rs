//! Gives another app's window the whole screen, for apps without a full screen
//! of their own: the title bar goes away and comes back with the old place.

use std::path::Path;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub struct Before {
    hwnd: isize,
    pid: u32,
    style: i32,
    placement: WINDOWPLACEMENT,
}

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// `None`: Windows refused, as it does for a window running as administrator.
pub fn fill(hwnd: isize) -> Option<Before> {
    let w = h(hwnd);
    let mut placement = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let mut screen = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetWindowPlacement(w, &mut placement).ok()?;
        let monitor = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut screen).as_bool() {
            return None;
        }
        let style = GetWindowLongW(w, GWL_STYLE);
        // Without the last three some apps (Notepad) still get an old title bar
        // painted over their tabs as soon as they are clicked.
        let frame =
            WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;
        let bare = style & !(frame as i32);
        if IsZoomed(w).as_bool() {
            let normal = WINDOWPLACEMENT {
                showCmd: SW_SHOWNORMAL.0 as u32,
                ..placement
            };
            let _ = SetWindowPlacement(w, &normal);
        }
        SetWindowLongW(w, GWL_STYLE, bare & !(WS_MAXIMIZE.0 as i32));
        let before = Before {
            hwnd,
            pid: pid_of(hwnd),
            style,
            placement,
        };
        let r = screen.rcMonitor;
        let placed = SetWindowPos(
            w,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let kept = GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        if placed.is_err() || kept {
            give_back(&before);
            return None;
        }
        Some(before)
    }
}

/// Puts the title bar and the old place back. A minimized window stays
/// minimized and gets its place when it returns; one that waits off screen only
/// gets its title bar, and Stage brings it back as large as it was.
pub fn give_back(before: &Before) {
    let w = h(before.hwnd);
    unsafe {
        if !is_same(before) {
            return;
        }
        SetWindowLongW(w, GWL_STYLE, {
            let state = (WS_MAXIMIZE.0 | WS_MINIMIZE.0) as i32;
            before.style & !state | GetWindowLongW(w, GWL_STYLE) & WS_MINIMIZE.0 as i32
        });
        if IsIconic(w).as_bool() {
            let mut placement = before.placement;
            if placement.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
                placement.flags |= WPF_RESTORETOMAXIMIZED;
            }
            placement.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
            let _ = SetWindowPlacement(w, &placement);
        } else if !super::park::is_parked(before.hwnd) {
            let _ = SetWindowPlacement(w, &before.placement);
        }
        let _ = SetWindowPos(
            w,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn pid_of(hwnd: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h(hwnd), Some(&mut pid)) };
    pid
}

/// Windows gives the number of a closed window to a new one.
pub fn is_same(before: &Before) -> bool {
    before.pid != 0 && pid_of(before.hwnd) == before.pid
}

/// Remembers on disk what `give_back` needs, for when Azr ends unexpectedly.
pub fn save(path: &Path, list: &[Before]) {
    if list.is_empty() {
        let _ = std::fs::remove_file(path);
    } else {
        let lines: Vec<String> = list.iter().map(line).collect();
        let _ = std::fs::write(path, lines.join("\n"));
    }
}

/// Gives back what the last run could not.
pub fn recover(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for before in text.lines().filter_map(parse) {
        let bare = unsafe { GetWindowLongW(h(before.hwnd), GWL_STYLE) } as u32;
        if bare & WS_CAPTION.0 != WS_CAPTION.0 {
            give_back(&before);
        }
    }
    let _ = std::fs::remove_file(path);
}

fn line(b: &Before) -> String {
    let r = b.placement.rcNormalPosition;
    format!(
        "{} {} {} {} {} {} {} {}",
        b.hwnd, b.pid, b.style, b.placement.showCmd, r.left, r.top, r.right, r.bottom
    )
}

fn parse(line: &str) -> Option<Before> {
    let n: Vec<i64> = line
        .split_whitespace()
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let [hwnd, pid, style, show, left, top, right, bottom] = n[..] else {
        return None;
    };
    let side = |v: i64| i32::try_from(v).ok();
    Some(Before {
        hwnd: hwnd as isize,
        pid: u32::try_from(pid).ok()?,
        style: side(style)?,
        placement: WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: u32::try_from(show).ok()?,
            rcNormalPosition: RECT {
                left: side(left)?,
                top: side(top)?,
                right: side(right)?,
                bottom: side(bottom)?,
            },
            ..Default::default()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_left_bare_by_a_crash_is_known_to_the_next_start() {
        let text = "460168 7076 -1798373376 3 -1200 53 800 1333";
        let before = parse(text).unwrap();
        assert_eq!(line(&before), text);
    }

    #[test]
    fn a_damaged_file_is_ignored() {
        for text in [
            "",
            "1 2 3",
            "a b c d e f g h",
            "1 -2 3 4 5 6 7 8",
            "1 2 3 4 5 6 7 99999999999",
        ] {
            assert!(parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_closed_window_is_not_touched() {
        let before = parse("1 4 0 1 0 0 10 10").unwrap();
        assert!(!is_same(&before));
        give_back(&before);
    }
}

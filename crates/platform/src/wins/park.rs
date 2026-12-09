use azr_core::winrect::{keep_title_bar_reachable, shift, unshift, workspace_offset};
use std::path::Path;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SLIVER: i32 = 4;

fn rect_is_parked(r: &RECT) -> bool {
    r.right > 0
        && r.right <= SLIVER + 2
        && r.bottom > 0
        && r.bottom <= SLIVER + 2
        && r.left < -100
        && r.top < -50
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parked {
    pub hwnd: isize,
    pub rect: (i32, i32, i32, i32),
    pub maximized: bool,
    /// Workspace->screen offset used when parking; unpark converts back with
    /// the same offset so the two directions always agree.
    pub offset: (i32, i32),
}

fn h(v: isize) -> HWND {
    HWND(v as *mut _)
}

type Ltrb = azr_core::winrect::Rect;

fn ltrb(r: &RECT) -> Ltrb {
    (r.left, r.top, r.right, r.bottom)
}

fn to_rect(r: Ltrb) -> RECT {
    RECT {
        left: r.0,
        top: r.1,
        right: r.2,
        bottom: r.3,
    }
}

/// (work area, whole monitor) in screen coordinates.
fn areas(mon: HMONITOR) -> Option<(Ltrb, Ltrb)> {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(mon, &mut info)
            .as_bool()
            .then(|| (ltrb(&info.rcWork), ltrb(&info.rcMonitor)))
    }
}

fn areas_of_window(w: HWND) -> Option<(Ltrb, Ltrb)> {
    areas(unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) })
}

fn areas_of_rect(r: Ltrb) -> Option<(Ltrb, Ltrb)> {
    areas(unsafe { MonitorFromRect(&to_rect(r), MONITOR_DEFAULTTONEAREST) })
}

/// Work area (screen coordinates) of the monitor nearest to `r`.
pub fn work_area_of(r: azr_core::winrect::Rect) -> Option<azr_core::winrect::Rect> {
    areas_of_rect(r).map(|(work, _)| work)
}

fn placement(w: HWND) -> Option<WINDOWPLACEMENT> {
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(w, &mut wp).ok()? };
    Some(wp)
}

/// Offset between `rcNormalPosition` (workspace coordinates, shifted by
/// appbars such as the menu bar) and screen coordinates. Tool windows already
/// use screen coordinates.
fn offset_of(w: HWND) -> (i32, i32) {
    let ex = unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 {
        return (0, 0);
    }
    // Workspace coordinates are relative to the PRIMARY monitor's work area,
    // whichever monitor the window is on (and an iconic window has no reliable one).
    let primary = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    areas(primary)
        .map(|(work, mon)| workspace_offset(work, mon))
        .unwrap_or((0, 0))
}

/// A parked window must never keep keyboard focus off-screen.
pub fn give_up_foreground(w: HWND) {
    unsafe {
        if GetForegroundWindow() == w {
            let shell = GetShellWindow();
            if !shell.is_invalid() {
                crate::wins::focus::force_foreground(shell.0 as isize);
            }
        }
    }
}

fn parked_spot(size: (i32, i32)) -> (i32, i32, i32, i32) {
    let (pw, ph) = (size.0.max(200), size.1.max(120));
    (SLIVER - pw, SLIVER - ph, pw, ph)
}

fn move_to_parked_spot(w: HWND, size: (i32, i32)) {
    let (x, y, pw, ph) = parked_spot(size);
    unsafe {
        let _ = SetWindowPos(w, None, x, y, pw, ph, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

pub fn park(hwnd: isize) -> Option<Parked> {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() || IsIconic(w).as_bool() {
            return None;
        }
        let wp = placement(w)?;
        let maximized = IsZoomed(w).as_bool();
        let mut cur = RECT::default();
        GetWindowRect(w, &mut cur).ok()?;
        let offset = offset_of(w);
        let rect = if maximized {
            shift(ltrb(&wp.rcNormalPosition), offset)
        } else {
            ltrb(&cur)
        };
        if rect_is_parked(&cur) {
            return None;
        }
        let size = (cur.right - cur.left, cur.bottom - cur.top);
        if maximized {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        move_to_parked_spot(w, size);
        Some(Parked {
            hwnd,
            rect,
            maximized,
            offset,
        })
    }
}

/// Parks a window the user just minimized: it is restored straight to the
/// parked spot without being activated, so it never flashes on screen.
/// Not minimized: same as [`park`]. A window that refuses to move is put
/// back minimized and `None` is returned.
pub fn park_minimized(hwnd: isize) -> Option<Parked> {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return None;
        }
        if !IsIconic(w).as_bool() {
            return park(hwnd);
        }
        let original = placement(w)?;
        let mut wp = original;
        let maximized = (wp.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0;
        let offset = offset_of(w);
        let rect = shift(ltrb(&wp.rcNormalPosition), offset);
        let size = (rect.2 - rect.0, rect.3 - rect.1);
        let (x, y, pw, ph) = parked_spot(size);
        wp.rcNormalPosition = to_rect(unshift((x, y, x + pw, y + ph), offset));
        wp.flags = WINDOWPLACEMENT_FLAGS(wp.flags.0 & !WPF_RESTORETOMAXIMIZED.0);
        wp.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        SetWindowPlacement(w, &wp).ok()?;
        move_to_parked_spot(w, size);
        if !is_parked(hwnd) {
            let mut back = original;
            back.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
            let _ = SetWindowPlacement(w, &back);
            return None;
        }
        give_up_foreground(w);
        Some(Parked {
            hwnd,
            rect,
            maximized,
            offset,
        })
    }
}

pub fn unpark(p: &Parked) {
    unsafe {
        let w = h(p.hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return;
        }
        let rect = match areas_of_rect(p.rect) {
            Some((work, _)) => keep_title_bar_reachable(p.rect, work),
            None => p.rect,
        };
        if p.maximized {
            if let Some(mut wp) = placement(w) {
                wp.rcNormalPosition = to_rect(unshift(rect, p.offset));
                wp.showCmd = SW_MAXIMIZE.0 as u32;
                if SetWindowPlacement(w, &wp).is_ok() {
                    return;
                }
            }
        }
        let (l, t, r, b) = rect;
        let _ = SetWindowPos(w, None, l, t, r - l, b - t, SWP_NOACTIVATE | SWP_NOZORDER);
        if p.maximized {
            let _ = ShowWindow(w, SW_MAXIMIZE);
        }
    }
}

/// Puts a parked window straight into the minimized state at its saved place,
/// without showing it on screen: the Dock then restores it where it was.
pub fn unpark_minimized(p: &Parked) {
    unsafe {
        let w = h(p.hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return;
        }
        let rect = match areas_of_rect(p.rect) {
            Some((work, _)) => keep_title_bar_reachable(p.rect, work),
            None => p.rect,
        };
        if let Some(mut wp) = placement(w) {
            wp.rcNormalPosition = to_rect(unshift(rect, p.offset));
            let restore_max = if p.maximized {
                WPF_RESTORETOMAXIMIZED.0
            } else {
                0
            };
            wp.flags = WINDOWPLACEMENT_FLAGS(wp.flags.0 | restore_max);
            wp.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
            let _ = SetWindowPlacement(w, &wp);
        }
    }
}

pub fn is_parked(hwnd: isize) -> bool {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h(hwnd), &mut r).is_ok() && rect_is_parked(&r)
    }
}

pub fn save(path: &Path, list: &[Parked]) {
    if list.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    let mut s = String::new();
    for p in list {
        s.push_str(&format!(
            "{} {} {} {} {} {} {} {}\n",
            p.hwnd,
            p.rect.0,
            p.rect.1,
            p.rect.2,
            p.rect.3,
            p.maximized as u8,
            p.offset.0,
            p.offset.1
        ));
    }
    let _ = std::fs::write(path, s);
}

pub fn load(path: &Path) -> Vec<Parked> {
    let Ok(s) = std::fs::read_to_string(path) else {
        return vec![];
    };
    s.lines()
        .filter_map(|l| {
            let v: Vec<i64> = l
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            (v.len() == 6 || v.len() == 8).then(|| Parked {
                hwnd: v[0] as isize,
                rect: (v[1] as i32, v[2] as i32, v[3] as i32, v[4] as i32),
                maximized: v[5] != 0,
                offset: if v.len() == 8 {
                    (v[6] as i32, v[7] as i32)
                } else {
                    (0, 0)
                },
            })
        })
        .collect()
}

pub fn restore_file(path: &Path) -> usize {
    let list = load(path);
    for p in &list {
        if is_parked(p.hwnd) {
            unpark(p);
        }
    }
    let _ = std::fs::remove_file(path);
    list.len()
}

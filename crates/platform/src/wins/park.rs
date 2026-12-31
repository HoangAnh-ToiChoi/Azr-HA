use azr_core::winrect::{shift, unshift, way_back, workspace_offset};
use std::path::Path;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SLIVER: i32 = 4;

fn rect_is_parked(r: &RECT) -> bool {
    azr_core::park_spot::is_parked(ltrb(r))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parked {
    pub hwnd: isize,
    pub rect: (i32, i32, i32, i32),
    pub maximized: bool,
    /// Workspace->screen offset used when parking; unpark converts back with
    /// the same offset so the two directions always agree.
    pub offset: (i32, i32),
    /// Was always-on-top: parking at the bottom drops that, unpark restores it.
    pub topmost: bool,
}

/// Placement saved when Stage undoes a minimize before classifying the event.
/// The original state is needed for burst/failed-queue fallbacks.
static EARLY_RESTORES: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<isize, (Parked, WINDOWPLACEMENT)>>,
> = std::sync::OnceLock::new();

fn early_restores(
) -> std::sync::MutexGuard<'static, std::collections::HashMap<isize, (Parked, WINDOWPLACEMENT)>> {
    EARLY_RESTORES
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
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

fn areas_of_rect(r: Ltrb) -> Option<(Ltrb, Ltrb)> {
    areas(unsafe { MonitorFromRect(&to_rect(r), MONITOR_DEFAULTTONEAREST) })
}

/// Work area (screen coordinates) of the monitor nearest to `r`.
pub fn work_area_of(r: azr_core::winrect::Rect) -> Option<azr_core::winrect::Rect> {
    areas_of_rect(r).map(|(work, _)| work)
}

/// Whether the window comes back to a full screen. One that filled the screen
/// but has its title bar again gets a place with the bar in reach.
pub fn returns_full_screen(p: &mut Parked) -> bool {
    let Some((work, _)) = areas_of_rect(p.rect) else {
        return false;
    };
    if p.maximized || !azr_core::winrect::fills_screen(p.rect, work) {
        return false;
    }
    let home = back_to(h(p.hwnd), p.rect, work);
    let full = home == p.rect;
    p.rect = home;
    full
}

/// [`way_back`], but one that has its title bar again needs it in reach.
fn back_to(w: HWND, saved: Ltrb, work: Ltrb) -> Ltrb {
    let style = unsafe { GetWindowLongW(w, GWL_STYLE) } as u32;
    if style & WS_CAPTION.0 == WS_CAPTION.0 && azr_core::winrect::fills_screen(saved, work) {
        azr_core::winrect::keep_title_bar_reachable(saved, work)
    } else {
        way_back(saved, work)
    }
}

fn placement(w: HWND) -> Option<WINDOWPLACEMENT> {
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(w, &mut wp).ok()? };
    Some(wp)
}

fn restore_minimized(w: HWND, mut placement: WINDOWPLACEMENT) {
    placement.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
    unsafe {
        let _ = SetWindowPlacement(w, &placement);
    }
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

fn is_topmost(w: HWND) -> bool {
    unsafe { GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Rects of the windows currently parked (any step, or the old spot).
fn parked_rects(skip: HWND) -> Vec<Ltrb> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let (out, skip) = &mut *(lparam.0 as *mut (Vec<Ltrb>, HWND));
        let mut r = RECT::default();
        if hwnd != *skip && GetWindowRect(hwnd, &mut r).is_ok() && rect_is_parked(&r) {
            out.push(ltrb(&r));
        }
        BOOL(1)
    }
    let mut state = (Vec::new(), skip);
    unsafe {
        let _ = EnumWindows(
            Some(each),
            LPARAM(&mut state as *mut (Vec<Ltrb>, HWND) as isize),
        );
    }
    state.0
}

/// Serialises pick-a-step-and-move: the window-ops worker and the UI thread
/// (repark) could otherwise both pick the same free step.
static PARK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Steps just handed out, until the (async) move shows in the window list.
static RECENT_STEPS: std::sync::Mutex<Vec<(isize, Ltrb, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// Height of the live menu bar, 0 when it is missing or hidden.
fn menu_bar_height() -> i32 {
    unsafe {
        let Ok(bar) = FindWindowW(windows::core::w!("AzrMenuBar"), None) else {
            return 0;
        };
        let mut r = RECT::default();
        if !IsWindowVisible(bar).as_bool() || GetWindowRect(bar, &mut r).is_err() {
            return 0;
        }
        // The steps hide under the bar only when it sits on the primary
        // monitor's top-left, where windows are parked.
        if r.left != 0 || r.top != 0 {
            return 0;
        }
        (r.bottom - r.top).max(0)
    }
}

/// True when another monitor lies where the parked window would reach.
fn other_monitor_in_the_way(area: Ltrb) -> bool {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
        let (area, hit) = &mut *(lparam.0 as *mut (Ltrb, bool));
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() && info.dwFlags & 1 == 0
        /* MONITORINFOF_PRIMARY */
        {
            let m = info.rcMonitor;
            if m.left < area.2 && m.right > area.0 && m.top < area.3 && m.bottom > area.1 {
                *hit = true;
            }
        }
        BOOL(1)
    }
    let mut state = (area, false);
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(each),
            LPARAM(&mut state as *mut (Ltrb, bool) as isize),
        );
    }
    state.1
}

/// Menu bar height the staircase is built for; 0 (the old single 4x4 spot)
/// when there is no bar to hide under or another monitor would show the steps.
fn staircase_bar(size: (i32, i32)) -> i32 {
    let bar = menu_bar_height();
    if bar <= 0 {
        return 0;
    }
    let area = azr_core::park_spot::spot(0, size, bar);
    let reach = (area.0, area.1, area.2, azr_core::park_spot::MAX_BAR);
    if other_monitor_in_the_way(reach) {
        0
    } else {
        bar
    }
}

fn move_to_parked_spot(w: HWND, size: (i32, i32)) {
    let (l, t, r, b) = pick_parked_spot(w, size);
    unsafe {
        // Keep the app's current Z-order while moving it off-screen. This is
        // how upstream keeps Chromium and other GPU apps painting for WGC.
        // Outside PARK_LOCK: a hung app must not hold the lock (and through
        // repark, the UI thread) while Windows waits for it.
        let _ = SetWindowPos(w, None, l, t, r - l, b - t, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// The staircase step a window will be parked at (reserved for 1 s).
fn pick_parked_spot(w: HWND, size: (i32, i32)) -> Ltrb {
    // Each parked window keeps its own pixel: stacked on one corner, the lower
    // ones stop painting. The window being parked is not parked yet, so it
    // never counts itself.
    let _guard = PARK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let bar = staircase_bar(size);
    // The move runs after the lock is released: steps handed out in the last
    // second count as taken until the window list shows them.
    let mut taken = parked_rects(w);
    let mut recent = RECENT_STEPS.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|(h, _, at)| {
        *h != w.0 as isize && at.elapsed() < std::time::Duration::from_secs(1)
    });
    taken.extend(recent.iter().map(|(_, rect, _)| *rect));
    let step = azr_core::park_spot::lowest_free_step(&taken, bar);
    let (l, t, r, b) = azr_core::park_spot::spot(step, size, bar);
    recent.push((w.0 as isize, (l, t, r, b), std::time::Instant::now()));
    drop(recent);
    drop(_guard);
    (l, t, r, b)
}

/// Puts a parked window back off-screen when something (a game's display mode,
/// a work-area change) pulled it onto the screen. Keeps its current size.
/// Returns false when it is gone, minimized, or still could not be parked.
pub fn repark(hwnd: isize) -> bool {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() || IsIconic(w).as_bool() {
            return false;
        }
        if is_parked(hwnd) {
            return true;
        }
        let mut cur = RECT::default();
        if GetWindowRect(w, &mut cur).is_err() {
            return false;
        }
        move_to_parked_spot(w, (cur.right - cur.left, cur.bottom - cur.top));
        is_parked(hwnd)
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
        let topmost = is_topmost(w);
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
            topmost,
        })
    }
}

/// Restore a just-minimized window without activating it. Stage does this only
/// after confirming that the window is eligible for its minimize-to-queue path.
pub fn restore_minimize_for_queue(hwnd: isize) -> bool {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() || !IsIconic(w).as_bool() {
            return false;
        }
        let Some(original) = placement(w) else {
            return false;
        };
        let offset = offset_of(w);
        let rect = shift(ltrb(&original.rcNormalPosition), offset);
        let saved = Parked {
            hwnd,
            rect,
            maximized: original.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0,
            offset,
            topmost: is_topmost(w),
        };
        let mut restore = original;
        restore.flags = WINDOWPLACEMENT_FLAGS(restore.flags.0 & !WPF_RESTORETOMAXIMIZED.0);
        restore.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        crate::log::line(
            "park",
            &format!(
                "restore_minimize_for_queue hwnd={hwnd} normal={:?} showCmd={}",
                ltrb(&restore.rcNormalPosition),
                restore.showCmd
            ),
        );
        if SetWindowPlacement(w, &restore).is_err() {
            return false;
        }
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        }
        if IsIconic(w).as_bool() {
            return false;
        }
        early_restores().insert(hwnd, (saved, original));
        true
    }
}

/// Complete the user's original minimize if Stage declines the queue action.
pub fn minimize_after_early_restore(hwnd: isize) {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() {
            early_restores().remove(&hwnd);
            return;
        }
        if let Some((_, mut original)) = early_restores().remove(&hwnd) {
            original.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
            let _ = SetWindowPlacement(w, &original);
        } else if !IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_MINIMIZE);
        }
    }
}

/// A window sitting at the parked spot with no saved place (its record was
/// lost): centred on its nearest screen, same size, without taking focus.
/// False when it is not parked or cannot move.
pub fn rescue(hwnd: isize) -> bool {
    unsafe {
        let w = h(hwnd);
        let mut cur = RECT::default();
        if !IsWindow(Some(w)).as_bool()
            || GetWindowRect(w, &mut cur).is_err()
            || !rect_is_parked(&cur)
        {
            return false;
        }
        // The parked spot can touch a monitor left of the main one: always
        // come back on the main screen.
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let Some((work, _)) = areas(primary) else {
            return false;
        };
        let size = (cur.right - cur.left, cur.bottom - cur.top);
        let (l, t, r, b) = azr_core::winrect::centered_in(size, work);
        SetWindowPos(w, Some(HWND_TOP), l, t, r - l, b - t, SWP_NOACTIVATE).is_ok()
    }
}

/// Parks a window the user just minimized: it is restored straight to the
/// parked spot without being activated, so it never flashes on screen.
/// Not minimized: same as [`park`]. A window that refuses to move is put
/// back minimized and `None` is returned.
/// Where a minimized window will come back (its restore rect, screen coords)
/// and whether it was maximized. Read-only: nothing is moved.
pub fn minimized_rect(hwnd: isize) -> Option<(Ltrb, bool)> {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return None;
        }
        let wp = placement(w)?;
        let maximized = (wp.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0;
        Some((shift(ltrb(&wp.rcNormalPosition), offset_of(w)), maximized))
    }
}

pub fn park_minimized(hwnd: isize) -> Option<Parked> {
    unsafe {
        let w = h(hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return None;
        }
        let early = early_restores().remove(&hwnd);
        if !IsIconic(w).as_bool() {
            if let Some((saved, original)) = early {
                let mut cur = RECT::default();
                if GetWindowRect(w, &mut cur).is_err() {
                    restore_minimized(w, original);
                    return None;
                }
                // The minimize event was undone by an earlier worker op. Give
                // Chromium/Electron a paint interval at its restored on-screen
                // location before moving it off-screen; moving immediately
                // leaves DWM/WGC with the black surface created by minimize.
                std::thread::sleep(std::time::Duration::from_millis(100));
                if !IsWindow(Some(w)).as_bool() || IsIconic(w).as_bool() {
                    restore_minimized(w, original);
                    return None;
                }
                if GetWindowRect(w, &mut cur).is_err() {
                    restore_minimized(w, original);
                    return None;
                }
                move_to_parked_spot(w, (cur.right - cur.left, cur.bottom - cur.top));
                if IsIconic(w).as_bool() || !is_parked(hwnd) {
                    restore_minimized(w, original);
                    return None;
                }
                give_up_foreground(w);
                return Some(saved);
            }
            // A window can reach Stage through focus/queue changes without
            // having an early-minimize restore record. Let its current
            // on-screen frame commit before moving a GPU-backed window away.
            // Chromium may otherwise make the first post-park WGC frame black.
            let mut cur = RECT::default();
            GetWindowRect(w, &mut cur).ok()?;
            std::thread::sleep(std::time::Duration::from_millis(100));
            if !IsWindow(Some(w)).as_bool() || IsIconic(w).as_bool() {
                return None;
            }
            return park(hwnd);
        }
        let (saved, original) = match early {
            Some((saved, original)) => (Some(saved), original),
            None => (None, placement(w)?),
        };
        let mut wp = original;
        let maximized = saved
            .map(|p| p.maximized)
            .unwrap_or(wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0);
        let offset = saved.map(|p| p.offset).unwrap_or_else(|| offset_of(w));
        let topmost = saved.map(|p| p.topmost).unwrap_or_else(|| is_topmost(w));
        let rect = saved
            .map(|p| p.rect)
            .unwrap_or_else(|| shift(ltrb(&wp.rcNormalPosition), offset));
        let size = (rect.2 - rect.0, rect.3 - rect.1);
        wp.flags = WINDOWPLACEMENT_FLAGS(wp.flags.0 & !WPF_RESTORETOMAXIMIZED.0);
        // Restore at the last on-screen position first. GPU apps such as
        // Chromium can keep a black composition surface if their first
        // non-minimized frame is created wholly off-screen.
        wp.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        SetWindowPlacement(w, &wp).ok()?;
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        }
        // SetWindowPlacement/ShowWindow are cross-process. Wait briefly for
        // the app to leave its minimized state and paint once before moving it
        // to the parked spot. This runs on the window-ops worker, not the UI.
        for _ in 0..20 {
            if !IsIconic(w).as_bool() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if IsIconic(w).as_bool() {
            restore_minimized(w, original);
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        move_to_parked_spot(w, size);
        if IsIconic(w).as_bool() || !is_parked(hwnd) {
            restore_minimized(w, original);
            return None;
        }
        give_up_foreground(w);
        Some(saved.unwrap_or(Parked {
            hwnd,
            rect,
            maximized,
            offset,
            topmost,
        }))
    }
}

pub fn unpark(p: &Parked) {
    unsafe {
        let w = h(p.hwnd);
        if !IsWindow(Some(w)).as_bool() {
            return;
        }
        let rect = match areas_of_rect(p.rect) {
            Some((work, _)) => back_to(w, p.rect, work),
            None => p.rect,
        };
        crate::log::line(
            "park",
            &format!(
                "unpark hwnd={} rect={rect:?} saved={:?} maximized={}",
                p.hwnd, p.rect, p.maximized
            ),
        );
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
        // Back from the bottom of the Z-order, without taking focus.
        let above = if p.topmost { HWND_TOPMOST } else { HWND_TOP };
        let _ = SetWindowPos(w, Some(above), l, t, r - l, b - t, SWP_NOACTIVATE);
        // Parked on the laptop screen, a window from a screen with another
        // scale (spacedesk at 100 %) rescales itself on the way back and comes
        // back smaller each trip: set the saved size once more, now that it
        // is on its own screen.
        let mut now = RECT::default();
        if !IsIconic(w).as_bool()
            && GetWindowRect(w, &mut now).is_ok()
            && azr_core::winrect::size_needs_setting_again(rect, ltrb(&now))
        {
            crate::log::line(
                "park",
                &format!("unpark resize again hwnd={} got={:?}", p.hwnd, ltrb(&now)),
            );
            let _ = SetWindowPos(w, None, l, t, r - l, b - t, SWP_NOACTIVATE | SWP_NOZORDER);
        }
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
            Some((work, _)) => back_to(w, p.rect, work),
            None => p.rect,
        };
        crate::log::line(
            "park",
            &format!(
                "unpark_minimized hwnd={} rect={rect:?} saved={:?} maximized={}",
                p.hwnd, p.rect, p.maximized
            ),
        );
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

/// Where a window is, in screen coordinates.
pub fn rect_of(hwnd: isize) -> Option<Ltrb> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h(hwnd), &mut r).ok()? };
    Some(ltrb(&r))
}

/// Sends a window down to the taskbar's state without focus and without waiting
/// for its app; shown again it gets `home` (screen coordinates), else its own
/// last place.
pub fn fold(hwnd: isize, home: Option<Ltrb>, maximized: bool) {
    use windows::Win32::UI::WindowsAndMessaging::WPF_ASYNCWINDOWPLACEMENT;
    let w = h(hwnd);
    let Some(mut wp) = placement(w) else { return };
    let zoomed = wp.showCmd == SW_MAXIMIZE.0 as u32;
    if maximized || zoomed {
        wp.flags |= WPF_RESTORETOMAXIMIZED;
    }
    // A maximized window already keeps its own smaller place.
    if let Some(home) = home.filter(|_| !zoomed) {
        wp.rcNormalPosition = to_rect(unshift(home, offset_of(w)));
    }
    wp.flags |= WPF_ASYNCWINDOWPLACEMENT;
    wp.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
    unsafe {
        let _ = SetWindowPlacement(w, &wp);
    }
}

pub fn is_parked(hwnd: isize) -> bool {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h(hwnd), &mut r).is_ok() && rect_is_parked(&r)
    }
}

pub fn save(path: &Path, list: &[Parked]) {
    let with_apps: Vec<(Parked, String)> = list.iter().map(|p| (*p, String::new())).collect();
    save_apps(path, &with_apps);
}

/// Like [`save`], and remembers each window's app key after a tab, so the next
/// run can put the window back into the queue. Older readers skip the key.
pub fn save_apps(path: &Path, list: &[(Parked, String)]) {
    if list.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    let mut s = String::new();
    for (p, app) in list {
        s.push_str(&format!(
            "{} {} {} {} {} {} {} {}",
            p.hwnd,
            p.rect.0,
            p.rect.1,
            p.rect.2,
            p.rect.3,
            p.maximized as u8,
            p.offset.0,
            p.offset.1
        ));
        // Old readers only read the numbers before the first tab.
        if !app.is_empty() || p.topmost {
            s.push('\t');
            s.push_str(&app.replace(['\t', '\n', '\r'], " "));
        }
        if p.topmost {
            s.push_str("\ttop");
        }
        s.push('\n');
    }
    let _ = std::fs::write(path, s);
}

pub fn load(path: &Path) -> Vec<Parked> {
    load_apps(path).into_iter().map(|(p, _)| p).collect()
}

/// Windows saved by [`save_apps`] with their app key (empty for old files).
pub fn load_apps(path: &Path) -> Vec<(Parked, String)> {
    let Ok(s) = std::fs::read_to_string(path) else {
        return vec![];
    };
    s.lines()
        .filter_map(|l| {
            let (nums, rest) = l.split_once('\t').unwrap_or((l, ""));
            let (app, topmost) = match rest.rsplit_once('\t') {
                Some((a, "top")) => (a, true),
                _ => (rest, false),
            };
            let v: Vec<i64> = nums
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            (v.len() == 6 || v.len() == 8).then(|| {
                (
                    Parked {
                        hwnd: v[0] as isize,
                        rect: (v[1] as i32, v[2] as i32, v[3] as i32, v[4] as i32),
                        maximized: v[5] != 0,
                        offset: if v.len() == 8 {
                            (v[6] as i32, v[7] as i32)
                        } else {
                            (0, 0)
                        },
                        topmost,
                    },
                    app.trim().to_string(),
                )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn park_file_keeps_the_app_and_still_reads_old_lines() {
        let path =
            std::env::temp_dir().join(format!("azr_park_roundtrip_{}.txt", std::process::id()));
        let p = Parked {
            hwnd: 77,
            rect: (10, 20, 300, 400),
            maximized: true,
            offset: (0, 24),
            topmost: true,
        };
        save_apps(&path, &[(p, "my apps/chrome.exe".into())]);
        assert_eq!(load_apps(&path), vec![(p, "my apps/chrome.exe".into())]);
        assert_eq!(load(&path), vec![p], "old readers ignore the app key");
        std::fs::write(&path, "5 1 2 3 4 0\n").unwrap();
        assert_eq!(load_apps(&path)[0].1, "");
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod fold_tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, MSG, PM_REMOVE,
        SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };

    #[test]
    #[ignore = "needs a desktop where Azr is not running: Stage takes every minimize"]
    fn a_window_folded_for_a_match_comes_back_exactly_where_it_was() {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("fold"),
                WS_OVERLAPPEDWINDOW,
                10,
                120,
                400,
                300,
                None,
                None,
                None,
                None,
            )
            .expect("a window");
            let pump = || {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            };
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let home = (60, 160, 560, 520);
            fold(hwnd.0 as isize, Some(home), false);
            pump();
            assert!(IsIconic(hwnd).as_bool());
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            pump();
            let back = rect_of(hwnd.0 as isize);
            let _ = DestroyWindow(hwnd);
            assert_eq!(back, Some(home));
        }
    }
}

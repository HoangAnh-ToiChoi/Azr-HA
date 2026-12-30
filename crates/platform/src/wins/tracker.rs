use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDesktopWindow, GetForegroundWindow, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE,
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_REORDER,
    EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

static FOCUS: Mutex<Option<HashMap<isize, i64>>> = Mutex::new(None);
static CALLBACKS: Mutex<Vec<fn()>> = Mutex::new(Vec::new());
static FX_CALLBACKS: Mutex<Vec<fn(u32, isize)>> = Mutex::new(Vec::new());
static HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EXTERNAL_FG: AtomicIsize = AtomicIsize::new(0);
/// Per window: ms timestamp of the last user move-size end (`i64::MAX` while one is in progress).
static USER_MOVE: Mutex<Option<HashMap<isize, i64>>> = Mutex::new(None);

/// Milliseconds since the user last moved/resized `hwnd` by hand (drag,
/// Alt+Space, Win+Shift+Arrow); `Some(0)` while in progress, `None` if never.
pub fn ms_since_user_move(hwnd: isize) -> Option<u64> {
    let t = USER_MOVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&hwnd).copied())?;
    if t == i64::MAX {
        return Some(0);
    }
    Some((now_ms() - t).max(0) as u64)
}

pub fn external_foreground() -> isize {
    EXTERNAL_FG.load(Ordering::Relaxed)
}

fn focus_map() -> MutexGuard<'static, Option<HashMap<isize, i64>>> {
    FOCUS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn recent(hwnd: isize) -> i64 {
    focus_map()
        .as_ref()
        .and_then(|m| m.get(&hwnd).copied())
        .unwrap_or(0)
}

pub fn last_focused_except(exclude: isize, alive: impl Fn(isize) -> bool) -> Option<isize> {
    let map = focus_map();
    map.as_ref()?
        .iter()
        .filter(|(h, _)| **h != exclude && alive(**h))
        .max_by_key(|(_, t)| **t)
        .map(|(h, _)| *h)
}

pub fn prune(alive: impl Fn(isize) -> bool) {
    if let Some(m) = focus_map().as_mut() {
        m.retain(|h, _| alive(*h));
    }
}

unsafe extern "system" fn callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.0.is_null() || id_object != 0 || id_child != 0 {
        return;
    }
    if event == EVENT_SYSTEM_MOVESIZESTART || event == EVENT_SYSTEM_MOVESIZEEND {
        let t = if event == EVENT_SYSTEM_MOVESIZESTART {
            i64::MAX
        } else {
            now_ms()
        };
        USER_MOVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, t);
        if event == EVENT_SYSTEM_MOVESIZESTART {
            return;
        }
    }
    if matches!(
        event,
        EVENT_SYSTEM_FOREGROUND
            | EVENT_SYSTEM_MINIMIZESTART
            | EVENT_SYSTEM_MINIMIZEEND
            | EVENT_OBJECT_DESTROY
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_CLOAKED
            | EVENT_SYSTEM_MOVESIZEEND
            | EVENT_OBJECT_SHOW
            | EVENT_OBJECT_UNCLOAKED
    ) || (event == EVENT_OBJECT_LOCATIONCHANGE && hwnd == GetForegroundWindow())
    {
        let fx: Vec<fn(u32, isize)> = FX_CALLBACKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for f in fx {
            f(event, hwnd.0 as isize);
        }
    }
    if matches!(event, EVENT_OBJECT_UNCLOAKED | EVENT_OBJECT_CLOAKED) {
        return;
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE && hwnd != GetForegroundWindow() {
        let notice = *ON_NOTICE_MOVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(moved) = notice {
            moved(hwnd.0 as isize);
        }
        let moved = *ON_MOVE_BEHIND.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(moved) = moved.filter(|_| is_top_level(hwnd)) {
            moved(hwnd.0 as isize);
        }
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        focus_map()
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, now_ms());
        EXTERNAL_FG.store(hwnd.0 as isize, Ordering::Relaxed);
    }
    let list: Vec<fn()> = CALLBACKS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for f in list {
        f();
    }
}

pub fn install_fx(cb: fn(u32, isize)) {
    FX_CALLBACKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(cb);
}

static ON_REORDER: Mutex<Option<fn()>> = Mutex::new(None);
fn is_top_level(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
    unsafe { GetAncestor(hwnd, GA_ROOT) == hwnd }
}

static ON_MOVE_BEHIND: Mutex<Option<fn(isize)>> = Mutex::new(None);

/// Tells when a window that does not have the focus moves or changes size.
/// For one listener; `None` ends it.
pub fn watch_moves_behind(moved: Option<fn(isize)>) {
    *ON_MOVE_BEHIND.lock().unwrap_or_else(|e| e.into_inner()) = moved;
}

static ON_NOTICE_MOVE: Mutex<Option<fn(isize)>> = Mutex::new(None);

/// Tells when anything that does not have the focus moves, shown or not. For
/// the one listener that places notification windows; it must be cheap.
pub fn watch_notices(moved: fn(isize)) {
    *ON_NOTICE_MOVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(moved);
}

/// Tells when windows change places above and below each other, which an app
/// can do without coming to the front or moving. For one listener, on the
/// thread that asked, which needs a message loop; ends when dropped.
pub struct OrderWatch(HWINEVENTHOOK);

impl OrderWatch {
    pub fn new(on_change: fn()) -> Self {
        *ON_REORDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(on_change);
        let event = EVENT_OBJECT_REORDER;
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        Self(unsafe { SetWinEventHook(event, event, None, Some(reordered), 0, 0, flags) })
    }
}

impl Drop for OrderWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

unsafe extern "system" fn reordered(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Told on the desktop; the many others are about the inside of a window.
    if hwnd != GetDesktopWindow() {
        return;
    }
    let on_change = *ON_REORDER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(on_change) = on_change {
        on_change();
    }
}

pub const EV_FOREGROUND: u32 = EVENT_SYSTEM_FOREGROUND;
pub const EV_MINIMIZE_START: u32 = EVENT_SYSTEM_MINIMIZESTART;
pub const EV_MINIMIZE_END: u32 = EVENT_SYSTEM_MINIMIZEEND;
pub const EV_DESTROY: u32 = EVENT_OBJECT_DESTROY;
pub const EV_MOVESIZE_END: u32 = EVENT_SYSTEM_MOVESIZEEND;
pub const EV_LOCATION: u32 = EVENT_OBJECT_LOCATIONCHANGE;
pub const EV_SHOW: u32 = EVENT_OBJECT_SHOW;
pub const EV_HIDE: u32 = EVENT_OBJECT_HIDE;
pub const EV_CLOAKED: u32 = EVENT_OBJECT_CLOAKED;
pub const EV_UNCLOAKED: u32 = EVENT_OBJECT_UNCLOAKED;

pub fn install(on_change: fn()) {
    CALLBACKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(on_change);
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, Some(&mut pid));
        if !fg.0.is_null() && pid != std::process::id() && EXTERNAL_FG.load(Ordering::Relaxed) == 0
        {
            EXTERNAL_FG.store(fg.0 as isize, Ordering::Relaxed);
        }
    }
    if HOOKED.swap(true, Ordering::Relaxed) {
        return;
    }
    for ev in [
        EVENT_OBJECT_CREATE,
        EVENT_OBJECT_DESTROY,
        EVENT_OBJECT_SHOW,
        EVENT_OBJECT_HIDE,
        EVENT_OBJECT_LOCATIONCHANGE,
        EVENT_SYSTEM_MOVESIZESTART,
        EVENT_SYSTEM_MOVESIZEEND,
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZESTART,
        EVENT_SYSTEM_MINIMIZEEND,
        EVENT_OBJECT_CLOAKED,
        EVENT_OBJECT_UNCLOAKED,
    ] {
        unsafe {
            let _ = SetWinEventHook(
                ev,
                ev,
                None,
                Some(callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        }
    }
}

/// Whether `hwnd` is a normal window Azr may rescue: not a tool/no-activate
/// panel, has a caption, is not maximized and not cloaked.
pub fn rescue_candidate(hwnd: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, IsZoomed, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
    };
    let h = HWND(hwnd as *mut _);
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        azr_core::winrect::rescuable_kind(
            ex & WS_EX_TOOLWINDOW.0 != 0,
            ex & WS_EX_NOACTIVATE.0 != 0,
            style & WS_CAPTION.0 == WS_CAPTION.0,
            IsZoomed(h).as_bool(),
            super::enumerate::cloaked(hwnd),
        )
    }
}

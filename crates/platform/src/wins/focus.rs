use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FlashWindow, GetAncestor, GetClassNameW, GetForegroundWindow, GetShellWindow, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow, GA_ROOT,
    GA_ROOTOWNER, SHOW_WINDOW_CMD, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE, WM_CLOSE,
};

fn h(x: isize) -> HWND {
    HWND(x as *mut _)
}

pub fn is_alive(hwnd: isize) -> bool {
    unsafe { IsWindow(Some(h(hwnd))).as_bool() }
}

pub fn title(hwnd: isize) -> String {
    crate::wins::enumerate::text_of(h(hwnd))
}

/// What lies on top of the bottom-right pixel of `hwnd` (the sliver a parked
/// window leaves on screen): another window hides it from Chromium, which then
/// stops painting. Returns "none" when the window itself is on top.
pub fn describe_cover(hwnd: isize) -> String {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetWindowRect, GetWindowThreadProcessId, WindowFromPoint,
    };
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(h(hwnd), &mut r).is_err() {
            return "unknown".into();
        }
        let top = WindowFromPoint(POINT {
            x: r.right - 1,
            y: r.bottom - 1,
        });
        let root = GetAncestor(top, GA_ROOT);
        let top = if root.0.is_null() { top } else { root };
        if top.0.is_null() || top.0 as isize == hwnd {
            return "none".into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(top, Some(&mut pid));
        format!(
            "{} '{}' pid={pid}",
            crate::wins::enumerate::class_of_window(top.0 as isize),
            title(top.0 as isize)
        )
    }
}

pub fn is_minimized(hwnd: isize) -> bool {
    unsafe { IsIconic(h(hwnd)).as_bool() }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Whether the window at a screen point belongs to Azr itself.
pub fn is_own_at(x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, WindowFromPoint};
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(WindowFromPoint(POINT { x, y }), Some(&mut pid)) };
    pid == std::process::id()
}

pub fn is_desktop(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let root = GetAncestor(h(hwnd), GA_ROOT);
        if root.0.is_null() {
            return false;
        }
        if root == GetShellWindow() {
            return true;
        }
        let mut class = [0u16; 32];
        let len = GetClassNameW(root, &mut class).max(0) as usize;
        matches!(
            String::from_utf16_lossy(&class[..len]).as_str(),
            "Progman" | "WorkerW"
        )
    }
}

/// Whether `target`, or a dialog of it, is the window in front.
pub fn in_front(target: isize) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        !fg.0.is_null() && (fg == h(target) || GetAncestor(fg, GA_ROOTOWNER) == h(target))
    }
}

/// Longest wait for another app to carry out a `show`.
const SHOW_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

/// Whether the app of the window handles messages right now.
fn answers(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_NULL};
    let (w, l) = (WPARAM(0), LPARAM(0));
    unsafe { SendMessageTimeoutW(hwnd, WM_NULL, w, l, SMTO_ABORTIFHUNG, 20, None).0 != 0 }
}

/// `show` for many windows at once: asks and does not look whether it is done.
pub fn ask_show(hwnd: HWND, how: SHOW_WINDOW_CMD) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindowAsync(hwnd, how);
    }
}

/// `ShowWindow` for a window of another app. The plain call returns only when
/// that app has answered: a game that had stopped answering froze all of Azr
/// (LoL, 31/12/2026, Windows closed it as "not responding").
pub fn show(hwnd: HWND, how: SHOW_WINDOW_CMD) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, ShowWindowAsync};
    unsafe {
        if GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId() {
            let _ = ShowWindow(hwnd, how);
            return;
        }
        let _ = ShowWindowAsync(hwnd, how);
        let done = || match how {
            SW_MINIMIZE | SW_SHOWMINNOACTIVE => IsIconic(hwnd).as_bool(),
            SW_SHOW => IsWindowVisible(hwnd).as_bool(),
            _ => !IsIconic(hwnd).as_bool(),
        };
        let start = std::time::Instant::now();
        while start.elapsed() < SHOW_WAIT && !done() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

pub fn activate(target: isize, dock: isize) -> bool {
    activate_with(target, dock, true)
}

/// Brings the window up and never sends it down: a Dock click that is not the
/// "minimize" click must not turn into a minimize when Windows still reports
/// the window as the one in front.
pub fn bring_up(target: isize, dock: isize) -> bool {
    activate_with(target, dock, false)
}

fn activate_with(target: isize, dock: isize, may_minimize: bool) -> bool {
    unsafe {
        let hwnd = h(target);
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }

        let mut fg = GetForegroundWindow();
        if fg.0 as isize == dock {
            if let Some(last) = super::tracker::last_focused_except(dock, is_alive) {
                fg = h(last);
            }
        }
        let is_front = fg == hwnd || GetAncestor(fg, GA_ROOTOWNER) == hwnd;
        if may_minimize && is_front && IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool()
        {
            show(hwnd, SW_MINIMIZE);
            // A busy app does it a moment later; one that answers and is still
            // up has refused.
            return IsIconic(hwnd).as_bool() || !answers(hwnd);
        }

        if !IsWindowVisible(hwnd).as_bool() {
            show(hwnd, SW_SHOW);
        }
        if IsIconic(hwnd).as_bool() && !restore_in_place(target) {
            show(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
            return true;
        }
        raise_async(hwnd);
        if GetForegroundWindow() == hwnd
            || (SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd)
        {
            return true;
        }
        force_foreground(target)
    }
}

/// Milliseconds since the user last clicked or typed anywhere.
pub fn last_input_age_ms() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut info).as_bool() {
            return u64::MAX;
        }
        GetTickCount().wrapping_sub(info.dwTime) as u64
    }
}

pub fn request_close(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(Some(h(hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

static GAME_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Game mode on: `force_foreground` must not attach input queues or fake an
/// Alt key, both of which can make a game lose its mouse capture.
pub fn set_game_mode(on: bool) {
    GAME_MODE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// For a switch the user asked for with the keyboard (Alt+Tab out of a game):
/// takes the foreground like Windows' own Alt+Tab, even in game mode. Leaving
/// the game is exactly what the user wants here.
pub fn force_foreground_user_switch(target: isize) -> bool {
    let was = GAME_MODE.swap(false, std::sync::atomic::Ordering::Relaxed);
    let ok = force_foreground(target);
    GAME_MODE.store(was, std::sync::atomic::Ordering::Relaxed);
    ok
}

/// Shows the window the user picked the way Windows' own Alt+Tab does, and
/// looks whether it came: a game takes a while, and Windows sometimes refuses
/// the first time. No attached input queues, which left the mouse locked in a
/// match. Waits up to 1.5 s: not for the UI thread.
pub fn switch_to(target: isize) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SwitchToThisWindow};
    let hwnd = h(target);
    let start = std::time::Instant::now();
    let there = || in_front(target) && !is_minimized(target);
    for attempt in 1..=3 {
        if !is_alive(target) {
            return false;
        }
        unsafe {
            if is_minimized(target) && !restore_in_place(target) {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            // Windows lets only the program with the last input change what is
            // in front; an empty mouse input counts.
            let nothing = INPUT {
                r#type: INPUT_MOUSE,
                ..Default::default()
            };
            SendInput(&[nothing], size_of::<INPUT>() as i32);
            SwitchToThisWindow(hwnd, true);
        }
        let asked = std::time::Instant::now();
        while !there() && asked.elapsed().as_millis() < 500 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ok = there();
        if ok || attempt == 3 {
            let ms = start.elapsed().as_millis();
            let line = format!("switch to {target}: front={ok} attempt={attempt} {ms} ms");
            crate::log::line("front", &line);
            return ok;
        }
    }
    false
}

/// Unfolds a minimized CS2 without giving it the focus, and waits until its
/// window is back in place: `SW_RESTORE` may focus it first, and the mouse is
/// then off for the whole visit. False = not such a game, or it did not answer
/// in time: restore as usual.
pub fn restore_in_place(target: isize) -> bool {
    use azr_core::visibility::game_arrival::{in_place, place_before_front, PLACE_MS};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, ShowWindowAsync, SW_SHOWNOACTIVATE, WINDOWPLACEMENT,
        WPF_RESTORETOMAXIMIZED,
    };
    let class = super::enumerate::class_of_window(target);
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let maximized = unsafe { GetWindowPlacement(h(target), &mut wp) }.is_ok()
        && wp.flags.contains(WPF_RESTORETOMAXIMIZED);
    if !place_before_front(&class, is_minimized(target), maximized) {
        return false;
    }
    let start = std::time::Instant::now();
    let placed = || unsafe {
        let mut r = windows::Win32::Foundation::RECT::default();
        GetWindowRect(h(target), &mut r).is_ok() && in_place((r.left, r.top), is_minimized(target))
    };
    unsafe {
        let _ = ShowWindowAsync(h(target), SW_SHOWNOACTIVATE);
    }
    while !placed() && (start.elapsed().as_millis() as u64) < PLACE_MS {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let ok = placed();
    crate::log::line(
        "front",
        &format!(
            "game {target} unfolded before the focus: placed={ok} in {} ms",
            start.elapsed().as_millis()
        ),
    );
    ok
}

/// Asks for the window to come to the front and returns at once: Windows does
/// it a moment later. Enough when Azr itself owns the foreground.
pub fn ask_foreground(target: isize) {
    unsafe {
        if IsIconic(h(target)).as_bool() {
            show(h(target), SW_RESTORE);
        }
        let _ = SetForegroundWindow(h(target));
    }
}

/// Logs how long each step of a switch took when the whole took 8 ms or more.
struct Steps(std::time::Instant, Vec<(&'static str, u128)>);

impl Steps {
    fn new() -> Self {
        Steps(std::time::Instant::now(), Vec::new())
    }
    fn done(&mut self, name: &'static str) {
        self.1.push((name, self.0.elapsed().as_millis()));
    }
}

impl Drop for Steps {
    fn drop(&mut self) {
        if self.0.elapsed().as_millis() >= 8 {
            crate::log::line("front", &format!("done at (ms) {:?}", self.1));
        }
    }
}

pub fn force_foreground(target: isize) -> bool {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let hwnd = h(target);
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if !IsWindowVisible(hwnd).as_bool() {
            show(hwnd, SW_SHOW);
        }
        if IsIconic(hwnd).as_bool() && !restore_in_place(target) {
            show(hwnd, SW_RESTORE);
        }
        if GetForegroundWindow() == hwnd {
            return true;
        }
        if GAME_MODE.load(std::sync::atomic::Ordering::Relaxed) {
            return gentle_foreground(hwnd);
        }
        let fg = GetForegroundWindow();
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(fg, None));
        let mut steps = Steps::new();
        // Plainly first: while attached, Windows makes Azr wait for the app in
        // front to repaint as it loses the focus (10-30 ms, measured). Refused
        // or late, the attached way below does it as before.
        raise_async(hwnd);
        if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
            steps.done("plain");
            return true;
        }
        steps.done("plain refused");
        let attached = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        steps.done("attach");
        raise_async(hwnd);
        steps.done("raise");
        let mut ok = SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd;
        steps.done("set");
        if attached {
            let _ = AttachThreadInput(me, other, false);
        }
        steps.done("detach");
        if !ok {
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            raise_async(hwnd);
            ok = SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd;
            steps.done("alt_retry");
        }
        if !ok {
            let _ = FlashWindow(hwnd, true);
        }
        ok
    }
}

/// While a game runs: never attach input queues (the game then keeps the
/// mouse locked in its area). Ask plainly; if Windows refuses, tap Alt then
/// Ctrl (the tap earns the foreground right, Ctrl stops Alt opening a menu)
/// and ask again; wait a little, since the answer can lag (going back into a
/// match took several tries before).
fn gentle_foreground(hwnd: HWND) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VK_CONTROL, VK_MENU,
    };
    let settled = || {
        (0..30).any(|_| unsafe {
            if GetForegroundWindow() == hwnd {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            false
        })
    };
    unsafe {
        if SetForegroundWindow(hwnd).as_bool() && settled() {
            return true;
        }
        let key = |vk: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(vk),
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    ..Default::default()
                },
            },
        };
        let taps = [
            key(VK_MENU.0, false),
            key(VK_MENU.0, true),
            key(VK_CONTROL.0, false),
            key(VK_CONTROL.0, true),
        ];
        SendInput(&taps, size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
        settled()
    }
}

/// Brings `hwnd` to the top without waiting for its app to answer:
/// `BringWindowToTop` blocked Azr's UI 20-40 ms on a busy app (measured).
fn raise_async(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_NOMOVE, SWP_NOSIZE,
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_POPUP,
    };

    /// A window off the screen whose app answers nothing for two seconds.
    fn frozen_app() -> (isize, std::thread::JoinHandle<()>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let app = std::thread::spawn(move || unsafe {
            let made = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Azr test"),
                WS_POPUP,
                -9000,
                -9000,
                50,
                50,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(made, SW_SHOWNOACTIVATE);
            tx.send(made.0 as isize).unwrap();
            std::thread::sleep(Duration::from_secs(2));
            let _ = DestroyWindow(made);
        });
        (rx.recv().unwrap(), app)
    }

    #[test]
    fn a_game_that_does_not_answer_never_freezes_azr() {
        let (game, app) = frozen_app();
        let start = Instant::now();
        show(h(game), SW_MINIMIZE);
        show(h(game), SW_RESTORE);
        assert!(start.elapsed() < Duration::from_millis(1000));
        app.join().unwrap();
    }
}

//! Admin helper: while a program running as administrator (Garena games) is
//! in front, Windows lets Azr hear no keys and move none of its windows. A
//! second copy of azr.exe, started as administrator through a scheduled task,
//! hears Alt+Tab for Azr and brings such windows back when Azr asks.
//! The rule for each key lives in `azr_core::gamemode::admin_relay`.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use azr_core::gamemode::{admin_relay, Relay, RelayKey, RelayState};
use azr_platform::log;
use azr_platform::wins::{elevation, focus};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LMENU, VK_MENU, VK_RMENU, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Command-line switch that turns azr.exe into the helper.
pub const ARG: &str = "--admin-helper";
const CLASS: windows::core::PCWSTR = w!("AzrAdminHelper");
/// Azr -> helper: bring this window (wParam) to the front.
const WM_FRONT: u32 = WM_APP + 1;
const T_ALIVE: usize = 1;

thread_local! {
    static STATE: Cell<RelayState> = const { Cell::new(RelayState { switching: false, tab_held: false }) };
}

fn azr_switcher() -> HWND {
    unsafe {
        FindWindowExW(Some(HWND_MESSAGE), None, w!("AzrSwitcherCtl"), None).unwrap_or_default()
    }
}

fn helper_window() -> HWND {
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None).unwrap_or_default() }
}

// ---------- the helper process ----------

/// Runs the helper until Azr goes away.
pub fn run_helper() {
    if !elevation::current_is_elevated() {
        log::line("admin", "helper not elevated, exiting");
        return;
    }
    unsafe {
        let Ok(_one) = CreateMutexW(None, true, w!("Local\\AzrHA-AdminHelper")) else {
            return;
        };
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            return;
        }
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(helper_proc),
            hInstance: module.into(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Azr-admin"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        ) else {
            return;
        };
        // Azr runs with normal rights: let its messages through.
        for msg in [WM_FRONT, WM_CLOSE] {
            let _ = ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, None);
        }
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(module.into()), 0)
        else {
            log::line("admin", "helper: keyboard hook failed");
            return;
        };
        SetTimer(Some(hwnd), T_ALIVE, 2000, None);
        log::line("admin", "helper running");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
        log::line("admin", "helper stopped");
    }
}

unsafe extern "system" fn helper_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_FRONT => {
            let target = wp.0 as isize;
            let window = HWND(target as *mut _);
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let ok = SetForegroundWindow(window).as_bool()
                || focus::force_foreground_user_switch(target);
            log::line("admin", &format!("front target={target} ok={ok}"));
        }
        WM_TIMER if wp.0 == T_ALIVE => {
            // Azr quit (or crashed): the helper has nothing to serve.
            if azr_switcher().0.is_null() {
                let _ = DestroyWindow(hwnd);
            }
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let vk = key.vkCode as u16;
        let relay = RelayKey {
            tab: vk == VK_TAB.0,
            alt_key: [VK_MENU.0, VK_LMENU.0, VK_RMENU.0].contains(&vk),
            esc: vk == VK_ESCAPE.0,
            down: matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
            alt: key.flags.contains(LLKHF_ALTDOWN),
            ctrl: GetAsyncKeyState(VK_CONTROL.0 as i32) < 0,
            shift: GetAsyncKeyState(VK_SHIFT.0 as i32) < 0,
        };
        let injected = key.flags.contains(LLKHF_INJECTED);
        if !injected && (relay.tab || relay.alt_key || relay.esc) {
            let admin_front = elevation::window_is_elevated(GetForegroundWindow().0 as isize);
            let mut state = STATE.get();
            let action = admin_relay(relay, admin_front, &mut state);
            STATE.set(state);
            let azr = azr_switcher();
            let post = |msg: u32, w: usize| {
                let _ = PostMessageW(Some(azr), msg, WPARAM(w), LPARAM(1));
            };
            match action {
                Relay::Pass => {}
                Relay::Swallow => return LRESULT(1),
                Relay::Step { backwards } => {
                    post(crate::switcher::WM_OVERVIEW, backwards as usize);
                    return LRESULT(1);
                }
                Relay::Accept => post(crate::switcher::WM_OVERVIEW_ACCEPT, 0),
                Relay::Cancel => {
                    post(crate::switcher::WM_OVERVIEW_CANCEL, 0);
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// ---------- Azr's side ----------

static STARTING: AtomicBool = AtomicBool::new(false);
/// The admin prompt is shown at most once per run: a "No" is not asked again.
static ASKED: AtomicBool = AtomicBool::new(false);

/// Start the helper if the setting is on and it is not running yet.
/// The first time, registers its task (Windows asks for admin once).
pub fn ensure_running() {
    if !crate::prefs::get().admin_games || !helper_window().0.is_null() {
        return;
    }
    if STARTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("azr-admin-start".into())
        .spawn(|| {
            use azr_platform::startup;
            let ready = startup::admin_task_exists()
                || (!ASKED.swap(true, Ordering::AcqRel)
                    && std::env::current_exe()
                        .is_ok_and(|exe| startup::create_admin_task(&exe, ARG)));
            let ran = ready && startup::run_admin_task();
            log::line("admin", &format!("start task ready={ready} ran={ran}"));
            STARTING.store(false, Ordering::Release);
        });
}

/// Setting turned off: stop the helper.
pub fn stop() {
    let helper = helper_window();
    if !helper.0.is_null() {
        unsafe {
            let _ = PostMessageW(Some(helper), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Bring a window of an administrator program to the front through the
/// helper. False when it is a normal window or the helper is not running.
pub fn front(hwnd: isize) -> bool {
    let helper = helper_window();
    if helper.0.is_null() || !elevation::window_is_elevated(hwnd) {
        return false;
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(helper, Some(&mut pid));
        // Azr holds the foreground right now (its switcher): pass it on.
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
        PostMessageW(Some(helper), WM_FRONT, WPARAM(hwnd as usize), LPARAM(0)).is_ok()
    }
}

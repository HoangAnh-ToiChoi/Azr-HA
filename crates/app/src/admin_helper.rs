//! Admin helper: while a program running as administrator (Garena games) is
//! in front, Windows lets Azr hear no keys and move none of its windows. A
//! second copy of azr.exe, started as administrator through a scheduled task,
//! brings such windows back when they are picked in Azr's switcher. That copy
//! lives in Program Files, where only an administrator can replace it.

use std::sync::atomic::{AtomicBool, Ordering};

use azr_core::admin_helper::{next_step, Step};
use azr_platform::wins::{elevation, focus};
use azr_platform::{admin_task, launch, log, startup};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Command-line switch that turns azr.exe into the helper.
pub const ARG: &str = "--admin-helper";
/// Elevated copy of Azr that installs the helper: `--admin-setup DOMAIN\user`.
pub const SETUP_ARG: &str = "--admin-setup";
/// Uninstaller: take the helper and its task away again.
pub const REMOVE_ARG: &str = "--admin-remove";
const CLASS: windows::core::PCWSTR = w!("AzrAdminHelper");
/// Azr -> helper: bring this window (wParam) to the front.
const WM_FRONT: u32 = WM_APP + 1;
const T_ALIVE: usize = 1;

fn azr_switcher() -> HWND {
    unsafe {
        FindWindowExW(Some(HWND_MESSAGE), None, w!("AzrSwitcherCtl"), None).unwrap_or_default()
    }
}

fn helper_window() -> HWND {
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None).unwrap_or_default() }
}

// ---------- the helper process ----------

/// Runs the helper until Azr goes away. Changing what this process does?
/// Raise `VERSION` in `azr_core::admin_helper`, or installed helpers stay old.
pub fn run_helper() {
    if !elevation::current_is_elevated() {
        log::init(crate::paths::log());
        log::line("admin", "helper not elevated, exiting");
        return;
    }
    // A task from an older Azr still starts azr.exe in Azr's own folder.
    if !admin_task::is_installed_helper() {
        return;
    }
    if let Some(path) = admin_task::log() {
        log::init(path);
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
        // No keyboard hook: in a match Alt+Tab belongs to Windows (a switcher
        // taking the foreground threw LoL out of the match), and an admin
        // process watching every key is what anti-cheats look for. The helper
        // only brings an admin game back when it is picked in Azr's switcher.
        SetTimer(Some(hwnd), T_ALIVE, 2000, None);
        log::line("admin", "helper running");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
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

// ---------- installing and removing it (elevated, after one prompt) ----------

pub fn run_setup(user: Option<String>) -> bool {
    elevation::current_is_elevated() && user.is_some_and(|user| admin_task::install(&user, ARG))
}

pub fn run_remove() -> bool {
    if elevation::current_is_elevated() {
        return admin_task::remove();
    }
    !admin_task::leftovers() || elevated_self(REMOVE_ARG)
}

fn elevated_self(params: &str) -> bool {
    std::env::current_exe()
        .is_ok_and(|exe| launch::run_elevated_and_wait(&exe.display().to_string(), params))
}

// ---------- Azr's side ----------

static STARTING: AtomicBool = AtomicBool::new(false);
/// The admin prompt is shown at most once per run: a "No" is not asked again.
static ASKED: AtomicBool = AtomicBool::new(false);
/// Looked at the installed helper once: a helper left running by an older Azr
/// must not hide that its task still points at the writable folder.
static CHECKED: AtomicBool = AtomicBool::new(false);

/// Opened again after a game is the same run to the user: no new admin prompt.
pub fn do_not_ask() {
    ASKED.store(true, Ordering::Release);
}

/// Follow the "Azr's Alt+Tab" setting: on, install (Windows asks for admin
/// once) and start the helper; off, stop it.
pub fn sync() {
    let on = wanted();
    if !on {
        stop();
    }
    if CHECKED.load(Ordering::Acquire) && (!on || !helper_window().0.is_null()) {
        return;
    }
    if STARTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("azr-admin-start".into())
        .spawn(|| {
            // The setting may change while Windows is asking: follow it.
            loop {
                let on = wanted();
                apply(on);
                if on == wanted() {
                    break;
                }
            }
            CHECKED.store(true, Ordering::Release);
            STARTING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        STARTING.store(false, Ordering::Release);
    }
}

fn wanted() -> bool {
    crate::prefs::get().overview_alt_tab
}

fn apply(on: bool) {
    let (file, task) = admin_task::state();
    let step = next_step(on, file, task, ASKED.load(Ordering::Acquire));
    let ok = match step {
        Step::Start => start(),
        Step::Install => {
            ASKED.store(true, Ordering::Release);
            let installed = elevated_self(&format!("{SETUP_ARG} \"{}\"", startup::user()));
            if installed {
                // The one running now came from the old place.
                stop();
                wait_for_helper(false);
            }
            installed && wanted() && start()
        }
        Step::Remove => {
            ASKED.store(true, Ordering::Release);
            elevated_self(REMOVE_ARG)
        }
        Step::Nothing => {
            if !on {
                stop();
            }
            return;
        }
    };
    log::line("admin", &format!("helper {step:?} task={task:?} ok={ok}"));
}

/// Windows ignores a start while the previous helper is still closing, so try
/// again until its window is there.
fn start() -> bool {
    (0..3).any(|_| !helper_window().0.is_null() || (admin_task::run() && wait_for_helper(true)))
}

/// Waits up to 3 s for the helper to appear (`true`) or go away (`false`).
fn wait_for_helper(running: bool) -> bool {
    (0..30).any(|_| {
        let there = !helper_window().0.is_null();
        if there != running {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        there == running
    })
}

/// Setting turned off: stop the helper.
fn stop() {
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

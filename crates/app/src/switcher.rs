use crate::{game_panel, prefs};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN,
    VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_CYCLE: u32 = WM_APP + 125;
const WM_OVERVIEW: u32 = WM_APP + 126;
const WM_TASK_MANAGER: u32 = WM_APP + 127;
const WM_OVERVIEW_ACCEPT: u32 = WM_APP + 128;
const WM_OVERVIEW_CANCEL: u32 = WM_APP + 129;
const T_TASK_MANAGER: usize = 1;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);
static OVERVIEW_KEY: AtomicBool = AtomicBool::new(false);
static CYCLE_KEY: AtomicBool = AtomicBool::new(false);
static ALT_SWITCHING: AtomicBool = AtomicBool::new(false);
static ALT_DOCK: AtomicBool = AtomicBool::new(false);
static TAB_HELD: AtomicBool = AtomicBool::new(false);
static CYCLE_HELD: AtomicBool = AtomicBool::new(false);

pub fn init() -> windows_core::Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let instance = HINSTANCE(module.0);
        let class = w!("AzrSwitcherCtl");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(ctl_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Azr-switcher"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )?;
        prefs::listen(hwnd);
        TARGET.store(hwnd.0 as isize, Ordering::Relaxed);
        sync();
    }
    crate::keyhook::enable(crate::keyhook::ALT_TAB);
    Ok(())
}

fn sync() {
    let settings = prefs::get();
    OVERVIEW_KEY.store(settings.overview_alt_tab, Ordering::Relaxed);
    CYCLE_KEY.store(settings.mac_shortcuts, Ordering::Relaxed);
    crate::admin_helper::sync();
    sync_fullscreen();
}

/// The hook thread must not query displays or prefs, so it reads this cached answer.
fn sync_fullscreen() {
    FULLSCREEN.store(crate::fullscreen::on_selected(), Ordering::Relaxed);
}

pub fn shutdown() {
    crate::keyhook::disable(crate::keyhook::ALT_TAB);
}

/// A match is in front: the detector's game, or a window of another program
/// covering the whole screen.
fn in_match() -> bool {
    // Fullscreen detection keeps hysteresis for display-mode changes. Alt+Tab
    // follows the foreground game immediately when the user leaves it.
    crate::fullscreen::game_in_front()
}

/// Runs on the hook thread: true when the key is captured and must be swallowed.
pub(crate) unsafe fn on_key(key: &KBDLLHOOKSTRUCT, wp: WPARAM) -> bool {
    // Azr's own masking key (sent so a Win release keeps Start shut) is not typing.
    if key.dwExtraInfo == crate::launchpad::KEY_MASK_TAG {
        return false;
    }
    let alt = key.flags.contains(LLKHF_ALTDOWN);
    let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let vk = key.vkCode as u16;
    let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
    let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
    let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
    // Match the release to its captured press even if the modifiers changed.
    if !down && vk == VK_TAB.0 && TAB_HELD.swap(false, Ordering::Relaxed) {
        return true;
    }

    let win = GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0;
    // Settings may record Win+Tab as a shortcut.
    if crate::shortcuts::capture_key(vk, down, alt, ctrl, shift, win) {
        return true;
    }
    // Otherwise Win+Tab stays Windows' Task View (unless a shortcut took it).
    if vk == VK_TAB.0 && win {
        return false;
    }

    // While a match runs Alt+Tab is the light panel's. One already open in the
    // waiting process stays there; releases always go to who took the press.
    let starts = down && vk == VK_TAB.0;
    let panel = !starts
        || OVERVIEW_KEY.load(Ordering::Relaxed)
            && game_panel::wanted()
            && !game_panel::shown_elsewhere();
    if panel && game_panel::key(key, wp) {
        return true;
    }
    if starts && alt && game_panel::shown_elsewhere() {
        return false;
    }

    if vk == VK_ESCAPE.0 && ctrl && shift && down {
        // Windows handles the original shortcut. Recover an existing hidden window afterwards.
        let _ = PostMessageW(Some(target), WM_TASK_MANAGER, WPARAM(0), LPARAM(0));
    }

    // Alt+Esc belongs to Windows except while Azr owns a window switch.
    if down && vk == VK_ESCAPE.0 && ALT_SWITCHING.swap(false, Ordering::Relaxed) {
        let _ = PostMessageW(Some(target), WM_OVERVIEW_CANCEL, WPARAM(0), LPARAM(0));
        return true;
    }

    if !down && [VK_MENU.0, VK_LMENU.0, VK_RMENU.0].contains(&vk) {
        if ALT_DOCK.swap(false, Ordering::Relaxed) {
            crate::dock::set_switching(false);
        }
        if ALT_SWITCHING.swap(false, Ordering::Relaxed) {
            let _ = PostMessageW(Some(target), WM_OVERVIEW_ACCEPT, WPARAM(0), LPARAM(0));
        }
    }
    if down
        && vk == VK_TAB.0
        && alt
        && !ctrl
        && !FULLSCREEN.load(Ordering::Relaxed)
        && !ALT_DOCK.swap(true, Ordering::Relaxed)
    {
        crate::dock::set_switching(true);
    }

    let binding = if vk == VK_TAB.0 {
        Some((&OVERVIEW_KEY, &TAB_HELD, WM_OVERVIEW))
    } else if key.scanCode == 0x29 || vk == 0xC0 {
        Some((&CYCLE_KEY, &CYCLE_HELD, WM_CYCLE))
    } else {
        None
    };
    if let Some((enabled, held, msg)) = binding {
        // Without the panel Alt+Tab in a match is Windows'.
        if down && alt && !ctrl && !held.load(Ordering::Relaxed) && in_match() {
            return false;
        }
        if down && alt && !ctrl && enabled.load(Ordering::Relaxed) {
            if !held.swap(true, Ordering::Relaxed) {
                if msg == WM_OVERVIEW {
                    ALT_SWITCHING.store(true, Ordering::Relaxed);
                }
                let _ = PostMessageW(Some(target), msg, WPARAM(shift as usize), LPARAM(0));
            }
            return true;
        }
        if !down && held.swap(false, Ordering::Relaxed) {
            return true;
        }
    }
    false
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        prefs::WM_PREFS => sync(),
        crate::fullscreen::WM_FULLSCREEN => sync_fullscreen(),
        WM_CYCLE => crate::macshortcuts::cycle(wp.0 != 0),
        WM_OVERVIEW => crate::mission::step_switch(wp.0 != 0),
        WM_OVERVIEW_ACCEPT => crate::mission::accept_alt_tab(),
        WM_OVERVIEW_CANCEL => crate::mission::cancel_alt_tab(),
        WM_TASK_MANAGER => {
            SetTimer(Some(hwnd), T_TASK_MANAGER, 350, None);
        }
        WM_TIMER if wp.0 == T_TASK_MANAGER => {
            let _ = KillTimer(Some(hwnd), T_TASK_MANAGER);
            azr_platform::launch::reveal_task_manager();
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

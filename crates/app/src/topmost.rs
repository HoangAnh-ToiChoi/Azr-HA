use azr_platform::wins::tracker;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::BOOL;

const WM_RAISE: u32 = WM_APP + 150;
const T_RAISE: usize = 1;
const T_RAISE2: usize = 2;

static CTL: AtomicIsize = AtomicIsize::new(0);
static RAISE_PENDING: AtomicBool = AtomicBool::new(false);

fn noop() {}

fn hook(ev: u32, _hwnd: isize) {
    if ev == tracker::EV_FOREGROUND {
        // Classify the new foreground now: waiting for the 120 ms poll would raise
        // Dock/bar over a game that was just launched or alt-tabbed into.
        crate::fullscreen::poll();
    }
    if crate::fullscreen::exclusive() {
        RAISE_PENDING.store(true, Ordering::Relaxed);
        return;
    }
    if ev == tracker::EV_FOREGROUND
        || ev == tracker::EV_MOVESIZE_END
        || ev == tracker::EV_MINIMIZE_END
    {
        let h = CTL.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_RAISE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn request_raise() {
    if crate::fullscreen::exclusive() {
        RAISE_PENDING.store(true, Ordering::Relaxed);
        return;
    }
    let h = CTL.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_RAISE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn is_own_window(hwnd: isize) -> bool {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
    }
    pid == std::process::id()
}

pub fn init() -> windows_core::Result<()> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("AzrTopmostCtl");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(ctl_proc),
            hInstance: hi,
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Azr-topmost"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hi),
            None,
        )?;
        CTL.store(hwnd.0 as isize, Ordering::Relaxed);
        tracker::install(noop);
        tracker::install_fx(hook);
    }
    Ok(())
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    let v = &mut *(lp.0 as *mut Vec<isize>);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id()
        && IsWindowVisible(h).as_bool()
        && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
    {
        v.push(h.0 as isize);
    }
    BOOL(1)
}

const BASE_LAYERS: [&str; 6] = [
    "AzrEdgeStrip",
    // A window going down must stay behind the Dock's icons.
    "AzrFx",
    "AzrDock",
    "AzrMenuBar",
    "AzrNotchShadow",
    "AzrNotch",
];

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn raise(h: isize) {
    unsafe {
        let _ = SetWindowPos(
            HWND(h as *mut _),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Azr layers must stay put while a fullscreen app owns the selected display,
/// and never move at all while a game owns any display. `game_in_front`: a game
/// coming back is in front about a second before it counts as fullscreen, and
/// a bar raised over it then sends it down again (LoL, every failed Alt+Tab).
fn should_skip_raise(fullscreen_on_selected: bool, exclusive: bool, game_in_front: bool) -> bool {
    fullscreen_on_selected || exclusive || game_in_front
}

/// Called when fullscreen ends: re-raise once if a raise was skipped.
pub fn raise_if_pending() {
    if RAISE_PENDING.load(Ordering::Relaxed) {
        request_raise();
    }
}

pub fn raise_all() {
    if should_skip_raise(
        crate::fullscreen::on_selected(),
        crate::fullscreen::exclusive(),
        crate::fullscreen::is_game_window(azr_platform::wins::focus::foreground()),
    ) {
        RAISE_PENDING.store(true, Ordering::Relaxed);
        return;
    }
    RAISE_PENDING.store(false, Ordering::Relaxed);
    let mut v: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    let classes: Vec<String> = v.iter().map(|h| class_of(HWND(*h as *mut _))).collect();
    for layer in BASE_LAYERS {
        for (h, c) in v.iter().zip(&classes) {
            if c == layer {
                raise(*h);
            }
        }
    }
    for (h, c) in v.iter().zip(&classes).rev() {
        if !BASE_LAYERS.contains(&c.as_str()) {
            raise(*h);
            if c == "AzrMission" {
                if let Some(i) = classes.iter().position(|class| class == "AzrDock") {
                    raise(v[i]);
                }
            }
        }
    }
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RAISE => {
            SetTimer(Some(hwnd), T_RAISE, 50, None);
            SetTimer(Some(hwnd), T_RAISE2, 600, None);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = KillTimer(Some(hwnd), wp.0);
            raise_all();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn azr_layers_are_not_raised_over_a_fullscreen_game() {
        assert!(should_skip_raise(true, false, false));
        assert!(!should_skip_raise(false, false, false));
    }

    #[test]
    fn nothing_is_raised_over_a_match_the_user_is_tabbing_back_into() {
        assert!(should_skip_raise(false, false, true));
    }

    #[test]
    fn a_window_going_down_stays_behind_the_dock() {
        let at = |class| BASE_LAYERS.iter().position(|c| *c == class).unwrap();
        assert!(at("AzrFx") < at("AzrDock"));
    }

    #[test]
    fn exclusive_game_on_another_monitor_still_blocks_raising() {
        assert!(should_skip_raise(false, true, false));
    }
}

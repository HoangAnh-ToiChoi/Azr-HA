use azr_core::dock::items::Win;
use std::ffi::c_void;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    InternalGetWindowText, IsIconic, IsWindowVisible, IsZoomed, GWL_EXSTYLE, GW_OWNER,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

const HIDDEN_EXES: &[&str] = &[
    "conhost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "textinputhost.exe",
    "startmenuexperiencehost.exe",
    "systemsettingsbroker.exe",
];

// These tray-based Vietnamese IMEs should not be moved or captured as app
// windows by Stage. Keep their config windows available to the Alt+Tab list.
const INPUT_UTILITY_EXES: &[&str] = &[
    "evkey.exe",
    "evkey32.exe",
    "evkey64.exe",
    "evkeyarm64.exe",
    "unikey.exe",
    "unikeynt.exe",
    "unikey64.exe",
    "openkey.exe",
    "gotiengviet.exe",
];

/// The title Windows itself keeps. `GetWindowTextW` gives the same for other
/// programs, but asks a window of Azr by message and waits for its thread: two
/// threads listing the windows at once then waited for each other for ever
/// (31/12/2026: no Dock or menu bar after a match).
pub fn text_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { InternalGetWindowText(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Window class name of `hwnd` (empty when the window is gone).
pub fn class_of_window(hwnd: isize) -> String {
    class_of(HWND(hwnd as *mut _))
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn exe_path_of_pid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub fn exe_path_of_running(name: &str) -> Option<String> {
    struct Find {
        name: String,
        found: Option<String>,
        seen: Vec<u32>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let f = &mut *(lp.0 as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || f.seen.contains(&pid) {
            return BOOL(1);
        }
        f.seen.push(pid);
        if let Some(path) = exe_path_of_pid(pid) {
            let file = path.rsplit('\\').next().unwrap_or("").to_ascii_lowercase();
            if file == f.name {
                f.found = Some(path);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut f = Find {
        name: name.to_ascii_lowercase(),
        found: None,
        seen: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut f as *mut Find as isize));
    }
    f.found
}

pub fn cloaked(hwnd: isize) -> bool {
    is_cloaked(HWND(hwnd as *mut _))
}

fn is_cloaked(hwnd: HWND) -> bool {
    cloak_flags(hwnd) != 0
}

fn cloak_flags(hwnd: HWND) -> u32 {
    let mut cloaked = 0u32;
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            4,
        )
        .is_err()
        {
            return 0;
        }
        cloaked
    }
}

struct Ctx {
    own_pid: u32,
    include_shell_cloaked: bool,
    keep_unknown: bool,
    keep_input_utilities: bool,
    /// Look up what the Dock shows (app name, the app behind a helper). The
    /// first look at an app reads the disk and walks the process list.
    names: bool,
    out: Vec<Win>,
}

unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut Ctx);
    // Most windows are hidden: asking DWM about each of those was wasted.
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let cloak = cloak_flags(hwnd);
    if cloak != 0 && !(ctx.include_shell_cloaked && cloak == 2) {
        return BOOL(1);
    }
    let title = text_of(hwnd);
    if title.is_empty() || title == "Program Manager" {
        return BOOL(1);
    }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let app_window = ex & WS_EX_APPWINDOW.0 != 0;
    if ex & WS_EX_TOOLWINDOW.0 != 0 && !app_window {
        return BOOL(1);
    }
    if !app_window {
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.0.is_null() && IsWindowVisible(owner).as_bool() {
                return BOOL(1);
            }
        }
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.own_pid {
        return BOOL(1);
    }
    let Some(path) = exe_path_of_pid(pid) else {
        if !ctx.keep_unknown {
            return BOOL(1);
        }
        // An anti-cheat (Vanguard) hides the game's exe from us; the match
        // window must still be in Alt+Tab, named by its title.
        ctx.out.push(Win {
            hwnd: hwnd.0 as isize,
            path: format!("?{title}"),
            exe: String::new(),
            name: title.clone(),
            title,
        });
        return BOOL(1);
    };
    let lower = path.to_lowercase();
    let file = lower.rsplit('\\').next().unwrap_or("");
    if HIDDEN_EXES.contains(&file) {
        return BOOL(1);
    }
    if INPUT_UTILITY_EXES.contains(&file) && !ctx.keep_input_utilities {
        return BOOL(1);
    }
    let class = class_of(hwnd);
    if file == "explorer.exe" && class != "CabinetWClass" && class != "ExploreWClass" {
        return BOOL(1);
    }
    if !ctx.names {
        if file != "applicationframehost.exe" || class == "ApplicationFrameWindow" {
            ctx.out.push(Win {
                hwnd: hwnd.0 as isize,
                path,
                exe: String::new(),
                title,
                name: String::new(),
            });
        }
        return BOOL(1);
    }
    // A helper process drawing an app's window shows as that app (Steam, not
    // Steam Client WebHelper), so the Dock groups, names and starts it right.
    let exe = path;
    let mut path = crate::process::brain_image(pid, &exe).unwrap_or_else(|| exe.clone());
    if file == "applicationframehost.exe" {
        if class != "ApplicationFrameWindow" {
            return BOOL(1);
        }
        path = match super::identity::aumid(hwnd.0 as isize) {
            Some(id) => super::identity::shell_path(&id),
            None => format!("{path}?{title}"),
        };
    } else if azr_core::launch_target::hosts_store_web_app(&path) {
        if let Some(id) = super::identity::aumid(hwnd.0 as isize) {
            path = super::identity::shell_path(&id);
        }
    }
    let name = super::names::friendly(&path);
    ctx.out.push(Win {
        hwnd: hwnd.0 as isize,
        path,
        exe,
        title,
        name,
    });
    BOOL(1)
}

pub fn list(own_pid: u32) -> Vec<Win> {
    list_with_cloak(own_pid, false)
}

pub fn for_desktop_previews(own_pid: u32) -> Vec<Win> {
    list_with_cloak(own_pid, true)
}

/// The same windows as [`list`], for callers that only ask which windows are
/// open and where: `name` is empty and `path` is the plain exe. Cheap even
/// right after a new app opened, so timers on the UI thread use this one.
pub fn list_unnamed(own_pid: u32) -> Vec<Win> {
    collect(own_pid, false, false, false, false)
}

/// The maximized windows of [`list_unnamed`]. Every other window is skipped
/// before its process is looked up, so this is cheap on each window event.
pub fn list_maximized(own_pid: u32) -> Vec<Win> {
    unsafe extern "system" fn zoomed(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        each(hwnd, lparam)
    }
    collect_with(zoomed, own_pid, false, false, false, false)
}

fn list_with_cloak(own_pid: u32, include_shell_cloaked: bool) -> Vec<Win> {
    collect(own_pid, include_shell_cloaked, false, false, true)
}

/// Windows for Alt+Tab: also those whose exe is hidden from us (a game
/// behind an anti-cheat), so the match can be picked to go back into it.
pub fn list_for_switcher(own_pid: u32) -> Vec<Win> {
    collect(own_pid, false, true, true, true)
}

fn collect(
    own_pid: u32,
    include_shell_cloaked: bool,
    keep_unknown: bool,
    keep_input_utilities: bool,
    names: bool,
) -> Vec<Win> {
    collect_with(
        each,
        own_pid,
        include_shell_cloaked,
        keep_unknown,
        keep_input_utilities,
        names,
    )
}

fn collect_with(
    visit: unsafe extern "system" fn(HWND, LPARAM) -> BOOL,
    own_pid: u32,
    include_shell_cloaked: bool,
    keep_unknown: bool,
    keep_input_utilities: bool,
    names: bool,
) -> Vec<Win> {
    let mut ctx = Ctx {
        names,
        keep_unknown,
        keep_input_utilities,
        include_shell_cloaked,
        own_pid,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.out
}

/// Best visible candidate for an app's real window: titled, not an IME or
/// helper window. Hidden controller windows must not be restored as app UI.
pub fn main_window_of(pid: u32) -> Option<isize> {
    struct Ctx {
        pid: u32,
        best: Option<(isize, i32)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        if p != ctx.pid {
            return BOOL(1);
        }
        // Tray-only apps often keep a hidden controller HWND. It can be much
        // larger than the real dialog; restoring it produces a blank window.
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let class = class_of(hwnd);
        if matches!(
            class.as_str(),
            "IME"
                | "MSCTFIME UI"
                | "OleDdeWndClass"
                | "Base_PowerMessageWindow"
                | "Electron_NotifyIconHostWindow"
                | "crashpad_SessionEndWatcher"
                | "DiscordDesktopOverlayInputTrap"
                | "CNEventWindowClass"
                | "GDI+ Hook Window Class"
                | "Chrome_SystemMessageWindow"
        ) || class.starts_with("HwndWrapper[")
            || class.starts_with(".NET-BroadcastEventWindow")
            || class.ends_with("ScreenChangeObserverWindow")
        {
            return BOOL(1);
        }
        let title = text_of(hwnd);
        let lower = title.to_lowercase();
        if title.is_empty()
            || lower.starts_with("amd:")
            || lower.starts_with("gdi+ window")
            || lower.contains("notificationwindow")
            || lower.contains("system tray")
            || lower.starts_with("c:\\")
            || lower.starts_with("d:\\")
        {
            return BOOL(1);
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        let area = (r.right - r.left) * (r.bottom - r.top);
        if ctx.best.map_or(true, |(_, sa)| area > sa) {
            ctx.best = Some((hwnd.0 as isize, area));
        }
        BOOL(1)
    }
    let mut ctx = Ctx { pid, best: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.best.map(|(h, _)| h)
}

pub fn windows_of(pid: u32) -> Vec<isize> {
    struct Ctx {
        pid: u32,
        out: Vec<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        if p == ctx.pid {
            ctx.out.push(hwnd.0 as isize);
        }
        BOOL(1)
    }
    let mut ctx = Ctx {
        pid,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.out
}

#[cfg(test)]
mod unnamed_tests {
    use super::*;

    #[test]
    fn the_light_list_has_the_same_windows_as_the_full_one() {
        let ids = |v: Vec<Win>| v.into_iter().map(|w| w.hwnd).collect::<Vec<_>>();
        // Windows may open or close between the two calls: a few tries.
        let same = (0..10).any(|_| ids(list_unnamed(0)) == ids(list(0)));
        assert!(same);
    }

    /// Opens a real app: `cargo test -p azr-platform new_app -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn listing_right_after_a_new_app_opened() {
        let ms = |f: &dyn Fn() -> Vec<Win>| {
            let t = std::time::Instant::now();
            let n = f().len();
            (n, t.elapsed().as_secs_f32() * 1000.0)
        };
        list(0);
        println!(
            "known apps: light {:?}, full {:?}",
            ms(&|| list_unnamed(0)),
            ms(&|| list(0))
        );
        for app in ["charmap.exe", "msinfo32.exe"] {
            let mut child = std::process::Command::new(app).spawn().unwrap();
            let n = list_unnamed(0).len();
            for _ in 0..200 {
                if list_unnamed(0).len() > n {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let light = ms(&|| list_unnamed(0));
            println!("{app}: light {light:?}, full {:?}", ms(&|| list(0)));
            let _ = child.kill();
        }
    }
}

#[cfg(test)]
mod title_tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
    };

    #[test]
    fn a_busy_window_of_azr_does_not_hold_up_who_reads_its_title() {
        let (made, window) = channel();
        let (finish, finished) = channel::<()>();
        // Owns a window and answers no messages.
        let busy = std::thread::spawn(move || unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("busy"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            made.send(hwnd.0 as isize).unwrap();
            let _ = finished.recv_timeout(Duration::from_secs(10));
            let _ = DestroyWindow(hwnd);
        });
        let hwnd = window.recv().unwrap();
        let (read, title) = channel();
        std::thread::spawn(move || {
            let _ = read.send((
                text_of(HWND(hwnd as *mut _)),
                crate::wins::focus::title(hwnd),
            ));
        });
        let got = title.recv_timeout(Duration::from_secs(2));
        let _ = finish.send(());
        busy.join().unwrap();
        assert_eq!(got, Ok(("busy".to_string(), "busy".to_string())));
    }
}

use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, IsProcessCritical, OpenProcess, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

#[derive(Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    Exited,
    Unknown,
}

pub fn wait_for_exit(pid: u32) -> WaitOutcome {
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let r = WaitForSingleObject(h, INFINITE);
                let _ = CloseHandle(h);
                if r == WAIT_OBJECT_0 {
                    WaitOutcome::Exited
                } else {
                    WaitOutcome::Unknown
                }
            }
            Err(_) if GetLastError() == ERROR_INVALID_PARAMETER => WaitOutcome::Exited,
            Err(_) => WaitOutcome::Unknown,
        }
    }
}

pub fn is_alive(pid: u32) -> bool {
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => {
                let mut code = 0u32;
                let ok = GetExitCodeProcess(h, &mut code).is_ok();
                let _ = CloseHandle(h);
                ok && code == STILL_ACTIVE
            }
            Err(_) => GetLastError() != ERROR_INVALID_PARAMETER,
        }
    }
}

pub fn terminate(pid: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                let ok = TerminateProcess(h, 1).is_ok();
                let _ = CloseHandle(h);
                ok
            }
            Err(_) => false,
        }
    }
}

pub fn force_quit_supported_image(image: &str) -> bool {
    let path = std::path::Path::new(image);
    if !path.is_absolute()
        || !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return false;
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    !matches!(
        name.as_str(),
        "azr.exe"
            | "azr-guard.exe"
            | "explorer.exe"
            | "applicationframehost.exe"
            | "runtimebroker.exe"
            | "dwm.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "shellhost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "textinputhost.exe"
            | "systemsettings.exe"
    )
}

/// Terminates only processes that own the selected windows and match the
/// selected Dock app's executable. Validation and termination share a handle.
pub fn force_quit_windows(windows: &[isize], image: &str) -> usize {
    use azr_core::dock::items::key_of;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    if !force_quit_supported_image(image) {
        return 0;
    }
    let expected = key_of(image);
    let mut seen = std::collections::HashSet::new();
    let mut terminated = 0;
    let mut procs = None;
    for &window in windows {
        let hwnd = HWND(window as *mut _);
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == std::process::id() || !seen.insert(pid) {
                continue;
            }
            let Ok(handle) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                pid,
            ) else {
                continue;
            };
            let mut critical = BOOL(1);
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let allowed = IsProcessCritical(handle, &mut critical).is_ok()
                && !critical.as_bool()
                && QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(path.as_mut_ptr()),
                    &mut len,
                )
                .is_ok();
            if allowed {
                let actual = String::from_utf16_lossy(&path[..len as usize]);
                let mut window_pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
                // The Dock may show the window under its brain (Steam for steamwebhelper).
                let same_app = window_pid == pid
                    && force_quit_supported_image(&actual)
                    && (key_of(&actual) == expected
                        || brain_image(pid, &actual).is_some_and(|b| key_of(&b) == expected));
                // The brain first, so it cannot start this process again.
                if same_app {
                    let procs = procs.get_or_insert_with(snapshot);
                    let _ = kill_family(pid, procs);
                }
                if same_app && TerminateProcess(handle, 1).is_ok() {
                    terminated += 1;
                }
            }
            let _ = CloseHandle(handle);
        }
    }
    terminated
}

#[cfg(test)]
mod force_quit_tests {
    use super::*;

    #[test]
    fn requires_an_app_image_and_excludes_shared_shell_processes() {
        assert!(force_quit_supported_image(r"C:\Games\Example.exe"));
        assert!(!force_quit_supported_image(r"C:\Windows\explorer.exe"));
        assert!(!force_quit_supported_image(
            r"C:\Windows\System32\ApplicationFrameHost.EXE"
        ));
        assert!(!force_quit_supported_image("shell:AppsFolder\\App!App"));
        assert!(!force_quit_supported_image("game.exe"));
    }
}

/// Whether a process with this file name (e.g. `com.docker.backend.exe`) runs.
pub fn is_running(image_name: &str) -> bool {
    let mut found = false;
    each_process(|_, _, name| {
        found = name.eq_ignore_ascii_case(image_name);
        !found
    });
    found
}

/// Walks the process list: `f(pid, parent, exe file name)`, stop on `false`.
fn each_process(mut f: impl FnMut(u32, u32, &str) -> bool) {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            if !f(e.th32ProcessID, e.th32ParentProcessID, &name) {
                break;
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
}

fn image_of(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&path[..len as usize]))
    }
}

/// The exe of the app a window's process belongs to (Steam.exe for a
/// steamwebhelper window), or `None` when the process is its own app.
/// Remembered per process, so the Dock's frequent window lists stay cheap.
pub fn brain_image(pid: u32, image: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: Mutex<Option<HashMap<u32, (String, Option<String>)>>> = Mutex::new(None);
    if let Some((seen, brain)) = CACHE
        .lock()
        .ok()
        .and_then(|c| c.as_ref().and_then(|m| m.get(&pid).cloned()))
    {
        if seen == image {
            return brain;
        }
    }
    // Only the chain of parents is read: no image lookup for every process.
    let mut parents = std::collections::HashMap::new();
    each_process(|pid, parent, _| {
        parents.insert(pid, parent);
        true
    });
    let mut procs = vec![azr_core::dock::family::Proc {
        pid,
        parent: parents.get(&pid).copied().unwrap_or(0),
        image: image.to_string(),
    }];
    let mut cur = procs[0].parent;
    for _ in 0..8 {
        let Some(image) = (cur != 0).then(|| image_of(cur)).flatten() else {
            break;
        };
        let parent = parents.get(&cur).copied().unwrap_or(0);
        procs.push(azr_core::dock::family::Proc {
            pid: cur,
            parent,
            image,
        });
        cur = parent;
    }
    let windows_dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let brain =
        azr_core::dock::family::brain_image(pid, &procs, &windows_dir, crate::wins::names::company);
    if let Ok(mut c) = CACHE.lock() {
        let map = c.get_or_insert_with(HashMap::new);
        if map.len() > 512 {
            map.clear();
        }
        map.insert(pid, (image.to_string(), brain.clone()));
    }
    brain
}

/// Every process with its parent and full image path, for `kill_family`.
fn snapshot() -> Vec<azr_core::dock::family::Proc> {
    let mut ids = Vec::new();
    each_process(|pid, parent, _| {
        ids.push((pid, parent));
        true
    });
    ids.into_iter()
        .filter_map(|(pid, parent)| {
            image_of(pid).map(|image| azr_core::dock::family::Proc { pid, parent, image })
        })
        .collect()
}

/// Kills the brain of `pid` and the brain's own processes (Steam.exe for a
/// steamwebhelper window), never `pid` itself; see `core::dock::family`.
/// Ordinary apps have no brain, so this kills nothing for them.
fn kill_family(pid: u32, procs: &[azr_core::dock::family::Proc]) -> usize {
    let windows_dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let me = std::process::id();
    azr_core::dock::family::family_to_kill(pid, procs, &windows_dir, crate::wins::names::company)
        .into_iter()
        .filter(|&p| p != me)
        .filter(|&p| {
            procs
                .iter()
                .any(|x| x.pid == p && force_quit_supported_image(&x.image))
        })
        .filter(|&p| terminate(p))
        .count()
}

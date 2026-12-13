use azr_platform::launch;
use azr_platform::tray::TrayApp;
use azr_platform::wins::{enumerate, focus};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, IsZoomed, ShowWindow, SW_RESTORE, SW_SHOWMAXIMIZED,
};

const NVIDIA_CONTROL_PANEL_AUMID: &str =
    "shell:AppsFolder\\NVIDIACorp.NVIDIAControlPanel_56jybvy8sckqj!NVIDIACorp.NVIDIAControlPanel";

static STATES: Mutex<Option<HashMap<isize, bool>>> = Mutex::new(None);

fn states() -> std::sync::MutexGuard<'static, Option<HashMap<isize, bool>>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn list() -> Vec<TrayApp> {
    let apps = azr_platform::tray::tray_apps(std::process::id());
    let mut states = states();
    let map = states.get_or_insert_with(HashMap::new);
    for app in &apps {
        for &pid in &app.pids {
            let Some(h) = enumerate::main_window_of(pid) else {
                continue;
            };
            let hwnd = HWND(h as *mut _);
            if unsafe { IsWindowVisible(hwnd).as_bool() } && !focus::is_minimized(h) {
                map.insert(h, unsafe { IsZoomed(hwnd).as_bool() });
            }
        }
    }
    apps
}

/// Brings the app's real window back, or launches its executable if no window
/// was found.
pub fn open(app: &TrayApp) -> bool {
    // NVIDIA's tray tooltip points at a background container process, not the
    // Store app that owns the actual Control Panel UI.
    let exe = app.exe.to_ascii_lowercase();
    if app.name.eq_ignore_ascii_case("NVIDIA Settings")
        && matches!(exe.as_str(), "nvdisplay.container.exe" | "nvcontainer.exe")
    {
        launch::open(NVIDIA_CONTROL_PANEL_AUMID);
        return true;
    }

    for &pid in &app.pids {
        if let Some(h) = enumerate::main_window_of(pid) {
            let maximized = states()
                .as_ref()
                .and_then(|m| m.get(&h).copied())
                .unwrap_or(false)
                || unsafe { IsZoomed(HWND(h as *mut _)).as_bool() };
            unsafe {
                let _ = ShowWindow(
                    HWND(h as *mut _),
                    if maximized {
                        SW_SHOWMAXIMIZED
                    } else {
                        SW_RESTORE
                    },
                );
            }
            states()
                .get_or_insert_with(HashMap::new)
                .insert(h, maximized);
            crate::stage::note_intent(h);
            if focus::force_foreground(h) {
                return true;
            }
        }
    }

    // UniKey's hidden `UniKey MainWnd` is a controller, not its settings
    // dialog. Showing that HWND creates the blank window seen on the second
    // activation. Ask the already-running instance to open its own panel via
    // its built-in Ctrl+Shift+F5 hook instead of launching a duplicate.
    if app.exe.to_ascii_lowercase().starts_with("unikey") {
        let has_controller = app.pids.iter().any(|&pid| {
            enumerate::windows_of(pid)
                .into_iter()
                .any(|h| enumerate::class_of_window(h) == "UniKey MainWnd")
        });
        if has_controller {
            azr_platform::keys::chord(&[
                azr_platform::keys::CTRL,
                azr_platform::keys::SHIFT,
                0x74, // VK_F5: UniKey's open-settings shortcut.
            ]);
            return true;
        }
    }
    if !app.path.is_empty() {
        if !crate::stage::bring_if_queued(&app.path) {
            launch::open(&app.path);
        }
        return true;
    }
    false
}

pub fn close_window(app: &TrayApp) -> Option<isize> {
    app.pids.iter().copied().find_map(|pid| {
        let path = enumerate::exe_path_of_pid(pid)?;
        if path.eq_ignore_ascii_case(&app.path) {
            enumerate::main_window_of(pid)
        } else {
            None
        }
    })
}

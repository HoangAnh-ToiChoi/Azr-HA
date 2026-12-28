//! Replaces the pointers Windows draws, for this sign-in only: nothing is
//! written to the user's pointer settings, so `restore` always brings back
//! exactly what they chose. A flag file marks pointers left by a killed Azr.

use std::path::Path;
use windows::core::w;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Registry::{
    RegCloseKey, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
    KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyCursor, SetSystemCursor, SystemParametersInfoW, HCURSOR,
    LR_DEFAULTCOLOR, SPI_SETCURSORS, SYSTEM_CURSOR_ID, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// Loads the user's own pointers again.
pub fn restore(flag: &Path) {
    let restored = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    // Kept when Windows refused, so the next start tries again.
    if restored.is_ok() {
        let _ = std::fs::remove_file(flag);
    }
}

pub fn flagged(flag: &Path) -> bool {
    flag.exists()
}

fn load(bits: &[u8]) -> Option<HCURSOR> {
    unsafe { CreateIconFromResourceEx(bits, false, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR) }
        .ok()
        .map(|icon| HCURSOR(icon.0))
}

/// A pointer for Azr's own windows, as a number to keep; 0 when it failed.
pub fn make(bits: &[u8]) -> isize {
    load(bits).map_or(0, |c| c.0 as isize)
}

/// Frees one of `make`; never the one on screen.
pub fn free(cursor: isize) {
    if cursor != 0 {
        let _ = unsafe { DestroyCursor(HCURSOR(cursor as *mut _)) };
    }
}

/// Puts each picture (cursor resource data) in place of the system pointer of
/// that number; returns how many Windows took.
pub fn replace(flag: &Path, pointers: &[(u32, Vec<u8>)]) -> usize {
    // First the flag: without it a crash would leave the pointers behind.
    if std::fs::write(flag, b"").is_err() {
        return 0;
    }
    put(pointers)
}

/// `replace` for a few pointers more while the flag already stands.
pub fn put(pointers: &[(u32, Vec<u8>)]) -> usize {
    pointers
        .iter()
        .filter(|(id, bits)| unsafe {
            let Some(cursor) = load(bits) else {
                return false;
            };
            // Windows owns, and frees, the pointer once it takes it.
            let taken = SetSystemCursor(cursor, SYSTEM_CURSOR_ID(*id)).is_ok();
            if !taken {
                let _ = DestroyCursor(cursor);
            }
            taken
        })
        .count()
}

pub enum Event {
    /// The system pointer now on screen by its number, 0 for an app's own picture.
    Pointer(u32),
    /// Something is being dragged: Windows' window with its picture.
    Drag(isize),
}

/// Calls `seen` for each of these. Sleeps in between.
pub fn on_change(seen: impl Fn(Event) + 'static) {
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetClassNameW, GetMessageW, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
        MSG, OBJID_CURSOR, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    };
    thread_local! {
        static SEEN: std::cell::RefCell<Option<Box<dyn Fn(Event)>>> =
            const { std::cell::RefCell::new(None) };
    }
    unsafe extern "system" fn on_event(
        _: HWINEVENTHOOK,
        event: u32,
        window: windows::Win32::Foundation::HWND,
        object: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
        let event = if event == EVENT_OBJECT_NAMECHANGE && object == OBJID_CURSOR.0 {
            Event::Pointer(on_screen())
        } else if event == EVENT_OBJECT_SHOW && object == OBJID_WINDOW.0 {
            let mut class = [0u16; 32];
            let n = GetClassNameW(window, &mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..n]) != "SysDragImage" {
                return;
            }
            Event::Drag(window.0 as isize)
        } else {
            return;
        };
        SEEN.with(|s| {
            if let Some(seen) = s.borrow().as_ref() {
                seen(event);
            }
        });
    }
    SEEN.with(|s| *s.borrow_mut() = Some(Box::new(seen)));
    unsafe {
        for event in [EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW] {
            let _ = SetWinEventHook(
                event,
                event,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

fn on_screen() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorInfo, LoadCursorW, CURSORINFO, IDC_ARROW, IDC_HAND, IDC_IBEAM,
    };
    let mut now = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetCursorInfo(&mut now).is_err() {
            return 0;
        }
        [IDC_ARROW, IDC_IBEAM, IDC_HAND]
            .into_iter()
            .find(|id| LoadCursorW(None, *id).is_ok_and(|c| c == now.hCursor))
            .map_or(0, |id| id.0 as usize as u32)
    }
}

/// Whether that window is still on screen.
pub fn shown(window: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    unsafe { IsWindowVisible(windows::Win32::Foundation::HWND(window as *mut _)) }.as_bool()
}

/// Whether the main mouse button is down, for left-handed users too.
pub fn main_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(key.0 as i32) < 0
    }
}

/// Calls `changed` each time the user's pointer settings are written (a theme,
/// the Mouse page): Windows then loads its own pointers and tells no window.
/// Sleeps in between.
pub fn watch(changed: impl Fn() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("azr-pointer-watch".into())
        .spawn(move || unsafe {
            let mut key = HKEY::default();
            let path = w!("Control Panel\\Cursors");
            if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key).is_err() {
                return;
            }
            while RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false)
                .is_ok()
            {
                changed();
            }
            let _ = RegCloseKey(key);
        });
}

/// Pointer size from Windows' accessibility settings, 0 when never set.
pub fn base_size() -> u32 {
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Cursors"),
            w!("CursorBaseSize"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        );
    }
    value
}

pub fn primary_dpi() -> u32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x
}

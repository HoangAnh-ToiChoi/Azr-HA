//! Thin Windows probes for game detection. No rules here: `azr_core::gamemode`
//! decides. S1 reads Windows' own game list from the registry (GameConfigStore),
//! S2/S3 read the cursor state.
use std::collections::HashSet;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClipCursor, GetCursorInfo, GetSystemMetrics, GetWindowRect, CURSORINFO, CURSOR_SHOWING,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
};

const CHILDREN: &str = "System\\GameConfigStore\\Children";

fn child_keys() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(CHILDREN),
            Some(0),
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return out;
        }
        for i in 0..4096u32 {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let r = RegEnumKeyExW(
                key,
                i,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            );
            if r.is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn matched_exe(child: &str) -> Option<String> {
    let mut buf = [0u16; 520];
    let mut size = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(format!("{CHILDREN}\\{child}")),
            &HSTRING::from("MatchedExeFullPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// S1: lower-case exe paths Windows itself has recognised as games
/// (the Game Bar / Game Mode list). Read once; a few dozen registry reads.
pub fn windows_game_list() -> HashSet<String> {
    child_keys()
        .iter()
        .filter_map(|c| matched_exe(c))
        .map(|p| p.replace('/', "\\").to_ascii_lowercase())
        .collect()
}

/// S2: the cursor is confined to a rect smaller than the virtual screen
/// and lying inside the window (what games do to lock the mouse).
pub fn cursor_clipped_in(hwnd: isize) -> bool {
    let mut clip = RECT::default();
    let mut win = RECT::default();
    unsafe {
        if GetClipCursor(&mut clip).is_err()
            || GetWindowRect(HWND(hwnd as *mut _), &mut win).is_err()
        {
            return false;
        }
        let (vw, vh) = (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let smaller = (clip.right - clip.left) < vw || (clip.bottom - clip.top) < vh;
        smaller
            && clip.left >= win.left
            && clip.top >= win.top
            && clip.right <= win.right
            && clip.bottom <= win.bottom
    }
}

/// S3: the cursor is hidden (no CURSOR_SHOWING flag).
pub fn cursor_hidden() -> bool {
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetCursorInfo(&mut info).is_ok() && (info.flags.0 & CURSOR_SHOWING.0) == 0 }
}

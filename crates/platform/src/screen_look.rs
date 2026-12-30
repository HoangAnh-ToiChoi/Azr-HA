//! One reading of what can make the screen darker (see `core::caps_trace`).
use crate::wins::enumerate::{class_of_window, exe_path_of_pid};
use azr_core::caps_trace::Look;
use std::ffi::c_void;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
};

#[link(name = "gdi32")]
extern "system" {
    fn GetDeviceGammaRamp(dc: *mut c_void, ramp: *mut [u16; 768]) -> BOOL;
}

fn gamma() -> Option<u16> {
    let mut ramp = [0u16; 768];
    unsafe {
        let dc = GetDC(None);
        let ok = GetDeviceGammaRamp(dc.0, &mut ramp).as_bool();
        ReleaseDC(None, dc);
        ok.then_some(ramp[128])
    }
}

unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
    let out = &mut *(lp.0 as *mut Vec<(u32, String, i32, i32)>);
    let mut r = RECT::default();
    if IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok() {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w > 4 && h > 4 {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((pid, class_of_window(hwnd.0 as isize), w, h));
        }
    }
    BOOL(1)
}

pub fn look() -> Look {
    let mut found: Vec<(u32, String, i32, i32)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
    }
    let mut names = std::collections::HashMap::new();
    let windows = found
        .into_iter()
        .map(|(pid, class, w, h)| {
            let exe = names.entry(pid).or_insert_with(|| {
                exe_path_of_pid(pid)
                    .and_then(|p| p.rsplit('\\').next().map(str::to_string))
                    .unwrap_or_else(|| format!("pid {pid}"))
            });
            format!("{exe} {class} {w}x{h}")
        })
        .collect();
    Look {
        brightness: crate::brightness::latest(),
        gamma: gamma(),
        screen: crate::sys::screen_size(),
        front: class_of_window(crate::wins::focus::foreground()),
        windows,
    }
}

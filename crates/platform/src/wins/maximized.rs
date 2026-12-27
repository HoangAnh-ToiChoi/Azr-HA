//! Detect maximized windows per monitor (top bar "hide when maximized").

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTONEAREST};

/// Monitor that holds (or is nearest to) `hwnd`, as a raw handle.
pub fn monitor_of(hwnd: isize) -> isize {
    unsafe { MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Monitors that currently hold a maximized app window. Azr's own windows,
/// invisible, cloaked, tool and minimized windows are ignored (all
/// filtered by `enumerate::list_maximized`).
pub fn maximized_monitors() -> Vec<isize> {
    super::enumerate::list_maximized(std::process::id())
        .into_iter()
        .map(|w| monitor_of(w.hwnd))
        .collect()
}

/// True when a maximized app window sits on `monitor` (raw `HMONITOR`).
pub fn maximized_on_monitor(monitor: isize) -> bool {
    monitor != HMONITOR::default().0 as isize
        && azr_core::visibility::policy::maximized_on(&monitor, &maximized_monitors())
}

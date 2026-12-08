//! Top bar "hide when maximized": gathers Windows state, asks `core` what to
//! do, then hides/shows the menu bar and gives back / takes the top appbar
//! space. The island (notch) only needs `maximized_here` and `island_reserves`.

use azr_core::settings::Behavior;
use azr_core::visibility::policy::{self, Mode};
use azr_core::visibility::topbar::{self, BarState, Cursor, Sense};
use azr_platform::shell::appbar;
use azr_platform::wins::maximized;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, KillTimer, SetTimer, ShowWindow,
    WindowFromPoint, GA_ROOT, SW_HIDE, SW_SHOWNOACTIVATE,
};

/// Menu bar timer: polls the top edge while a window is maximized.
pub const T_EDGE_POLL: usize = 0x7B01;
const POLL_MS: u32 = 120;
/// Re-read maximized windows every this many polls, as a safety net for
/// changes that raise no foreground/location event.
const REFRESH_EVERY: u32 = 8;

/// Is a window maximized on the monitor of `surface`? Always false (and free)
/// outside `HideWhenMaximized`, so the other modes are untouched.
pub fn maximized_here(mode: Mode, surface: HWND) -> bool {
    mode == Mode::HideWhenMaximized
        && maximized::maximized_on_monitor(maximized::monitor_of(surface.0 as isize))
}

/// Island reservation: the setting's choice, minus the space given back while
/// a window is maximized in `HideWhenMaximized` mode.
pub fn island_reserves(behavior: Behavior, maximized: bool) -> bool {
    policy::should_reserve(behavior.mode(), behavior.reserves(), maximized)
}

/// Cursor relative to the bar's monitor, and whether it (or the foreground
/// window) is an Azr window such as the sound mixer or Wi-Fi popup.
fn sense_cursor(bar: HWND) -> (Option<Cursor>, bool) {
    let mut pt = POINT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        // The Wi-Fi popup never takes focus, so count it as in use while it is open.
        let fg_own = crate::topmost::is_own_window(GetForegroundWindow().0 as isize)
            || crate::netmenu::is_open();
        if GetCursorPos(&mut pt).is_err() {
            return (None, fg_own);
        }
        let under = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        let own = fg_own || (!under.0.is_null() && crate::topmost::is_own_window(under.0 as isize));
        let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(mon, &mut info).as_bool() {
            return (None, own);
        }
        let cursor = Cursor {
            dy: pt.y - info.rcMonitor.top,
            on_monitor: MonitorFromPoint(pt, MONITOR_DEFAULTTONULL) == mon,
        };
        (Some(cursor), own)
    }
}

/// Menu bar state for `HideWhenMaximized`. The decisions come from
/// `core::visibility::topbar::menubar_step`; this only gathers and executes.
#[derive(Default)]
pub struct MenuBarTop {
    maximized: bool,
    state: BarState,
    ticks: u32,
}

impl MenuBarTop {
    /// Whether the bar currently keeps its top appbar space.
    pub fn reserving(&self) -> bool {
        !self.state.released
    }

    /// Whether the bar is hidden because of a maximized window.
    pub fn hidden(&self) -> bool {
        self.state.hidden
    }

    /// Re-read maximized windows and re-evaluate the bar (call on window
    /// events). `busy`: a bar menu or Control Center is open, or the mouse is
    /// on the bar.
    pub fn sync(&mut self, bar: HWND, screen_w: i32, bar_h: i32, fullscreen: bool, busy: bool) {
        self.sync_with(bar, screen_w, bar_h, fullscreen, busy, true);
    }

    /// Edge poll timer: cursor check, occasional maximized re-read.
    pub fn tick(&mut self, bar: HWND, screen_w: i32, bar_h: i32, fullscreen: bool, busy: bool) {
        self.ticks = self.ticks.wrapping_add(1);
        let refresh = self.ticks % REFRESH_EVERY == 0;
        self.sync_with(bar, screen_w, bar_h, fullscreen, busy, refresh);
    }

    fn sync_with(
        &mut self,
        bar: HWND,
        screen_w: i32,
        bar_h: i32,
        fullscreen: bool,
        busy: bool,
        refresh: bool,
    ) {
        let mode = crate::prefs::get().notch.mode();
        if refresh {
            self.maximized = maximized_here(mode, bar);
        }
        let (cursor, own_popup) = if self.maximized && !fullscreen {
            sense_cursor(bar)
        } else {
            (None, false)
        };
        let d = topbar::menubar_step(
            self.state,
            &Sense {
                mode,
                maximized: self.maximized,
                fullscreen,
                busy,
                own_popup,
                cursor,
                bar_h,
            },
        );
        self.state = d.next;
        if let Some(on) = d.reserve {
            if on {
                appbar::reserve_top(bar, screen_w, bar_h);
            } else {
                appbar::release_top();
            }
            azr_platform::log::line("topbar", &format!("menubar giu_cho={on}"));
        }
        unsafe {
            match d.show {
                Some(true) => {
                    let _ = ShowWindow(bar, SW_SHOWNOACTIVATE);
                    crate::topmost::request_raise();
                }
                Some(false) => {
                    let _ = ShowWindow(bar, SW_HIDE);
                }
                None => {}
            }
            if d.poll {
                SetTimer(Some(bar), T_EDGE_POLL, POLL_MS, None);
            } else {
                let _ = KillTimer(Some(bar), T_EDGE_POLL);
            }
        }
    }
}

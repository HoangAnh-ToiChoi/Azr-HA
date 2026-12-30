//! Azr-owned toast: updates, and the first word about Stage. Windows and other apps keep using Shell notifications.

use crate::popup::Popup;
use crate::prefs::{self, Role};
use azr_platform::text::{render, Style};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, KillTimer, SetTimer, WINDOW_EX_STYLE,
};
use windows::UI::Composition::{CompositionObject, CompositionStretch, Compositor};
use windows_core::{Interface, HSTRING};
use windows_numerics::{Vector2, Vector3};

const AUTO_HIDE_MS: u32 = 5_000;
/// Longer: it has to be read and looked for on the screen.
const HINT_MS: u32 = 9_000;

struct Notice {
    compositor: Compositor,
    gfx: Gfx,
    popup: Popup,
}

thread_local! {
    static NOTICE: RefCell<Option<Notice>> = const { RefCell::new(None) };
    static COMPOSITOR: RefCell<Option<Compositor>> = const { RefCell::new(None) };
}

pub fn init(compositor: &Compositor) {
    COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor.clone()));
}

fn ensure_notice() -> windows_core::Result<()> {
    NOTICE.with(|slot| {
        if slot.borrow().is_some() {
            return Ok(());
        }
        let compositor = COMPOSITOR.with(|c| c.borrow().clone());
        let Some(compositor) = compositor else {
            return Ok(());
        };
        let gfx = Gfx::shared(&compositor)?;
        let dpi = 1.0;
        let base = azr_ui::glass::GlassParams::dark((380.0, 116.0), 22.0 * dpi);
        let popup = Popup::new(
            &compositor,
            w!("AzrUpdateNotice"),
            Some(notice_proc),
            WINDOW_EX_STYLE(0),
            prefs::apply(base, &prefs::look(Role::Dark)),
        )?;
        *slot.borrow_mut() = Some(Notice {
            compositor,
            gfx,
            popup,
        });
        Ok(())
    })
}

fn place(popup: &mut Popup, dpi: f32) -> windows_core::Result<()> {
    let mut work = RECT::default();
    let monitor = unsafe { MonitorFromWindow(popup.hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        work = info.rcWork;
    } else {
        let _ = unsafe { GetWindowRect(popup.hwnd, &mut work) };
    }
    let (w, h) = ((380.0 * dpi) as i32, (116.0 * dpi) as i32);
    let edge = (24.0 * dpi) as i32;
    popup.set_rect(work.right - w - edge, work.top + edge, w, h)?;
    popup.panel.set_radius(22.0 * dpi)
}

fn add_text(notice: &Notice, text: &str, px: i32, weight: i32, y: f32, max_w: i32) {
    let Some(bitmap) = render(text, &Style { px, weight }, max_w, px + 12) else {
        return;
    };
    let Ok(surface) = notice
        .gfx
        .surface_from_bgra(bitmap.w as u32, bitmap.h as u32, &bitmap.bgra)
    else {
        return;
    };
    let Ok(brush) = notice.compositor.CreateSurfaceBrushWithSurface(&surface) else {
        return;
    };
    let _ = brush.SetStretch(CompositionStretch::None);
    let Ok(visual) = notice.compositor.CreateSpriteVisual() else {
        return;
    };
    let _ = visual.SetBrush(&brush);
    let _ = visual.SetSize(Vector2 {
        X: bitmap.w as f32,
        Y: bitmap.h as f32,
    });
    let _ = visual.SetOffset(Vector3 {
        X: 20.0,
        Y: y,
        Z: 0.0,
    });
    if let Ok(children) = notice.popup.content.Children() {
        let _ = children.InsertAtTop(&visual);
    }
}

pub fn show_update(version: &str, main: HWND) {
    if !prefs::get().azr_update_notice || crate::fullscreen::game_holds_screen() {
        return;
    }
    let body = if prefs::get().lang == azr_core::i18n::Lang::Vi {
        format!("Có phiên bản mới: {version}")
    } else {
        format!("A new version is available: {version}")
    };
    show("Azr", &body, AUTO_HIDE_MS, main);
}

/// Said once, the first time Stage puts an app away: a new user would think
/// their window is gone.
pub fn show_stage_hint(main: HWND) {
    let p = prefs::get();
    if !p.stage_hint || crate::fullscreen::game_holds_screen() {
        return;
    }
    let body = if p.stage_right {
        "It is in the list on the right. Click it to return."
    } else {
        "It is in the list on the left. Click it to return."
    };
    prefs::update(|s| s.stage_hint = false);
    show(
        &prefs::tr("That app is still open"),
        &prefs::tr(body),
        HINT_MS,
        main,
    );
}

/// The bar is away in full screen, and the dots only come out at the corner.
pub fn show_full_screen_hint(main: HWND) {
    show(
        &prefs::tr("Enter Full Screen"),
        &prefs::tr("Move to the top right corner to leave."),
        AUTO_HIDE_MS,
        main,
    );
}

fn show(title: &str, body: &str, hide_after: u32, main: HWND) {
    unsafe {
        let _ = KillTimer(Some(main), crate::mainwin::TIMER_NOTICE_HIDE);
        let _ = KillTimer(Some(main), crate::mainwin::TIMER_NOTICE_FINISH);
    }
    if let Err(error) = ensure_notice() {
        azr_platform::log::line("update", &format!("toast creation failed: {error}"));
        return;
    }
    NOTICE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(notice) = slot.as_mut() else { return };
        if let Ok(children) = notice.popup.content.Children() {
            let _ = children.RemoveAll();
        }
        let dpi = unsafe { GetDpiForWindow(notice.popup.hwnd) }.max(96) as f32 / 96.0;
        if place(&mut notice.popup, dpi).is_err() {
            return;
        }
        add_text(
            notice,
            title,
            (17.0 * dpi) as i32,
            650,
            18.0 * dpi,
            (330.0 * dpi) as i32,
        );
        add_text(
            notice,
            body,
            (14.0 * dpi) as i32,
            450,
            55.0 * dpi,
            (340.0 * dpi) as i32,
        );
        notice.popup.root().SetOpacity(1.0).ok();
        notice.popup.show();
        notice.popup.raise();
        notice.popup.fade_in(&notice.compositor, true);
    });
    unsafe {
        let _ = SetTimer(
            Some(main),
            crate::mainwin::TIMER_NOTICE_HIDE,
            hide_after,
            None,
        );
    }
}

pub fn hide_update(main: HWND) {
    unsafe {
        let _ = KillTimer(Some(main), crate::mainwin::TIMER_NOTICE_HIDE);
    }
    NOTICE.with(|slot| {
        let slot = slot.borrow();
        let Some(notice) = slot.as_ref() else { return };
        let go = || -> windows_core::Result<()> {
            let animation = notice.compositor.CreateScalarKeyFrameAnimation()?;
            animation.InsertKeyFrame(0.0, 1.0)?;
            animation.InsertKeyFrame(1.0, 0.0)?;
            animation.SetDuration(windows::Foundation::TimeSpan {
                Duration: 140 * 10_000,
            })?;
            notice
                .popup
                .root()
                .cast::<CompositionObject>()?
                .StartAnimation(&HSTRING::from("Opacity"), &animation)
        };
        let _ = go();
    });
    unsafe {
        let _ = SetTimer(Some(main), crate::mainwin::TIMER_NOTICE_FINISH, 160, None);
    }
}

pub fn finish_hide() {
    NOTICE.with(|slot| {
        if let Some(notice) = slot.borrow().as_ref() {
            notice.popup.hide();
        }
    });
}

unsafe extern "system" fn notice_proc(
    hwnd: HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::*;
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let main = crate::mainwin::handle();
            if !main.0.is_null() {
                hide_update(main);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

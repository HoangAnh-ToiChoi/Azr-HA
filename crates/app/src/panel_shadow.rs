//! The soft shadow under the open panel of a glass theme. One click-through
//! window serves every panel, because only one is open at a time. It sits right
//! behind its owner and goes away by itself if the owner disappears.

use crate::notch::shadow::Shadow;
use crate::prefs;
use azr_core::glass_theme::{shadow, Part};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsWindowVisible, KillTimer, SetTimer,
};
use windows::UI::Composition::Compositor;

const T_WATCH: usize = 1;
const WATCH_MS: u32 = 120;
const FADE_MS: u32 = 170;

struct Live {
    owner: HWND,
    /// Invisible margin of the owner's window around its glass, px.
    inset: i32,
    radius: f32,
    scale: f32,
    closing: bool,
}

#[derive(Default)]
struct State {
    shadow: Option<(Shadow, Gfx)>,
    live: Option<Live>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Puts the shadow under `owner`, which must already be on screen.
pub fn show(comp: &Compositor, owner: HWND, inset: i32, radius: f32, scale: f32) {
    if shadow(prefs::get().glass_theme, Part::Panel).is_none()
        || !unsafe { IsWindowVisible(owner) }.as_bool()
    {
        return;
    }
    STATE.with(|c| {
        let mut st = c.borrow_mut();
        if st.shadow.is_none() {
            let made = Shadow::new(comp, (10, 10), 0.0).and_then(|s| Ok((s, Gfx::shared(comp)?)));
            match made {
                Ok(s) => st.shadow = Some(s),
                Err(e) => return azr_platform::log::line("panel-shadow", &format!("failed: {e}")),
            }
        }
        // An open card that refreshes itself keeps its shadow instead of blinking.
        let same = |l: &Live| l.owner == owner && !l.closing;
        let appear = !st.live.as_ref().is_some_and(same);
        st.live = Some(Live {
            owner,
            inset,
            radius,
            scale,
            closing: false,
        });
        st.draw(appear);
    });
}

/// The owner was moved or resized.
pub fn moved(owner: HWND) {
    STATE.with(|c| {
        // Building a panel inside `show` can come back here; that call draws anyway.
        let Ok(mut st) = c.try_borrow_mut() else {
            return;
        };
        if st
            .live
            .as_ref()
            .is_some_and(|l| l.owner == owner && !l.closing)
        {
            st.draw(false);
        }
    });
}

/// The owner starts its closing animation: fade out with it.
pub fn fade(owner: HWND) {
    STATE.with(|c| {
        let mut st = c.borrow_mut();
        let State { shadow, live } = &mut *st;
        let (Some((s, _)), Some(l)) = (shadow.as_mut(), live.as_mut()) else {
            return;
        };
        if l.owner == owner && !l.closing {
            l.closing = true;
            s.fade_to(0.0, FADE_MS);
            unsafe {
                SetTimer(Some(s.hwnd), T_WATCH, FADE_MS + 10, Some(tick));
            }
        }
    });
}

/// The owner is hidden or gone.
pub fn hide(owner: HWND) {
    STATE.with(|c| {
        let Ok(mut st) = c.try_borrow_mut() else {
            return;
        };
        if st.live.as_ref().is_some_and(|l| l.owner == owner) {
            st.stop();
        }
    });
}

impl State {
    fn draw(&mut self, appear: bool) {
        let (Some((s, gfx)), Some(l)) = (self.shadow.as_mut(), self.live.as_ref()) else {
            return;
        };
        let mut r = RECT::default();
        let look = shadow(prefs::get().glass_theme, Part::Panel);
        let (Some(look), true) = (look, unsafe { GetWindowRect(l.owner, &mut r) }.is_ok()) else {
            return self.stop();
        };
        let room = ((look.blur + look.drop) * l.scale).ceil() as i32 + 2;
        let (w, h) = (
            r.right - r.left - 2 * l.inset,
            r.bottom - r.top - 2 * l.inset,
        );
        s.place_window(
            l.owner,
            r.left + l.inset - room,
            r.top + l.inset - room,
            w + 2 * room,
            h + 2 * room,
        );
        let size = (look.blur * l.scale, look.drop * l.scale);
        let body = (room as f32, room as f32, w as f32, h as f32);
        let start = if appear { 0.0 } else { look.opacity };
        s.follow(gfx, body, l.radius, (size.0, size.1, start), None);
        if appear {
            s.fade_to(look.opacity, FADE_MS);
            unsafe {
                SetTimer(Some(s.hwnd), T_WATCH, WATCH_MS, Some(tick));
            }
        }
    }

    fn stop(&mut self) {
        self.live = None;
        if let Some((s, _)) = &self.shadow {
            unsafe {
                let _ = KillTimer(Some(s.hwnd), T_WATCH);
            }
            s.set_visible(false);
        }
    }
}

/// Runs only while a shadow is on screen.
unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    STATE.with(|c| {
        let Ok(mut st) = c.try_borrow_mut() else {
            return;
        };
        let keep = st
            .live
            .as_ref()
            .is_some_and(|l| !l.closing && IsWindowVisible(l.owner).as_bool());
        if !keep {
            st.stop();
        }
    });
}

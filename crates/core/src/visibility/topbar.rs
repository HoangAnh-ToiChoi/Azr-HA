//! Menu bar under "hide when maximized": one pure step that decides whether
//! to give back / take the top appbar space, hide / show the bar, and keep
//! polling the top edge. `app::topbar_visibility` only executes the decision.

use super::policy::{edge_reveal, hides_for_maximized, should_reserve, Inputs, Mode};

/// What the menu bar did last (carried between steps).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BarState {
    /// We hid the bar (only then do we ever show it again).
    pub hidden: bool,
    /// We released the top appbar space.
    pub released: bool,
    /// Top-edge reveal is armed.
    pub edge: bool,
}

/// Cursor relative to the bar's monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    /// Pixels below the bar monitor's top edge (negative = above it).
    pub dy: i32,
    /// The cursor is on the bar's own monitor.
    pub on_monitor: bool,
}

/// What the app sensed this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sense {
    pub mode: Mode,
    pub maximized: bool,
    pub fullscreen: bool,
    /// A bar menu is open, Control Center is open, or the mouse is on the bar.
    pub busy: bool,
    /// The cursor is over an Azr window, or an Azr popup (sound mixer, Wi-Fi
    /// list...) is the foreground window.
    pub own_popup: bool,
    pub cursor: Option<Cursor>,
    pub bar_h: i32,
}

/// Changes to apply. `None` = leave as is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decision {
    /// `Some(true)` reserve the top space, `Some(false)` release it.
    pub reserve: Option<bool>,
    /// `Some(true)` show the bar, `Some(false)` hide it.
    pub show: Option<bool>,
    /// Keep the edge poll timer running.
    pub poll: bool,
    pub next: BarState,
}

pub fn menubar_step(state: BarState, s: &Sense) -> Decision {
    if s.fullscreen {
        // Fullscreen hiding is owned by the menu bar itself, as before.
        return Decision {
            next: state,
            ..Decision::default()
        };
    }
    let maximized = s.mode == Mode::HideWhenMaximized && s.maximized;
    let edge = maximized
        && s.cursor
            .is_some_and(|c| edge_reveal(state.edge, c.dy, c.on_monitor, s.bar_h));
    // An Azr popup opened from the bar (mixer, Wi-Fi list) only keeps an
    // already shown bar up; it never reveals a hidden one.
    let interacting = s.busy || (s.own_popup && !state.hidden);
    let hide = hides_for_maximized(
        s.mode,
        &Inputs {
            interacting,
            edge_armed: edge,
            maximized_on_monitor: maximized,
            ..Inputs::default()
        },
    );
    let reserve = should_reserve(s.mode, true, maximized);
    Decision {
        reserve: (reserve == state.released).then_some(reserve),
        show: (hide != state.hidden).then_some(!hide),
        poll: maximized,
        next: BarState {
            hidden: hide,
            released: !reserve,
            edge,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i32 = 30;

    fn sense(mode: Mode, maximized: bool) -> Sense {
        Sense {
            mode,
            maximized,
            fullscreen: false,
            busy: false,
            own_popup: false,
            cursor: Some(Cursor {
                dy: 500,
                on_monitor: true,
            }),
            bar_h: H,
        }
    }

    fn at(dy: i32) -> Option<Cursor> {
        Some(Cursor {
            dy,
            on_monitor: true,
        })
    }

    const M: Mode = Mode::HideWhenMaximized;

    #[test]
    fn maximizing_releases_once_and_hides_once() {
        let d = menubar_step(BarState::default(), &sense(M, true));
        assert_eq!(d.reserve, Some(false));
        assert_eq!(d.show, Some(false));
        assert!(d.poll);
        let again = menubar_step(d.next, &sense(M, true));
        assert_eq!((again.reserve, again.show), (None, None));
        assert!(again.poll);
    }

    #[test]
    fn restoring_reserves_once_and_shows_once() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        let d = menubar_step(hidden, &sense(M, false));
        assert_eq!((d.reserve, d.show), (Some(true), Some(true)));
        assert!(!d.poll);
        let again = menubar_step(d.next, &sense(M, false));
        assert_eq!((again.reserve, again.show), (None, None));
    }

    #[test]
    fn shows_only_if_we_hid_it() {
        // Bar never hidden by us: nothing to show, nothing to reserve.
        let d = menubar_step(BarState::default(), &sense(M, false));
        assert_eq!(d, Decision::default());
    }

    #[test]
    fn returning_to_an_old_mode_reserves_and_shows() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        for mode in [Mode::Always, Mode::AutoHide, Mode::OnDemand] {
            // Old modes never see `maximized` (the app does not even read it).
            let d = menubar_step(hidden, &sense(mode, false));
            assert_eq!((d.reserve, d.show), (Some(true), Some(true)), "{mode:?}");
            assert!(!d.poll);
        }
    }

    #[test]
    fn old_modes_never_hide_or_release_the_menu_bar() {
        for mode in [Mode::Always, Mode::AutoHide, Mode::OnDemand] {
            for maximized in [false, true] {
                for busy in [false, true] {
                    let s = Sense {
                        busy,
                        cursor: at(0),
                        ..sense(mode, maximized)
                    };
                    assert_eq!(
                        menubar_step(BarState::default(), &s),
                        Decision::default(),
                        "{mode:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn fullscreen_is_left_untouched() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        for state in [BarState::default(), hidden] {
            for maximized in [false, true] {
                let s = Sense {
                    fullscreen: true,
                    ..sense(M, maximized)
                };
                let d = menubar_step(state, &s);
                assert_eq!((d.reserve, d.show, d.poll), (None, None, false));
                assert_eq!(d.next, state);
            }
        }
    }

    #[test]
    fn touching_the_edge_reveals_and_leaving_hides_again() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        let touch = menubar_step(
            hidden,
            &Sense {
                cursor: at(0),
                ..sense(M, true)
            },
        );
        assert_eq!((touch.reserve, touch.show), (None, Some(true)));
        assert!(touch.next.edge && touch.poll);
        let over = menubar_step(
            touch.next,
            &Sense {
                cursor: at(H / 2),
                ..sense(M, true)
            },
        );
        assert_eq!(over.show, None, "edge carries over while on the bar");
        let away = menubar_step(over.next, &sense(M, true));
        assert_eq!(away.show, Some(false));
        assert!(!away.next.edge);
    }

    #[test]
    fn open_sound_or_wifi_popup_keeps_the_bar_visible() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        let shown = menubar_step(
            hidden,
            &Sense {
                cursor: at(0),
                ..sense(M, true)
            },
        )
        .next;
        // Mixer / Wi-Fi popup open, cursor moved down into it.
        let popup = Sense {
            own_popup: true,
            ..sense(M, true)
        };
        let d = menubar_step(shown, &popup);
        assert_eq!(d.show, None);
        assert!(d.poll);
        // Popup closed: bar hides again.
        assert_eq!(menubar_step(d.next, &sense(M, true)).show, Some(false));
    }

    #[test]
    fn an_azr_window_does_not_reveal_a_hidden_bar() {
        // Cursor on the Dock (an Azr window) while the bar is hidden.
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        let d = menubar_step(
            hidden,
            &Sense {
                own_popup: true,
                ..sense(M, true)
            },
        );
        assert_eq!(d.show, None);
    }

    #[test]
    fn bar_menu_open_keeps_it_visible() {
        let d = menubar_step(
            BarState::default(),
            &Sense {
                busy: true,
                ..sense(M, true)
            },
        );
        assert_eq!((d.reserve, d.show), (Some(false), None));
        assert!(d.poll, "keep polling so it hides once the menu closes");
    }

    #[test]
    fn cursor_on_a_monitor_above_does_not_reveal_the_menu_bar() {
        let hidden = menubar_step(BarState::default(), &sense(M, true)).next;
        for cursor in [
            Some(Cursor {
                dy: -1,
                on_monitor: false,
            }),
            Some(Cursor {
                dy: 0,
                on_monitor: false,
            }),
            None,
        ] {
            let d = menubar_step(
                hidden,
                &Sense {
                    cursor,
                    ..sense(M, true)
                },
            );
            assert_eq!(d.show, None);
        }
    }
}

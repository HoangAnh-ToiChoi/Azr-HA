/// How long the display mode must stay unchanged after a fullscreen game
/// before Azr re-lays its surfaces out (games flip 2560x1440 <-> 1680x1050
/// several times while loading or alt-tabbing).
pub const DISPLAY_SETTLE_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reconfig {
    Defer,
    Apply,
}

/// Decide whether Azr windows may be rebuilt/moved after a display change.
/// `deferred` = a change was swallowed earlier and is still owed one
/// reconfigure; `ms_since_last_change` = time since the last display change.
pub fn reconfigure_now(game_active: bool, deferred: bool, ms_since_last_change: u64) -> Reconfig {
    if game_active || (deferred && ms_since_last_change < DISPLAY_SETTLE_MS) {
        Reconfig::Defer
    } else {
        Reconfig::Apply
    }
}

/// Dock, menu bar and island stay hidden while a game covers their screen
/// and also while the rebuild owed after the game is still waiting for the
/// display mode to settle: they show only once laid out at the real size.
/// The owed rebuild hides surfaces only when a game caused it (its mode
/// flips, its end), not a fullscreen video on another screen.
pub fn owed_by_game(pending: bool, caused_by_game: bool) -> bool {
    pending && caused_by_game
}

pub fn surfaces_hidden(fullscreen_here: bool, reconfigure_owed: bool) -> bool {
    fullscreen_here || reconfigure_owed
}

#[cfg(test)]
mod reconfig_tests {
    use super::*;

    #[test]
    fn display_change_during_game_is_deferred() {
        assert_eq!(reconfigure_now(true, false, 0), Reconfig::Defer);
        assert_eq!(reconfigure_now(true, true, 60_000), Reconfig::Defer);
    }

    #[test]
    fn one_reconfigure_after_game_ends_and_display_settles() {
        assert_eq!(reconfigure_now(false, true, 100), Reconfig::Defer);
        assert_eq!(
            reconfigure_now(false, true, DISPLAY_SETTLE_MS),
            Reconfig::Apply
        );
    }

    #[test]
    fn normal_display_change_without_game_applies() {
        assert_eq!(reconfigure_now(false, false, 0), Reconfig::Apply);
    }

    #[test]
    fn repeated_display_changes_collapse_into_one() {
        // each flip restarts the settle clock: never applies mid-burst
        for _ in 0..5 {
            assert_eq!(reconfigure_now(false, true, 0), Reconfig::Defer);
        }
        assert_eq!(
            reconfigure_now(false, true, DISPLAY_SETTLE_MS),
            Reconfig::Apply
        );
    }

    #[test]
    fn tabbing_out_shows_the_dock_only_after_the_mode_settles() {
        // In the match: hidden.
        assert!(surfaces_hidden(true, true));
        // Tabbed out, the game's mode still settling (the rebuild is owed):
        // still hidden, or the Dock shows at the game's size and then jumps.
        assert!(surfaces_hidden(false, true));
        // Settled and rebuilt at the real size: shown.
        assert!(!surfaces_hidden(false, false));
    }

    #[test]
    fn a_fullscreen_video_does_not_hide_the_dock_on_the_other_screen() {
        assert!(!surfaces_hidden(false, owed_by_game(true, false)));
        assert!(surfaces_hidden(false, owed_by_game(true, true)));
    }

    #[test]
    fn the_mode_must_stand_still_a_full_second() {
        assert_eq!(reconfigure_now(false, true, 900), Reconfig::Defer);
        assert_eq!(reconfigure_now(false, true, 1000), Reconfig::Apply);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Always,
    AutoHide,
    OnDemand,
    /// Top bar: hide while a window is maximized on its monitor; touching the
    /// top edge reveals it over the window.
    HideWhenMaximized,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "always" | "fixed" => Some(Mode::Always),
            "auto" | "smart" | "auto-hide" => Some(Mode::AutoHide),
            "peek" | "demand" => Some(Mode::OnDemand),
            "maximized" => Some(Mode::HideWhenMaximized),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub overlapped: bool,
    pub interacting: bool,
    pub edge_armed: bool,
    pub starting: bool,
    pub fullscreen: bool,
    pub revealing: bool,
    /// A normal (non-fullscreen) window is maximized on the surface's monitor.
    pub maximized_on_monitor: bool,
}

pub fn should_hide(mode: Mode, i: &Inputs) -> bool {
    if i.revealing {
        return false;
    }
    if i.fullscreen {
        return !i.interacting;
    }
    if i.starting {
        return false;
    }
    match mode {
        Mode::Always => false,
        Mode::AutoHide => i.overlapped && !i.interacting && !i.edge_armed,
        Mode::OnDemand => !i.interacting && !i.edge_armed,
        Mode::HideWhenMaximized => i.maximized_on_monitor && !i.interacting && !i.edge_armed,
    }
}

/// Whether the surface on `bar_monitor` sees a maximized window, given the
/// monitors that currently hold one. Only that monitor's bar reacts.
pub fn maximized_on<M: PartialEq>(bar_monitor: &M, maximized_monitors: &[M]) -> bool {
    maximized_monitors.contains(bar_monitor)
}

/// Whether a top bar should keep its appbar space reserved. `reserves` is the
/// surface's normal choice (e.g. Fixed reserves, Overlay does not); only
/// `HideWhenMaximized` gives the space back while a window is maximized.
pub fn should_reserve(mode: Mode, reserves: bool, maximized_on_monitor: bool) -> bool {
    reserves && !(mode == Mode::HideWhenMaximized && maximized_on_monitor)
}

/// Extra pixels below a revealed bar before the cursor counts as gone.
pub const EDGE_MARGIN: i32 = 8;

/// Top-edge reveal for a bar hidden by a maximized window. `dy` is the cursor
/// distance below the bar monitor's top edge, `on_monitor` whether the cursor
/// is on the bar's own monitor (a monitor stacked above never counts). Touching the edge arms the reveal; it stays armed
/// while the cursor remains over the revealed bar (plus a small margin).
pub fn edge_reveal(was_armed: bool, dy: i32, on_monitor: bool, bar_h: i32) -> bool {
    on_monitor && dy >= 0 && (dy == 0 || (was_armed && dy < bar_h + EDGE_MARGIN))
}

/// The menu bar has no auto-hide of its own: it hides only in
/// `HideWhenMaximized` mode (fullscreen is handled by the caller).
pub fn hides_for_maximized(mode: Mode, i: &Inputs) -> bool {
    mode == Mode::HideWhenMaximized && should_hide(mode, i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn i() -> Inputs {
        Inputs::default()
    }

    #[test]
    fn always_never_hides_except_fullscreen() {
        assert!(!should_hide(
            Mode::Always,
            &Inputs {
                overlapped: true,
                ..i()
            }
        ));
        assert!(should_hide(
            Mode::Always,
            &Inputs {
                fullscreen: true,
                ..i()
            }
        ));
    }

    #[test]
    fn autohide_hides_only_when_overlapped_and_idle() {
        assert!(!should_hide(Mode::AutoHide, &i()));
        assert!(should_hide(
            Mode::AutoHide,
            &Inputs {
                overlapped: true,
                ..i()
            }
        ));
        assert!(!should_hide(
            Mode::AutoHide,
            &Inputs {
                overlapped: true,
                interacting: true,
                ..i()
            }
        ));
        assert!(!should_hide(
            Mode::AutoHide,
            &Inputs {
                overlapped: true,
                edge_armed: true,
                ..i()
            }
        ));
    }

    #[test]
    fn ondemand_hides_unless_used_or_edge_touched() {
        assert!(should_hide(Mode::OnDemand, &i()));
        assert!(!should_hide(
            Mode::OnDemand,
            &Inputs {
                interacting: true,
                ..i()
            }
        ));
        assert!(!should_hide(
            Mode::OnDemand,
            &Inputs {
                edge_armed: true,
                ..i()
            }
        ));
    }

    #[test]
    fn startup_animation_blocks_hiding() {
        assert!(!should_hide(
            Mode::OnDemand,
            &Inputs {
                starting: true,
                ..i()
            }
        ));
    }

    #[test]
    fn fullscreen_hides_even_when_edge_is_armed() {
        assert!(should_hide(
            Mode::AutoHide,
            &Inputs {
                fullscreen: true,
                edge_armed: true,
                ..i()
            }
        ));
        assert!(!should_hide(
            Mode::AutoHide,
            &Inputs {
                fullscreen: true,
                interacting: true,
                ..i()
            }
        ));
    }

    #[test]
    fn minimize_reveal_shows_surface_in_every_mode() {
        for mode in [Mode::Always, Mode::AutoHide, Mode::OnDemand] {
            assert!(!should_hide(
                mode,
                &Inputs {
                    revealing: true,
                    overlapped: true,
                    fullscreen: true,
                    ..i()
                }
            ));
        }
    }

    #[test]
    fn legacy_mode_names_map_to_one_policy() {
        assert_eq!(Mode::parse("fixed"), Some(Mode::Always));
        assert_eq!(Mode::parse("smart"), Some(Mode::AutoHide));
        assert_eq!(Mode::parse("peek"), Some(Mode::OnDemand));
        assert_eq!(Mode::parse("???"), None);
    }

    // ---- Top bar "hide when maximized" (task B) ----

    fn bar(mode: Mode, i: &Inputs) -> (bool, bool) {
        let reserves = mode != Mode::OnDemand;
        (
            should_hide(mode, i),
            should_reserve(mode, reserves, i.maximized_on_monitor),
        )
    }

    fn maximized() -> Inputs {
        Inputs {
            maximized_on_monitor: true,
            ..i()
        }
    }

    #[test]
    fn default_top_bar_behaviour_is_unchanged() {
        let s = crate::settings::Settings::default();
        assert_eq!(s.notch, crate::settings::Behavior::Fixed);
        assert_eq!(s.notch.mode(), Mode::Always);
        // A maximized window never hides nor un-reserves the default bar.
        assert!(!should_hide(s.notch.mode(), &maximized()));
        assert!(should_reserve(s.notch.mode(), s.notch.reserves(), true));
        assert!(!hides_for_maximized(s.notch.mode(), &maximized()));
    }

    #[test]
    fn maximizing_a_window_hides_the_top_bar() {
        let m = Mode::HideWhenMaximized;
        assert_eq!(bar(m, &i()), (false, true));
        assert_eq!(bar(m, &maximized()), (true, false));
        assert!(hides_for_maximized(m, &maximized()));
    }

    #[test]
    fn restoring_the_window_brings_the_top_bar_back() {
        let m = Mode::HideWhenMaximized;
        assert_eq!(bar(m, &maximized()), (true, false));
        // Restore, minimize or close: no maximized window remains.
        assert_eq!(bar(m, &i()), (false, true));
        assert!(!hides_for_maximized(m, &i()));
    }

    #[test]
    fn touching_the_top_edge_reveals_the_hidden_bar() {
        let m = Mode::HideWhenMaximized;
        let touching = Inputs {
            edge_armed: true,
            ..maximized()
        };
        // Revealed over the window: visible but still not reserving space.
        assert_eq!(bar(m, &touching), (false, false));
        assert!(!hides_for_maximized(m, &touching));
        // Mouse leaves the edge: hidden again.
        assert_eq!(bar(m, &maximized()), (true, false));
    }

    #[test]
    fn open_bar_menu_keeps_the_bar_visible() {
        let m = Mode::HideWhenMaximized;
        let menu = Inputs {
            interacting: true,
            ..maximized()
        };
        assert!(!should_hide(m, &menu));
        assert!(!hides_for_maximized(m, &menu));
    }

    #[test]
    fn maximized_window_on_second_monitor_does_not_hide_the_bar_on_the_first() {
        let (first, second) = (1u32, 2u32);
        let holding = [second];
        let on_first = Inputs {
            maximized_on_monitor: maximized_on(&first, &holding),
            ..i()
        };
        let on_second = Inputs {
            maximized_on_monitor: maximized_on(&second, &holding),
            ..i()
        };
        assert_eq!(bar(Mode::HideWhenMaximized, &on_first), (false, true));
        assert_eq!(bar(Mode::HideWhenMaximized, &on_second), (true, false));
    }

    #[test]
    fn maximized_on_handles_empty_and_repeated_monitors() {
        assert!(!maximized_on(&1u32, &[]));
        assert!(maximized_on(&1u32, &[1, 1, 3]));
        assert!(!maximized_on(&2u32, &[1, 1, 3]));
    }

    #[test]
    fn fullscreen_still_wins_in_hide_when_maximized() {
        let m = Mode::HideWhenMaximized;
        let full = Inputs {
            fullscreen: true,
            edge_armed: true,
            ..i()
        };
        assert!(should_hide(m, &full));
        assert!(should_hide(
            m,
            &Inputs {
                fullscreen: true,
                ..maximized()
            }
        ));
        assert!(!should_hide(
            m,
            &Inputs {
                fullscreen: true,
                interacting: true,
                ..maximized()
            }
        ));
    }

    /// Every mode x every input combination. Existing modes must ignore the
    /// new `maximized_on_monitor` input entirely (same answer as before).
    #[test]
    fn table_of_every_mode_and_input() {
        fn before(mode: Mode, i: &Inputs) -> bool {
            if i.revealing {
                return false;
            }
            if i.fullscreen {
                return !i.interacting;
            }
            if i.starting {
                return false;
            }
            match mode {
                Mode::Always => false,
                Mode::AutoHide => i.overlapped && !i.interacting && !i.edge_armed,
                Mode::OnDemand => !i.interacting && !i.edge_armed,
                Mode::HideWhenMaximized => unreachable!(),
            }
        }
        for bits in 0u32..128 {
            let b = |n: u32| bits & (1 << n) != 0;
            let inp = Inputs {
                overlapped: b(0),
                interacting: b(1),
                edge_armed: b(2),
                starting: b(3),
                fullscreen: b(4),
                revealing: b(5),
                maximized_on_monitor: b(6),
            };
            for mode in [Mode::Always, Mode::AutoHide, Mode::OnDemand] {
                assert_eq!(
                    should_hide(mode, &inp),
                    before(mode, &inp),
                    "{mode:?} {inp:?}"
                );
                for reserves in [false, true] {
                    assert_eq!(
                        should_reserve(mode, reserves, inp.maximized_on_monitor),
                        reserves,
                        "{mode:?} {inp:?}"
                    );
                }
                assert!(!hides_for_maximized(mode, &inp), "{mode:?} {inp:?}");
            }
            let m = Mode::HideWhenMaximized;
            let want = if inp.revealing {
                false
            } else if inp.fullscreen {
                !inp.interacting
            } else if inp.starting {
                false
            } else {
                inp.maximized_on_monitor && !inp.interacting && !inp.edge_armed
            };
            assert_eq!(should_hide(m, &inp), want, "{inp:?}");
            assert_eq!(hides_for_maximized(m, &inp), want, "{inp:?}");
            assert_eq!(
                should_reserve(m, true, inp.maximized_on_monitor),
                !inp.maximized_on_monitor
            );
            assert!(!should_reserve(m, false, inp.maximized_on_monitor));
        }
    }

    #[test]
    fn maximized_mode_parses_from_settings_key() {
        assert_eq!(Mode::parse("maximized"), Some(Mode::HideWhenMaximized));
    }

    #[test]
    fn edge_reveal_arms_on_touch_and_holds_over_the_bar() {
        let h = 30;
        assert!(edge_reveal(false, 0, true, h));
        assert!(!edge_reveal(false, -3, true, h), "above the top edge");
        assert!(!edge_reveal(false, 10, true, h), "near but not touching");
        assert!(!edge_reveal(false, 0, false, h), "another monitor");
        assert!(
            edge_reveal(true, 20, true, h),
            "moving onto the bar keeps it"
        );
        assert!(edge_reveal(true, h + EDGE_MARGIN - 1, true, h));
        assert!(!edge_reveal(true, h + EDGE_MARGIN, true, h), "left the bar");
        assert!(!edge_reveal(true, 5, false, h), "left the monitor");
    }

    #[test]
    fn cursor_on_a_monitor_above_does_not_reveal_the_bar() {
        let h = 30;
        // A second monitor stacked above: cursor is above the bar's top edge.
        assert!(!edge_reveal(false, -1, true, h));
        assert!(!edge_reveal(false, -400, false, h));
        assert!(
            !edge_reveal(true, -1, true, h),
            "moving up onto it drops the reveal"
        );
        assert!(
            !edge_reveal(false, 0, false, h),
            "top row of another monitor"
        );
    }
}

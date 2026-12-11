//! After a match Stage comes back without moving anything: windows that take
//! the focus on their own (the LoL client restoring itself, Windows picking the
//! next window when the game closes) join the screen; only the user's own
//! switch tidies up again. A window left off screen with no record is brought
//! back when the user asks for it.

use azr_core::stage::{observe_decision, quiet_observe, rescue_needed, Fg, Observed, Stage};
use azr_core::winrect::centered_in;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn visible_not_on_screen_yet() -> Fg {
    Fg {
        managed: true,
        parked: false,
        in_current: false,
        on_screen: true,
        recent_input: false,
    }
}

#[test]
fn after_a_match_the_windows_on_screen_stay_where_they_are() {
    let mut st = Stage::default();
    st.set_screen_apps(3);
    let ch = st.resume_quiet(&s(&["code", "navicat", "chrome", "hoppscotch"]));
    assert!(ch.park.is_empty() && ch.show.is_empty());
    assert_eq!(st.current.len(), 4);
    assert!(st.strip.is_empty());
}

#[test]
fn after_a_match_the_lol_client_restoring_itself_is_adopted_not_switched() {
    let fg = visible_not_on_screen_yet();
    let d = observe_decision(&fg, false);
    assert_eq!(d, Observed::Process, "normally a switch");
    assert_eq!(quiet_observe(d, true, false), Observed::Adopt);

    let mut st = Stage::default();
    st.set_screen_apps(3);
    st.resume_quiet(&s(&["code", "navicat", "chrome", "hoppscotch"]));
    st.adopt_on_screen("lolclient");
    assert_eq!(st.current.len(), 5, "nothing sent to the queue");
    assert!(st.strip.is_empty());
}

#[test]
fn after_a_match_the_users_own_switch_works_as_usual() {
    let d = observe_decision(&visible_not_on_screen_yet(), true);
    assert_eq!(quiet_observe(d, true, true), Observed::Process);
    let d = observe_decision(&visible_not_on_screen_yet(), false);
    assert_eq!(quiet_observe(d, true, true), Observed::Process, "a click");
}

#[test]
fn outside_the_quiet_time_nothing_changes() {
    for d in [Observed::Ignore, Observed::GiveFocusBack, Observed::Process] {
        assert_eq!(quiet_observe(d, false, false), d);
    }
    // A queued window grabbing focus still gets the focus handed back.
    assert_eq!(
        quiet_observe(Observed::GiveFocusBack, true, false),
        Observed::GiveFocusBack
    );
}

#[test]
fn adopting_an_app_already_known_changes_nothing() {
    let mut st = Stage::default();
    st.resume_quiet(&s(&["code"]));
    st.adopt_on_screen("code");
    assert_eq!(st.current, s(&["code"]));
}

#[test]
fn a_window_stuck_off_screen_without_a_record_is_brought_back() {
    assert!(rescue_needed(true, false));
    assert!(!rescue_needed(true, true), "Stage's own queue unparks it");
    assert!(!rescue_needed(false, false), "already on screen");
}

#[test]
fn a_rescued_window_lands_in_the_middle_of_the_screen() {
    let work = (0, 0, 2560, 1392);
    assert_eq!(centered_in((1000, 600), work), (780, 396, 1780, 996));
    // Bigger than the screen: shrunk to fit, top-left on the work area.
    assert_eq!(centered_in((4000, 3000), work), work);
    // A monitor left of the main one.
    assert_eq!(
        centered_in((800, 600), (-1920, 0, 0, 1040)),
        (-1360, 220, -560, 820)
    );
    // Empty size or work area: never a zero or negative window.
    assert_eq!(centered_in((0, 0), work).2 - centered_in((0, 0), work).0, 1);
}

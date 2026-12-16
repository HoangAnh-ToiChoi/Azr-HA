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

#[test]
fn after_a_match_an_app_whose_window_is_on_screen_no_longer_has_a_queue_card() {
    // Game mode brought the queued windows back on screen; their old cards
    // must not stay in the right-hand queue as dead, un-closable pictures.
    let mut st = Stage::default();
    st.set_screen_apps(3);
    st.strip = vec![s(&["chrome"]), s(&["discord", "zalo"]), s(&["claude"])];
    st.resume_quiet(&s(&["chrome", "discord"]));
    assert_eq!(st.current, s(&["chrome", "discord"]));
    assert_eq!(st.strip, vec![s(&["zalo"]), s(&["claude"])]);
}

#[test]
fn a_window_that_was_queued_when_the_snapshot_ran_still_goes_home_after_a_match() {
    use azr_core::stage::remember_places;
    use azr_core::winrect::squeezed_back;
    // Chrome (hwnd 1) sat on screen at its home; Claude (hwnd 2) was in the
    // queue or minimized, so the 3 s snapshot did not see it. Game mode put
    // both on screen; the game's small screen squeezed both to the top-left.
    let earlier = vec![(1, (100, 100, 1900, 1300)), (2, (200, 150, 2000, 1250))];
    let seen_while_2_was_queued = vec![(1, (100, 100, 1900, 1300))];
    let alive = [1, 2];
    let saved = remember_places(&earlier, &seen_while_2_was_queued, &alive);
    let squeezed = [(1, (0, 0, 1680, 1010)), (2, (0, 0, 1680, 1010))];
    let back = squeezed_back(&saved, &squeezed, (1680, 1050));
    assert_eq!(back.len(), 2, "both windows go home, not only the one seen");
    assert!(back.contains(&(2, (200, 150, 2000, 1250))));
}

#[test]
fn remembered_places_forget_closed_windows_and_prefer_the_newest_sighting() {
    use azr_core::stage::remember_places;
    let earlier = vec![(1, (0, 0, 10, 10)), (2, (5, 5, 50, 50)), (3, (1, 1, 2, 2))];
    let seen = vec![(1, (20, 20, 90, 90))];
    let out = remember_places(&earlier, &seen, &[1, 2]);
    assert_eq!(out, vec![(1, (20, 20, 90, 90)), (2, (5, 5, 50, 50))]);
    assert!(remember_places(&[], &[], &[]).is_empty());
}

#[test]
fn four_apps_left_on_screen_after_a_match_become_four_queue_cards() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["chrome", "riot", "code", "claude"]));
    assert_eq!(st.current.len(), 4);
    let ch = st.desktop();
    assert_eq!(st.strip.len(), 4, "one card per app, not one stack");
    assert!(st.strip.iter().all(|g| g.len() == 1));
    assert_eq!(st.strip[0], s(&["claude"]), "the app used last is on top");
    assert_eq!(ch.park.len(), 4);
}

#[test]
fn switching_after_a_match_queues_each_app_alone() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["chrome", "riot", "code"]));
    let ch = st.focus("discord", &s(&[]));
    assert_eq!(st.current, s(&["discord"]));
    assert_eq!(st.strip, vec![s(&["code"]), s(&["riot"]), s(&["chrome"])]);
    assert_eq!(ch.park.len(), 3);
    assert_eq!(ch.show, s(&["discord"]));
}

#[test]
fn minimizing_after_a_match_queues_only_that_app_as_its_own_card() {
    // Sếp 16/12: after a game nothing else may be minimized along with it.
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["chrome", "riot"]));
    st.minimize("riot");
    assert_eq!(st.strip, vec![s(&["riot"])]);
    assert_eq!(st.current, s(&["chrome"]));
}

#[test]
fn three_shared_screen_apps_still_leave_as_one_group() {
    let mut st = Stage::default();
    st.set_screen_apps(3);
    st.resume_quiet(&s(&["chrome", "riot", "code"]));
    st.desktop();
    assert_eq!(st.strip, vec![s(&["chrome", "riot", "code"])]);
}

#[test]
fn live_previews_wait_until_the_card_has_landed() {
    use azr_core::stage::{live_may_start, LIVE_AFTER_FLY_MS};
    assert!(!live_may_start(true, None), "still flying");
    assert!(
        !live_may_start(false, Some(LIVE_AFTER_FLY_MS - 1)),
        "just landed"
    );
    assert!(live_may_start(false, Some(LIVE_AFTER_FLY_MS)));
    assert!(live_may_start(false, None), "no flight happened");
}

#[test]
fn a_closed_loose_app_relaunched_and_grouped_stays_grouped() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.focus("chrome", &s(&[]));
    st.resume_quiet(&s(&["riot"]));
    // Riot closes: Stage forgets it, including the "loose" mark.
    st.prune(&s(&["chrome"]));
    assert!(!st.loose.contains(&"riot".to_string()));
    // Riot is started again and the user adds it to Stage with chrome.
    st.add_to_stage("riot");
    st.desktop();
    assert_eq!(st.strip, vec![s(&["chrome", "riot"])], "still one group");
}

#[test]
fn a_queued_app_flickering_on_screen_keeps_its_card() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.strip = vec![s(&["chrome"]), s(&["claude"])];
    // A parked window shows for a moment (early unpark, refused park).
    st.adopt_on_screen("claude");
    assert_eq!(st.strip, vec![s(&["chrome"]), s(&["claude"])]);
}

#[test]
fn after_a_match_the_last_used_app_is_the_top_card() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["chrome", "riot", "code"]));
    // The user used chrome last, although it was adopted first.
    st.focus("chrome", &s(&[]));
    st.desktop();
    assert_eq!(st.strip[0], s(&["chrome"]), "last used on top");
}

#[test]
fn after_a_game_an_app_minimizing_itself_does_not_take_the_others_along() {
    // Log 1797358327: the League client minimized itself after the match and
    // Chrome and Claude flew to the strip with it (`fly: start n=3`).
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["leagueclient", "chrome", "claude"]));
    let ch = st.minimize("leagueclient");
    assert_eq!(ch.park, s(&["leagueclient"]));
    assert_eq!(st.current, s(&["chrome", "claude"]));
}

#[test]
fn a_normal_stage_group_still_minimizes_together() {
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.add_to_stage("chrome");
    st.add_to_stage("claude");
    let ch = st.minimize("chrome");
    assert_eq!(ch.park, s(&["chrome", "claude"]));
    assert!(st.current.is_empty());
}

#[test]
fn after_a_game_windows_handing_focus_to_chrome_keeps_claude_on_screen() {
    // The League client minimizes itself, Windows activates Chrome: that is
    // not the user's switch, Claude must stay where it is.
    let mut st = Stage::default();
    st.set_screen_apps(1);
    st.resume_quiet(&s(&["leagueclient", "chrome", "claude"]));
    st.minimize("leagueclient");
    let ch = st.focus("chrome", &s(&["leagueclient", "chrome", "claude"]));
    assert!(ch.park.is_empty(), "parked {:?}", ch.park);
    let mut on = st.current.clone();
    on.sort();
    assert_eq!(on, s(&["chrome", "claude"]));
}

//! One Stage per monitor: a laptop (screen 1) and a phone used as a second
//! screen (screen 2).

use azr_core::stage::{window_key, Stage};
use azr_core::stage_screens::{elsewhere, Elsewhere, Seen};

const LAPTOP: isize = 1;
const PHONE: isize = 2;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn seen(windows: &[(&str, isize, isize)]) -> Vec<Seen> {
    windows
        .iter()
        .map(|(card, hwnd, screen)| Seen {
            card: card.to_string(),
            hwnd: *hwnd,
            screen: *screen,
        })
        .collect()
}

/// Zed on the laptop, Discord on the phone.
fn zed_and_discord() -> (Stage, Vec<Seen>) {
    let st = Stage {
        current: s(&["discord", "zed"]),
        ..Default::default()
    };
    (st, seen(&[("zed", 10, LAPTOP), ("discord", 20, PHONE)]))
}

#[test]
fn opening_chrome_on_the_laptop_leaves_discord_on_the_phone_screen() {
    let (mut st, mut on) = zed_and_discord();
    on.push(seen(&[("chrome", 30, LAPTOP)]).remove(0));
    let away = elsewhere(&on, "chrome", &[LAPTOP], true);
    let ch = st.focus_beside("chrome", &s(&["chrome", "zed", "discord"]), false, &away);
    assert_eq!(ch.park, s(&["zed"]));
    assert_eq!(st.current, s(&["discord", "chrome"]));
    assert_eq!(st.strip, vec![s(&["zed"])]);
}

#[test]
fn clicking_discord_on_the_phone_only_clears_the_phone_screen() {
    let mut st = Stage {
        current: s(&["zed", "notes", "discord"]),
        loose: s(&["discord"]),
        ..Default::default()
    };
    let on = seen(&[
        ("zed", 10, LAPTOP),
        ("notes", 40, PHONE),
        ("discord", 20, PHONE),
    ]);
    let running = s(&["zed", "notes", "discord"]);
    // Already on screen: a click moves nothing, on either screen.
    let ch = st.focus_beside(
        "discord",
        &running,
        false,
        &elsewhere(&on, "discord", &[PHONE], true),
    );
    assert!(ch.park.is_empty());
    // A new app on the phone clears the phone.
    let ch = st.focus_beside(
        "mail",
        &running,
        false,
        &elsewhere(&on, "mail", &[PHONE], true),
    );
    assert_eq!(ch.park, s(&["notes", "discord"]));
    assert_eq!(st.current, s(&["zed", "mail"]));
}

#[test]
fn a_strip_card_comes_back_to_its_own_screen_and_clears_only_that_one() {
    let mut st = Stage {
        current: s(&["notes", "zed"]),
        strip: vec![s(&["discord"])],
        ..Default::default()
    };
    let on = seen(&[("zed", 10, LAPTOP), ("notes", 40, PHONE)]);
    let ch = st.focus_beside(
        "discord",
        &s(&["zed", "notes", "discord"]),
        false,
        &elsewhere(&on, "discord", &[PHONE], true),
    );
    assert_eq!(ch.show, s(&["discord"]));
    assert_eq!(ch.park, s(&["notes"]));
    assert_eq!(st.current, s(&["zed", "discord"]));
}

#[test]
fn minimizing_discord_on_the_phone_leaves_zed_on_the_laptop() {
    let (mut st, on) = zed_and_discord();
    let ch = st.minimize_beside("discord", &elsewhere(&on, "discord", &[PHONE], true));
    assert_eq!(ch.park, s(&["discord"]));
    assert_eq!(st.current, s(&["zed"]));
}

#[test]
fn clicking_the_desktop_of_the_laptop_leaves_the_phone_alone() {
    let (mut st, on) = zed_and_discord();
    let ch = st.desktop_beside(&elsewhere(&on, "", &[LAPTOP], true));
    assert_eq!(ch.park, s(&["zed"]));
    assert_eq!(st.current, s(&["discord"]));
}

#[test]
fn an_app_on_both_screens_only_gives_up_its_window_on_this_one() {
    let mut st = Stage {
        current: s(&["chrome"]),
        ..Default::default()
    };
    let on = seen(&[
        ("chrome", 30, LAPTOP),
        ("chrome", 31, PHONE),
        ("zed", 10, LAPTOP),
    ]);
    let running = s(&["chrome", "zed"]);
    let ch = st.focus_beside(
        "zed",
        &running,
        false,
        &elsewhere(&on, "zed", &[LAPTOP], true),
    );
    let laptop_window = window_key("chrome", 30);
    assert_eq!(ch.park, vec![laptop_window.clone()]);
    assert_eq!(st.current, s(&["chrome", "zed"]));
    assert_eq!(st.strip, vec![vec![laptop_window]]);
}

#[test]
fn an_app_on_both_screens_stays_whole_when_windows_are_not_queued_one_by_one() {
    let mut st = Stage {
        current: s(&["chrome"]),
        ..Default::default()
    };
    let on = seen(&[("chrome", 30, LAPTOP), ("chrome", 31, PHONE)]);
    let away = elsewhere(&on, "zed", &[LAPTOP], false);
    let ch = st.focus_beside("zed", &s(&["chrome", "zed"]), false, &away);
    assert!(ch.park.is_empty());
    assert_eq!(st.current, s(&["chrome", "zed"]));
}

#[test]
fn clicking_the_app_in_use_does_not_split_an_app_on_both_screens() {
    let mut st = Stage {
        current: s(&["chrome", "zed"]),
        screen_apps: 2,
        ..Default::default()
    };
    let on = seen(&[
        ("chrome", 30, LAPTOP),
        ("chrome", 31, PHONE),
        ("zed", 10, LAPTOP),
    ]);
    let before = st.clone();
    let away = elsewhere(&on, "zed", &[LAPTOP], true);
    let ch = st.focus_beside("zed", &s(&["chrome", "zed"]), false, &away);
    assert!(ch.park.is_empty() && ch.show.is_empty());
    assert_eq!(st, before);
}

#[test]
fn turning_stage_on_leaves_the_phone_screen_as_it_is() {
    // Stage knows nothing yet; Discord is on the phone.
    let mut st = Stage::default();
    let on = seen(&[
        ("zed", 10, LAPTOP),
        ("notes", 40, LAPTOP),
        ("discord", 20, PHONE),
    ]);
    let ch = st.focus_beside(
        "zed",
        &s(&["zed", "notes", "discord"]),
        false,
        &elsewhere(&on, "zed", &[LAPTOP], true),
    );
    assert_eq!(ch.park, s(&["notes"]));
    assert_eq!(st.current, s(&["discord", "zed"]));
}

#[test]
fn a_window_whose_screen_is_unknown_is_treated_as_the_same_screen() {
    let on = seen(&[("zed", 10, 0), ("discord", 20, PHONE)]);
    assert_eq!(
        elsewhere(&on, "chrome", &[LAPTOP], true).cards,
        s(&["discord"])
    );
    // Nor does an unknown target spare anything.
    assert_eq!(elsewhere(&on, "chrome", &[0], true), Elsewhere::default());
}

#[test]
fn one_monitor_or_the_option_off_behaves_exactly_as_before() {
    let on = seen(&[("zed", 10, LAPTOP), ("discord", 20, LAPTOP)]);
    let away = elsewhere(&on, "chrome", &[LAPTOP], true);
    assert_eq!(away, Elsewhere::default());
    let running = s(&["chrome", "zed", "discord"]);
    for shared in 1..=3 {
        let mut new = Stage {
            current: s(&["discord", "zed"]),
            screen_apps: shared,
            ..Default::default()
        };
        let mut old = new.clone();
        assert_eq!(
            new.focus_beside("chrome", &running, false, &away),
            old.focus_ex("chrome", &running, false)
        );
        assert_eq!(new.minimize_beside("chrome", &away), old.minimize("chrome"));
        assert_eq!(new.desktop_beside(&away), old.desktop());
        assert_eq!(new, old);
    }
}

#[test]
fn a_maximized_app_on_the_laptop_does_not_clear_the_phone() {
    let (mut st, on) = zed_and_discord();
    st.screen_apps = 2;
    let away = elsewhere(&on, "chrome", &[LAPTOP], true);
    let ch = st.focus_beside("chrome", &s(&["chrome", "zed", "discord"]), true, &away);
    assert_eq!(ch.park, s(&["zed"]));
    assert_eq!(st.current, s(&["discord", "chrome"]));
}

#[test]
fn a_card_going_back_to_both_screens_makes_room_on_both() {
    let mut st = Stage {
        current: s(&["zed", "notes"]),
        strip: vec![s(&["chrome"])],
        ..Default::default()
    };
    let on = seen(&[("zed", 10, LAPTOP), ("notes", 40, PHONE)]);
    let away = elsewhere(&on, "chrome", &[LAPTOP, PHONE], true);
    let ch = st.focus_beside("chrome", &s(&["zed", "notes", "chrome"]), false, &away);
    assert_eq!(ch.park, s(&["zed", "notes"]));
    assert_eq!(st.current, s(&["chrome"]));
}

#[test]
fn minimizing_one_window_of_an_app_that_is_also_on_the_phone_takes_nothing_else() {
    let window = window_key("chrome", 30);
    let mut st = Stage {
        current: vec!["chrome".into(), window.clone(), "zed".into()],
        ..Default::default()
    };
    let on = seen(&[
        ("chrome", 31, PHONE),
        (&window, 30, LAPTOP),
        ("zed", 10, LAPTOP),
    ]);
    let ch = st.minimize_beside(&window, &elsewhere(&on, &window, &[LAPTOP], true));
    assert_eq!(ch.park, vec![window]);
    assert_eq!(st.current, s(&["chrome", "zed"]));
}

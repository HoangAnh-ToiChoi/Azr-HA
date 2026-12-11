//! Minimizing one window of an app that still has another window on screen:
//! with the setting on, only that window goes to the queue, as its own card.

use azr_core::stage::{card_key, card_owns, minimize_key, split_key, window_key, Stage};

const CHROME: &str = r"c:\chrome\chrome.exe";
const A: isize = 1111;
const B: isize = 2222;

fn on_screen(st: &mut Stage, apps: &[&str]) {
    let running: Vec<String> = apps.iter().map(|a| a.to_string()).collect();
    for a in apps {
        st.focus(a, &running);
    }
}

#[test]
fn minimizing_one_of_two_chrome_windows_leaves_the_other_on_screen() {
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let key = minimize_key(CHROME, A, true, true);
    assert_eq!(key, window_key(CHROME, A));
    let ch = st.minimize(&key);
    assert_eq!(ch.park, vec![key.clone()]);
    assert!(st.current.contains(&CHROME.to_string()), "B stays");
    assert_eq!(st.strip, vec![vec![key]]);
    // The parked card owns A only; the app on screen keeps B, not A.
    let split = st.split_windows();
    assert!(card_owns(&window_key(CHROME, A), CHROME, A, &split));
    assert!(!card_owns(&window_key(CHROME, A), CHROME, B, &split));
    assert!(card_owns(CHROME, CHROME, B, &split));
    assert!(!card_owns(CHROME, CHROME, A, &split));
}

#[test]
fn clicking_the_window_card_brings_back_only_that_window() {
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let key = window_key(CHROME, A);
    st.minimize(&key);
    let running = vec![CHROME.to_string(), key.clone()];
    let ch = st.focus(&key, &running);
    assert_eq!(ch.show, vec![key.clone()]);
    assert!(ch.park.is_empty(), "B is not sent away: {:?}", ch.park);
    // Back beside B, A is one of Chrome's windows again: no card left over.
    assert_eq!(st.current, vec![CHROME.to_string()]);
    assert!(st.split_windows().is_empty());
    assert!(st.on_screen(&key));
    // Minimized again right away: only A leaves again.
    let again = st.minimize(&minimize_key(CHROME, A, true, true));
    assert_eq!(again.park, vec![key]);
    assert_eq!(st.current, vec![CHROME.to_string()]);
}

#[test]
fn shared_screen_a_returning_window_takes_no_extra_slot() {
    let mut st = Stage::default();
    st.set_screen_apps(2);
    let discord = r"c:\discord.exe";
    on_screen(&mut st, &[CHROME, discord]);
    let key = window_key(CHROME, A);
    st.minimize(&key);
    let running = vec![CHROME.to_string(), discord.to_string(), key.clone()];
    st.focus(&key, &running);
    assert_eq!(st.current.len(), 2, "{:?}", st.current);
    assert!(st.split_windows().is_empty());
}

#[test]
fn turning_the_setting_off_leaves_no_split_window_on_screen() {
    // A came back beside B, so it is plain Chrome again: minimizing with the
    // setting off sends the whole app, like before.
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let key = window_key(CHROME, A);
    st.minimize(&key);
    st.focus(&key, &[CHROME.to_string(), key.clone()]);
    let ch = st.minimize(&minimize_key(CHROME, B, true, false));
    assert_eq!(ch.park, vec![CHROME.to_string()]);
    assert!(st.current.is_empty());
}

#[test]
fn a_single_window_app_still_goes_to_the_queue_as_the_app() {
    assert_eq!(minimize_key(CHROME, A, false, true), CHROME);
}

#[test]
fn with_the_setting_off_minimizing_one_chrome_window_still_hides_the_whole_app() {
    assert_eq!(minimize_key(CHROME, A, true, false), CHROME);
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let ch = st.minimize(CHROME);
    assert_eq!(ch.park, vec![CHROME.to_string()]);
    assert!(st.split_windows().is_empty());
}

#[test]
fn minimizing_the_last_window_on_screen_makes_a_second_card() {
    // Q1: A is a card; minimizing B (the last one on screen) queues the app.
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    st.minimize(&window_key(CHROME, A));
    let key = minimize_key(CHROME, B, false, true);
    st.minimize(&key);
    assert_eq!(st.strip.len(), 2);
    assert!(st.current.is_empty());
}

#[test]
fn closing_a_window_card_removes_only_that_card() {
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let key = window_key(CHROME, A);
    st.minimize(&key);
    st.prune(&[CHROME.to_string()]);
    assert!(st.strip.is_empty());
    assert_eq!(st.current, vec![CHROME.to_string()]);
}

#[test]
fn a_window_card_survives_a_restart_while_its_window_lives() {
    let mut st = Stage::default();
    let key = window_key(CHROME, A);
    assert!(st.adopt(std::slice::from_ref(&key)).is_empty());
    assert_eq!(st.split_windows(), vec![A]);
    assert_eq!(card_key(CHROME, A, &st.split_windows()), key);
    assert_eq!(card_key(CHROME, B, &st.split_windows()), CHROME);
}

#[test]
fn a_split_window_keeps_its_own_card_key() {
    // Once split, minimizing it again uses its own key even with the setting off.
    let split = vec![A];
    assert_eq!(card_key(CHROME, A, &split), window_key(CHROME, A));
}

// Edge cases.

#[test]
fn split_key_reads_back_the_app_and_window() {
    assert_eq!(split_key(&window_key(CHROME, A)), (CHROME, Some(A)));
    assert_eq!(split_key(CHROME), (CHROME, None));
}

#[test]
fn a_path_with_a_hash_is_not_taken_for_a_window_card() {
    let odd = r"c:\apps\c#tools\tool.exe";
    assert_eq!(split_key(odd), (odd, None));
    assert_eq!(split_key("chrome.exe#abc"), ("chrome.exe#abc", None));
    let k = window_key(odd, B);
    assert_eq!(split_key(&k), (odd, Some(B)));
}

#[test]
fn another_app_never_owns_a_window_card_window() {
    let split = vec![A];
    assert!(!card_owns(r"c:\discord.exe", CHROME, A, &split));
    assert!(!card_owns(
        &window_key(CHROME, A),
        r"c:\discord.exe",
        A,
        &split
    ));
}

#[test]
fn switching_to_another_app_takes_both_chrome_cards_off_screen_together() {
    let mut st = Stage::default();
    on_screen(&mut st, &[CHROME]);
    let key = window_key(CHROME, A);
    st.minimize(&key);
    st.focus(&key, &[CHROME.to_string(), key.clone()]);
    let discord = r"c:\discord.exe".to_string();
    // A rejoined Chrome, so Stage now lists it as plain Chrome.
    let ch = st.focus(&discord, &[CHROME.to_string(), discord.clone()]);
    assert_eq!(
        ch.park,
        vec![CHROME.to_string()],
        "one Chrome card, A and B"
    );
    assert_eq!(st.current, vec![discord]);
}

#[test]
fn switching_to_the_app_while_its_window_card_is_on_screen_merges_them() {
    // A came back alone (Chrome not on screen), then Alt+Tab to B.
    let mut st = Stage::default();
    let key = window_key(CHROME, A);
    st.adopt(std::slice::from_ref(&key));
    st.focus(&key, &[key.clone()]);
    assert_eq!(st.current, vec![key.clone()]);
    st.focus(CHROME, &[CHROME.to_string(), key.clone()]);
    assert_eq!(st.current, vec![CHROME.to_string()]);
    assert!(st.split_windows().is_empty());
}

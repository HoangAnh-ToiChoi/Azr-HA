//! Stage Manager behaviour as the user sees it: how many apps share the main
//! screen, where minimized apps go, what happens when the queue is full, plus
//! the window-position maths used when a window leaves and re-enters the screen.

use azr_core::stage::{
    adoptable, input_is_intent, intent_matches, observe_decision, queued_anew, reconcile_targets,
    reconcile_targets_once, still_queued, Fg, Intent, Observed, INTENT_TTL_MS,
};
use azr_core::stage::{
    card_depth, card_turn, dock_activation_may_minimize, dock_click,
    dock_click_after_dock_minimize, early_restore_delay_ms, is_double_click, minimize_route,
    minimizes_to_park, needs_dock_snapshot, strip_wanted, DockClick, MinimizeRoute, MinimizeSource,
    Stage,
};

#[test]
fn dock_click_on_a_queued_app_brings_it_back_to_the_screen() {
    // Windows may still think the queued app is in front right after it was minimized.
    assert_eq!(
        dock_click(true, true, false, false),
        DockClick::BringFromQueue
    );
    assert_eq!(
        dock_click(true, false, false, false),
        DockClick::BringFromQueue
    );
}

#[test]
fn dock_click_after_minimize_puts_the_app_back_on_screen() {
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("discord", &running);
    st.focus("chrome", &running);
    st.minimize("chrome");
    let ch = st.focus("chrome", &running);
    assert!(ch.show.contains(&"chrome".to_string()));
    assert_eq!(st.current, s(&["chrome"]));
}

#[test]
fn queue_cards_keep_todays_turn_when_tilt_is_off() {
    assert_eq!(card_turn(false), 22.0);
}

#[test]
fn tilted_queue_cards_turn_deeper_without_leaning() {
    // Turned further around the vertical axis only: the inner edge recedes
    // (depth), the card is not slanted up or down.
    let t = card_turn(true);
    assert!(t >= 45.0 && t < 60.0, "clearly deeper than today's 22°");
    assert!(
        card_depth(true) < card_depth(false),
        "stronger perspective when tilted"
    );
}

#[test]
fn clicks_while_the_app_slides_in_or_a_double_click_change_nothing() {
    // settling = the app is still sliding in, or this click is the 2nd of a double-click.
    for (q, f, m) in [
        (true, true, false),
        (false, true, false),
        (true, false, false),
    ] {
        assert_eq!(dock_click(q, f, m, true), DockClick::Ignore);
    }
}

#[test]
fn second_click_on_the_same_icon_within_the_windows_double_click_time_is_a_double_click() {
    assert!(is_double_click(Some((3, 1000)), (3, 1300), 500));
    assert!(
        !is_double_click(Some((3, 1000)), (3, 1600), 500),
        "too slow"
    );
    assert!(
        !is_double_click(Some((2, 1000)), (3, 1100), 500),
        "other icon"
    );
    assert!(!is_double_click(None, (3, 1100), 500));
    assert!(
        is_double_click(Some((3, u32::MAX - 100)), (3, 100), 500),
        "tick counter wraps"
    );
}

#[test]
fn dock_click_on_the_app_in_front_sends_it_down_to_the_dock() {
    assert_eq!(
        dock_click(false, true, false, false),
        DockClick::MinimizeToDock
    );
}

#[test]
fn dock_click_on_a_background_or_minimized_app_opens_it() {
    assert_eq!(dock_click(false, false, false, false), DockClick::Open);
    assert_eq!(dock_click(false, true, true, false), DockClick::Open);
    assert_eq!(dock_click(false, false, true, false), DockClick::Open);
}

#[test]
fn windows_effect_with_queue_option_still_needs_a_dock_snapshot() {
    assert!(needs_dock_snapshot(true, 2, true, true));
    assert!(needs_dock_snapshot(false, 2, true, true));
}

#[test]
fn no_snapshots_when_effects_off_and_queue_option_off() {
    assert!(!needs_dock_snapshot(true, 2, false, true));
    assert!(!needs_dock_snapshot(false, 0, true, false));
}

#[test]
fn effects_on_always_need_snapshots() {
    assert!(needs_dock_snapshot(true, 0, false, false));
    assert!(needs_dock_snapshot(true, 1, false, true));
}

#[test]
fn title_bar_minimize_goes_to_the_queue() {
    assert_eq!(
        minimize_route(MinimizeSource::Other, true),
        MinimizeRoute::Queue
    );
}

#[test]
fn dock_click_minimize_goes_to_the_dock() {
    assert_eq!(
        minimize_route(MinimizeSource::Dock, true),
        MinimizeRoute::Dock
    );
}

#[test]
fn with_the_option_off_every_minimize_goes_to_the_dock() {
    assert_eq!(
        minimize_route(MinimizeSource::Other, false),
        MinimizeRoute::Dock
    );
    assert_eq!(
        minimize_route(MinimizeSource::Dock, false),
        MinimizeRoute::Dock
    );
}
use azr_core::winrect::{
    keep_title_bar_reachable, screen_to_workspace, shift, slide_in_rects, unshift,
    workspace_offset, workspace_to_screen,
};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn in_strip(st: &Stage, app: &str) -> bool {
    st.strip.iter().any(|g| g.iter().any(|a| a == app))
}

fn shared(n: usize) -> Stage {
    Stage {
        screen_apps: n,
        ..Default::default()
    }
}

const ALL: [&str; 4] = ["a", "b", "c", "d"];
const MON: (i32, i32, i32, i32) = (0, 0, 1920, 1080);
const WORK_TOP_BAR: (i32, i32, i32, i32) = (0, 32, 1920, 1080);

// --- how many apps share the main screen ---

#[test]
fn switching_app_queues_the_previous_one_on_the_right() {
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("chrome", &running);
    let ch = st.focus("discord", &running);
    assert_eq!(st.current, s(&["discord"]));
    assert_eq!(st.strip[0], s(&["chrome"]));
    assert_eq!(ch.park, s(&["chrome"]));
    assert_eq!(ch.show, s(&["discord"]));
    assert!(ch.minimize.is_empty());
}

#[test]
fn three_windowed_apps_share_the_main_screen() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    let b = st.focus("b", &running);
    let c = st.focus("c", &running);
    assert_eq!(st.current, s(&["a", "b", "c"]));
    assert!(b.park.is_empty() && c.park.is_empty());
    assert_eq!(b.show, s(&["b"]));
    assert_eq!(st.strip, vec![s(&["d"])]);
}

#[test]
fn two_apps_setting_keeps_two_on_screen() {
    let mut st = shared(2);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    let ch = st.focus("c", &running);
    assert_eq!(st.current, s(&["b", "c"]));
    assert_eq!(ch.park, s(&["a"]));
}

#[test]
fn fourth_windowed_app_queues_the_least_recent() {
    let mut st = shared(3);
    let running = s(&ALL);
    for a in ["a", "b", "c"] {
        st.focus(a, &running);
    }
    // "a" is used again, so "b" is now the least recently used.
    st.focus("a", &running);
    let ch = st.focus("d", &running);
    assert_eq!(ch.park, s(&["b"]));
    assert_eq!(ch.show, s(&["d"]));
    assert_eq!(st.current, s(&["c", "a", "d"]));
    assert_eq!(st.strip[0], s(&["b"]));
}

#[test]
fn maximized_app_stands_alone_on_the_main_screen() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    let ch = st.focus_ex("c", &running, true);
    assert_eq!(st.current, s(&["c"]));
    assert_eq!(ch.show, s(&["c"]));
    assert!(ch.park.contains(&"a".to_string()) && ch.park.contains(&"b".to_string()));
    assert!(in_strip(&st, "a") && in_strip(&st, "b"));
}

#[test]
fn maximizing_an_app_already_on_screen_sends_the_others_to_the_queue() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    let ch = st.focus_ex("a", &running, true);
    assert_eq!(st.current, s(&["a"]));
    assert_eq!(ch.park, s(&["b"]));
    assert!(ch.show.is_empty());
}

#[test]
fn leaving_maximized_does_not_bring_queued_apps_back() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    st.focus_ex("a", &running, true);
    let ch = st.focus_ex("a", &running, false);
    assert_eq!(st.current, s(&["a"]));
    assert!(ch.show.is_empty() && ch.park.is_empty());
    assert!(in_strip(&st, "b"));
}

#[test]
fn maximized_flag_is_ignored_with_the_default_one_app_setting() {
    let mut st = Stage::default();
    let running = s(&["a", "b"]);
    st.focus("a", &running);
    let ch = st.focus_ex("b", &running, true);
    assert_eq!(st.current, s(&["b"]));
    assert_eq!(ch.park, s(&["a"]));
}

// --- minimize and the queue ---

#[test]
fn minimize_sends_the_app_to_the_queue_not_the_dock() {
    let mut st = Stage::default();
    let running = s(&["chrome", "discord", "code"]);
    st.focus("chrome", &running);
    let ch = st.minimize("chrome");
    assert_eq!(ch.park, s(&["chrome"]));
    assert!(ch.minimize.is_empty());
    assert_eq!(st.strip[0], s(&["chrome"]));
    assert!(st.current.is_empty());
}

#[test]
fn minimizing_one_of_three_shared_apps_queues_only_that_app() {
    let mut st = shared(3);
    let running = s(&ALL);
    for a in ["a", "b", "c"] {
        st.focus(a, &running);
    }
    let ch = st.minimize("b");
    assert_eq!(ch.park, s(&["b"]));
    assert_eq!(st.current, s(&["a", "c"]));
    assert_eq!(st.strip[0], s(&["b"]));
}

#[test]
fn minimize_of_an_app_already_in_the_queue_changes_nothing() {
    let mut st = Stage::default();
    st.focus("chrome", &s(&["chrome"]));
    st.minimize("chrome");
    let before = st.clone();
    let ch = st.minimize("chrome");
    assert_eq!(st, before);
    assert!(ch.park.is_empty() && ch.show.is_empty() && ch.minimize.is_empty());
}

#[test]
fn minimize_of_an_app_the_stage_never_saw_parks_just_that_app() {
    let mut st = Stage::default();
    st.focus("chrome", &s(&["chrome"]));
    let ch = st.minimize("vlc");
    assert_eq!(ch.park, s(&["vlc"]));
    assert_eq!(st.current, s(&["chrome"]));
    assert_eq!(st.strip, vec![s(&["vlc"])]);
}

#[test]
fn minimize_parks_the_whole_current_group_with_one_app_setting() {
    let mut st = Stage::default();
    st.focus("a", &s(&["a", "b"]));
    st.add_to_stage("b");
    let ch = st.minimize("b");
    assert_eq!(ch.park, s(&["a", "b"]));
    assert!(st.current.is_empty());
    assert_eq!(st.strip[0], s(&["a", "b"]));
}

#[test]
fn minimize_twice_in_a_row_parks_once() {
    let mut st = Stage::default();
    st.focus("a", &s(&["a"]));
    let first = st.minimize("a");
    let second = st.minimize("a");
    assert_eq!(first.park, s(&["a"]));
    assert!(second.park.is_empty());
    assert_eq!(st.strip.len(), 1);
}

// --- full queue ---

fn fill_queue(st: &mut Stage, apps: &[String]) -> azr_core::stage::Change {
    let mut last = Default::default();
    for a in apps {
        st.focus(a, apps);
        last = st.minimize(a);
    }
    last
}

#[test]
fn full_queue_sends_the_oldest_to_the_dock() {
    let mut st = Stage {
        max: 2,
        overflow_to_dock: true,
        ..Default::default()
    };
    let apps = s(&["app1", "app2", "app3"]);
    let ch = fill_queue(&mut st, &apps);
    assert_eq!(ch.minimize, s(&["app1"]));
    assert!(!ch.show.contains(&"app1".to_string()));
    assert!(!in_strip(&st, "app1"));
    assert_eq!(st.strip.len(), 2);
    assert_eq!(ch.park, s(&["app3"]));
}

#[test]
fn full_queue_with_the_default_returns_the_oldest_to_the_screen() {
    let mut st = Stage {
        max: 2,
        ..Default::default()
    };
    let apps = s(&["app1", "app2", "app3"]);
    let ch = fill_queue(&mut st, &apps);
    assert!(ch.minimize.is_empty());
    assert_eq!(ch.show, s(&["app1"]));
    assert!(!in_strip(&st, "app1"));
}

#[test]
fn default_settings_keep_one_app_and_original_overflow() {
    let st = Stage::default();
    assert_eq!(st.screen_apps, 0);
    assert!(!st.overflow_to_dock);
    let mut st = Stage {
        max: 1,
        ..Default::default()
    };
    let running = s(&["a", "b", "c"]);
    st.focus("a", &running);
    st.focus("b", &running);
    let ch = st.focus("c", &running);
    assert_eq!(st.current, s(&["c"]));
    assert!(ch.minimize.is_empty());
}

#[test]
fn an_app_sent_to_the_dock_is_not_pulled_back_into_the_queue() {
    let mut st = Stage {
        max: 1,
        overflow_to_dock: true,
        ..Default::default()
    };
    let running = s(&["a", "b", "c"]);
    st.focus("a", &running);
    st.minimize("a");
    st.focus("b", &running);
    let ch = st.minimize("b");
    assert_eq!(ch.minimize, s(&["a"]));
    // Switching again while "a" sits in the Dock must not re-queue it.
    st.focus("c", &running);
    assert!(!in_strip(&st, "a"));
}

#[test]
fn restoring_a_docked_app_from_the_dock_makes_it_a_normal_app_again() {
    let mut st = Stage {
        max: 1,
        overflow_to_dock: true,
        ..Default::default()
    };
    let running = s(&["a", "b"]);
    st.focus("a", &running);
    st.minimize("a");
    st.focus("b", &running);
    st.minimize("b");
    assert!(st.docked.contains(&"a".to_string()));
    st.focus("a", &running);
    assert_eq!(st.current, s(&["a"]));
    assert!(st.docked.is_empty());
}

// --- technical edges ---

#[test]
fn lowering_the_setting_to_one_parks_every_shared_app_on_the_next_switch() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    st.screen_apps = 1;
    let ch = st.focus("c", &running);
    assert_eq!(st.current, s(&["c"]));
    assert!(ch.park.contains(&"a".to_string()) && ch.park.contains(&"b".to_string()));
}

#[test]
fn raising_the_setting_lets_the_next_app_join_the_current_one() {
    let mut st = Stage::default();
    let running = s(&ALL);
    st.focus("a", &running);
    st.screen_apps = 3;
    let ch = st.focus("b", &running);
    assert_eq!(st.current, s(&["a", "b"]));
    assert!(ch.park.is_empty());
}

#[test]
fn closing_a_shared_app_frees_its_place_for_the_next_one() {
    let mut st = shared(3);
    let running = s(&ALL);
    for a in ["a", "b", "c"] {
        st.focus(a, &running);
    }
    st.prune(&s(&["a", "c", "d"]));
    assert_eq!(st.current, s(&["a", "c"]));
    let ch = st.focus("d", &s(&["a", "c", "d"]));
    assert_eq!(st.current, s(&["a", "c", "d"]));
    assert!(ch.park.is_empty());
}

#[test]
fn closing_a_queued_or_docked_app_forgets_it() {
    let mut st = Stage {
        max: 1,
        overflow_to_dock: true,
        ..Default::default()
    };
    let running = s(&["a", "b"]);
    st.focus("a", &running);
    st.minimize("a");
    st.focus("b", &running);
    st.minimize("b");
    st.prune(&s(&["b"]));
    assert!(st.docked.is_empty());
    assert!(!st.contains("a"));
}

#[test]
fn focusing_the_same_app_twice_changes_nothing_when_apps_are_shared() {
    let mut st = shared(3);
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    let before = st.clone();
    let ch = st.focus("b", &running);
    assert_eq!(st, before);
    assert!(ch.park.is_empty() && ch.show.is_empty());
}

#[test]
fn queue_of_one_slot_with_several_evictions_keeps_a_single_group() {
    let mut st = Stage {
        max: 1,
        screen_apps: 3,
        ..Default::default()
    };
    let running = s(&ALL);
    st.focus("a", &running);
    st.focus("b", &running);
    st.focus("c", &running);
    let ch = st.focus_ex("d", &running, true);
    assert_eq!(st.current, s(&["d"]));
    assert_eq!(st.strip.len(), 1);
    assert!(ch.show.contains(&"d".to_string()));
    for a in &st.strip[0] {
        assert!(ch.park.contains(a));
    }
}

#[test]
fn group_larger_than_the_setting_still_comes_in_whole() {
    let mut st = shared(2);
    let running = s(&["a", "b", "c", "x", "q"]);
    st.focus("x", &running);
    st.add_to_stage("a");
    st.strip.insert(0, s(&["b", "c", "q"]));
    let ch = st.focus("b", &running);
    assert_eq!(st.current, s(&["b", "c", "q"]));
    assert_eq!(ch.show, s(&["b", "c", "q"]));
    assert!(ch.park.contains(&"x".to_string()) && ch.park.contains(&"a".to_string()));
}

// --- slide from the queue into the main screen ---

#[test]
fn slide_in_starts_at_the_queue_card_and_ends_at_the_saved_rect() {
    let card = (1760, 300, 1900, 400);
    let saved = (100, 140, 900, 740);
    let (start, end) = slide_in_rects(card, saved, false, WORK_TOP_BAR);
    assert_eq!(start, card);
    assert_eq!(end, saved);
}

#[test]
fn slide_in_never_ends_above_the_menu_bar() {
    let (_, end) = slide_in_rects(
        (1760, 300, 1900, 400),
        (100, -10, 900, 590),
        false,
        WORK_TOP_BAR,
    );
    assert_eq!(end, (100, 32, 900, 632));
}

#[test]
fn slide_in_of_a_maximized_window_ends_on_the_work_area() {
    let (_, end) = slide_in_rects(
        (1760, 300, 1900, 400),
        (100, 140, 900, 740),
        true,
        WORK_TOP_BAR,
    );
    assert_eq!(end, WORK_TOP_BAR);
}

#[test]
fn slide_in_end_equals_where_unpark_puts_the_window() {
    let saved = (100, 5, 900, 605);
    let (_, end) = slide_in_rects((0, 0, 10, 10), saved, false, WORK_TOP_BAR);
    assert_eq!(end, keep_title_bar_reachable(saved, WORK_TOP_BAR));
}

#[test]
fn slide_in_ten_times_does_not_drift() {
    let mut saved = workspace_to_screen((100, 0, 900, 600), WORK_TOP_BAR, MON);
    let first = saved;
    for _ in 0..10 {
        let (_, end) = slide_in_rects((1760, 300, 1900, 400), saved, false, WORK_TOP_BAR);
        saved = end;
    }
    assert_eq!(saved, first);
}

// --- window position maths ---

#[test]
fn restoring_a_maximized_window_keeps_its_title_bar_below_the_menu_bar() {
    let normal_ws = (100, 0, 900, 600);
    let stored = workspace_to_screen(normal_ws, WORK_TOP_BAR, MON);
    let restored = keep_title_bar_reachable(stored, WORK_TOP_BAR);
    assert!(
        restored.1 >= 32,
        "title bar hidden under menu bar: {restored:?}"
    );
    assert_eq!(restored, (100, 32, 900, 632));
}

#[test]
fn parking_and_restoring_five_times_does_not_drift() {
    let mut ws = (100, 0, 900, 600);
    let first = workspace_to_screen(ws, WORK_TOP_BAR, MON);
    for _ in 0..5 {
        let stored = workspace_to_screen(ws, WORK_TOP_BAR, MON);
        let shown = keep_title_bar_reachable(stored, WORK_TOP_BAR);
        assert_eq!(shown, first);
        ws = screen_to_workspace(shown, WORK_TOP_BAR, MON);
    }
}

#[test]
fn workspace_to_screen_with_a_left_taskbar() {
    let work = (48, 0, 1920, 1080);
    assert_eq!(
        workspace_to_screen((0, 10, 500, 400), work, MON),
        (48, 10, 548, 400)
    );
    assert_eq!(
        screen_to_workspace((48, 10, 548, 400), work, MON),
        (0, 10, 500, 400)
    );
}

#[test]
fn workspace_to_screen_on_a_secondary_monitor_with_negative_coordinates() {
    let mon = (-1920, -200, 0, 880);
    let work = (-1920, -168, 0, 880);
    assert_eq!(
        workspace_to_screen((-1820, -200, -1220, 300), work, mon),
        (-1820, -168, -1220, 332)
    );
}

#[test]
fn window_above_the_top_is_pulled_down() {
    let r = keep_title_bar_reachable((100, -50, 900, 550), WORK_TOP_BAR);
    assert_eq!(r, (100, 32, 900, 632));
}

#[test]
fn window_near_the_bottom_keeps_its_title_bar_on_screen() {
    let r = keep_title_bar_reachable((100, 1070, 900, 1670), WORK_TOP_BAR);
    assert!(r.1 <= 1080 - 48);
    assert_eq!(r.3 - r.1, 600);
}

#[test]
fn window_far_left_or_right_keeps_a_grabbable_part() {
    let l = keep_title_bar_reachable((-1000, 100, -100, 500), WORK_TOP_BAR);
    assert!(l.2 >= 120);
    assert_eq!(l.2 - l.0, 900);
    let r = keep_title_bar_reachable((1900, 100, 2800, 500), WORK_TOP_BAR);
    assert!(r.0 <= 1920 - 120);
    assert_eq!(r.2 - r.0, 900);
}

#[test]
fn snapped_window_with_invisible_border_is_left_alone() {
    let r = (-7, 32, 967, 1087);
    assert_eq!(keep_title_bar_reachable(r, WORK_TOP_BAR), r);
}

#[test]
fn window_tucked_a_few_pixels_under_the_menu_bar_is_left_alone() {
    let r = (100, 25, 900, 625);
    assert_eq!(keep_title_bar_reachable(r, WORK_TOP_BAR), r);
}

#[test]
fn full_size_unmaximized_window_is_left_alone() {
    let r = (-7, 32, 1927, 1087);
    assert_eq!(keep_title_bar_reachable(r, WORK_TOP_BAR), r);
}

#[test]
fn window_spanning_two_monitors_is_not_shrunk() {
    let r = (1500, 100, 2700, 900);
    assert_eq!(keep_title_bar_reachable(r, WORK_TOP_BAR), r);
}

#[test]
fn window_larger_than_the_work_area_is_only_moved_never_shrunk() {
    let r = keep_title_bar_reachable((-100, 0, 2500, 1500), WORK_TOP_BAR);
    assert_eq!(r, (-100, 32, 2500, 1532));
}

#[test]
fn window_on_a_negative_monitor_is_clamped_to_that_monitor() {
    let work = (-1920, -168, 0, 880);
    let r = keep_title_bar_reachable((-1800, -300, -1000, 300), work);
    assert_eq!(r, (-1800, -168, -1000, 432));
}

#[test]
fn stored_offset_round_trips_when_the_window_restores_on_another_monitor() {
    let off = workspace_offset(WORK_TOP_BAR, MON);
    let ws = (2100, 0, 2900, 600);
    let screen = shift(ws, off);
    assert_eq!(unshift(screen, off), ws);
    for _ in 0..5 {
        assert_eq!(shift(unshift(screen, off), off), screen);
    }
}

#[test]
fn tool_windows_use_no_offset() {
    assert_eq!(shift((1, 2, 3, 4), (0, 0)), (1, 2, 3, 4));
}

// --- Win+M / show desktop ---

#[test]
fn win_m_minimizing_everything_parks_nothing() {
    let events = [(1, 0), (2, 20), (3, 35), (4, 60)];
    assert!(minimizes_to_park(&events).is_empty());
}

#[test]
fn single_minimize_still_parks() {
    assert_eq!(minimizes_to_park(&[(7, 0)]), vec![7]);
}

#[test]
fn two_separate_minimizes_both_park() {
    assert_eq!(minimizes_to_park(&[(1, 0), (2, 400)]), vec![1, 2]);
}

#[test]
fn same_window_reported_twice_counts_once() {
    assert_eq!(minimizes_to_park(&[(5, 0), (5, 10)]), vec![5]);
}

// --- maximized apps and secondary monitors ---

#[test]
fn windowed_app_replaces_a_maximized_one_on_the_main_screen() {
    let mut st = shared(2);
    let running = s(&["chrome", "discord"]);
    st.focus_ex("chrome", &running, true);
    let ch = st.focus("discord", &running);
    assert_eq!(st.current, s(&["discord"]));
    assert_eq!(ch.park, s(&["chrome"]));
    assert_eq!(ch.show, s(&["discord"]));
    assert!(in_strip(&st, "chrome"));
}

#[test]
fn windowed_app_still_shares_with_other_windowed_apps() {
    let mut st = shared(2);
    let running = s(&["a", "b", "c"]);
    st.focus("a", &running);
    let ch = st.focus("b", &running);
    assert_eq!(st.current, s(&["a", "b"]));
    assert!(ch.park.is_empty());
}

#[test]
fn unmaximizing_in_place_lets_the_next_app_share_again() {
    let mut st = shared(2);
    let running = s(&["a", "b"]);
    st.focus_ex("a", &running, true);
    st.focus_ex("a", &running, false);
    let ch = st.focus("b", &running);
    assert_eq!(st.current, s(&["a", "b"]));
    assert!(ch.park.is_empty());
}

#[test]
fn restoring_a_maximized_app_in_place_lets_the_next_app_share() {
    let mut st = shared(2);
    let running = s(&["a", "b"]);
    st.set_maximized(&s(&["a"]));
    st.focus("a", &running);
    st.set_maximized(&[]);
    let ch = st.focus("b", &running);
    assert_eq!(st.current, s(&["a", "b"]));
    assert!(ch.park.is_empty());
}

#[test]
fn maximized_state_is_cleared_when_back_to_one_app() {
    let mut st = shared(2);
    let running = s(&["a", "b"]);
    st.focus_ex("a", &running, true);
    assert_eq!(st.maximized, s(&["a"]));
    st.screen_apps = 1;
    st.focus("a", &running);
    assert!(st.maximized.is_empty());
    st.screen_apps = 2;
    st.focus("b", &running);
    assert_eq!(st.current, s(&["a", "b"]));
}

#[test]
fn secondary_monitor_window_uses_the_primary_work_area_offset() {
    // Menu bar only on the primary monitor; the window is on a monitor to its left.
    let primary_offset = workspace_offset(WORK_TOP_BAR, MON);
    let ws = (-1820, 0, -1220, 500);
    assert_eq!(shift(ws, primary_offset), (-1820, 32, -1220, 532));
    // The secondary monitor's own work area has no offset: using it would drift by 32.
    let secondary = (-1920, 0, 0, 1080);
    assert_eq!(workspace_offset(secondary, secondary), (0, 0));
    assert_eq!(unshift(shift(ws, primary_offset), primary_offset), ws);
}

#[test]
fn no_minimizes_parks_nothing() {
    assert!(minimizes_to_park(&[]).is_empty());
}
// ---- swap choreography (task H) ----

use azr_core::winrect::{minimize_slide_start, swap_schedule, swap_total_ms, Flight, Leg};

const BASE: u32 = 340;

fn fl(delay_ms: u32, duration_ms: u32) -> Flight {
    Flight {
        delay_ms,
        duration_ms,
    }
}

#[test]
fn together_swap_moves_both_at_once() {
    let f = swap_schedule(&[Leg::Out, Leg::In], false, BASE);
    assert_eq!(f, vec![fl(0, BASE), fl(0, BASE)]);
    assert_eq!(swap_total_ms(&f), BASE);
}

#[test]
fn sequential_swap_sends_the_leaving_app_out_first() {
    let f = swap_schedule(&[Leg::Out, Leg::In], true, BASE);
    assert_eq!(f[0].delay_ms, 0);
}

#[test]
fn switching_apps_overlaps_the_shrink_and_the_fly_in() {
    // The chosen app starts flying in when the leaving one is halfway shrunk,
    // not after it has landed.
    let f = swap_schedule(&[Leg::Out, Leg::In], true, BASE);
    assert_eq!(f[1].delay_ms, f[0].duration_ms / 2);
    assert!(f[1].delay_ms > 0);
    assert!(f[1].delay_ms < f[0].delay_ms + f[0].duration_ms);
}

#[test]
fn sequential_swap_stays_within_the_time_budget() {
    let f = swap_schedule(&[Leg::Out, Leg::In], true, BASE);
    assert_eq!(swap_total_ms(&f), BASE + BASE / 2);
    assert!(swap_total_ms(&f) > BASE);
}

#[test]
fn sequential_with_only_an_arriving_app_has_no_wait() {
    assert_eq!(swap_schedule(&[Leg::In], true, BASE), vec![fl(0, BASE)]);
}

#[test]
fn sequential_with_only_leaving_apps_has_no_wait() {
    let f = swap_schedule(&[Leg::Out, Leg::Out], true, BASE);
    assert!(f.iter().all(|x| *x == fl(0, BASE)));
}

#[test]
fn sequential_with_several_leaving_apps_sends_them_together_then_brings_in() {
    let f = swap_schedule(&[Leg::Out, Leg::Out, Leg::In], true, BASE);
    assert_eq!(f[0], f[1]);
    assert_eq!(f[2].delay_ms, f[0].duration_ms / 2);
    assert_eq!(swap_total_ms(&f), f[2].delay_ms + f[2].duration_ms);
    assert!(swap_total_ms(&f) as f32 <= BASE as f32 * 1.5 + 1.0);
}

#[test]
fn empty_swap_has_no_flights() {
    assert!(swap_schedule(&[], true, BASE).is_empty());
    assert_eq!(swap_total_ms(&[]), 0);
}

#[test]
fn minimize_to_queue_slides_right_into_the_card() {
    let from = minimize_slide_start((200, 150, 1000, 700), false, (0, 32, 1920, 1040));
    assert_eq!(from, (200, 150, 1000, 700));
}

#[test]
fn minimized_maximized_window_slides_from_the_work_area() {
    let work = (0, 32, 1920, 1040);
    let from = minimize_slide_start((200, 150, 1000, 700), true, work);
    assert_eq!(from, work);
}

// ---- Intent-only Stage: a foreground change alone never reshuffles the queue ----

fn queued_fg() -> Fg {
    Fg {
        managed: true,
        parked: true,
        in_current: false,
        on_screen: false,
        recent_input: false,
    }
}

#[test]
fn foreground_change_not_caused_by_azr_changes_nothing() {
    // Windows hands focus to a queued window with nobody asking for it.
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("chrome", &running);
    let before = st.clone();
    assert_eq!(
        observe_decision(&queued_fg(), false),
        Observed::GiveFocusBack
    );
    assert_eq!(st, before, "deciding must not touch the model");
    // An unmanaged window (own popup, excluded app) never matters.
    let own = Fg {
        managed: false,
        ..queued_fg()
    };
    assert_eq!(observe_decision(&own, true), Observed::Ignore);
}

#[test]
fn minimizing_chrome_never_brings_a_queued_app_on_screen() {
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("chrome", &running);
    st.minimize("chrome");
    let after_minimize = st.clone();
    // Windows gives focus to the next window in Z-order: the parked discord.
    assert_eq!(
        observe_decision(&queued_fg(), false),
        Observed::GiveFocusBack
    );
    assert!(st.current.is_empty());
    assert_eq!(st, after_minimize);
}

#[test]
fn alt_tab_intent_brings_the_app() {
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("chrome", &running);
    // Alt+Tab to the queued discord notes an intent for its window first.
    let intent = Intent {
        hwnd: 42,
        app: Some("discord".into()),
        age_ms: 20,
    };
    assert!(intent_matches(Some(&intent), 42, Some("discord")));
    assert!(
        intent_matches(Some(&intent), 43, Some("discord")),
        "another window of the app"
    );
    assert!(!intent_matches(Some(&intent), 7, Some("chrome")));
    assert!(!intent_matches(None, 42, Some("discord")));
    let old = Intent {
        age_ms: INTENT_TTL_MS + 1,
        ..intent
    };
    assert!(
        !intent_matches(Some(&old), 42, Some("discord")),
        "stale intent"
    );
    assert_eq!(observe_decision(&queued_fg(), true), Observed::Process);
    let ch = st.focus("discord", &running);
    assert_eq!(st.current, s(&["discord"]));
    assert!(ch.show.contains(&"discord".to_string()));
}

#[test]
fn a_new_window_on_screen_counts_as_a_launch() {
    let fresh = Fg {
        managed: true,
        parked: false,
        in_current: false,
        on_screen: true,
        recent_input: false,
    };
    assert_eq!(observe_decision(&fresh, false), Observed::Process);
    let same = Fg {
        in_current: true,
        ..fresh
    };
    assert_eq!(observe_decision(&same, false), Observed::Ignore);
}

#[test]
fn game_exit_with_displaced_parked_windows_reparks_them() {
    // (hwnd, alive, still_parked): 2 was pulled on screen, 3 closed meanwhile.
    let parked = [(1, true, true), (2, true, false), (3, false, false)];
    assert_eq!(reconcile_targets(&parked), vec![2]);
    assert!(reconcile_targets(&[]).is_empty());
    assert!(reconcile_targets(&[(1, true, true)]).is_empty());
}

#[test]
fn startup_with_parked_windows_keeps_them_parked() {
    // Saved by the previous run: (app, alive, still_parked).
    let saved = [
        ("chrome.exe".to_string(), true, true),
        ("gone.exe".to_string(), false, false),
        ("moved.exe".to_string(), true, false),
        (String::new(), true, true),
        ("chrome.exe".to_string(), true, true),
    ];
    assert_eq!(
        adoptable(&saved),
        vec![0, 4],
        "only live, still-parked, named"
    );
    let mut st = Stage::default();
    let rejected = st.adopt(&s(&["chrome.exe", "code.exe"]));
    assert!(rejected.is_empty());
    assert!(
        st.current.is_empty(),
        "adopting never puts anything on screen"
    );
    assert_eq!(st.strip.len(), 2);
    let mut small = Stage {
        max: 1,
        ..Default::default()
    };
    assert_eq!(small.adopt(&s(&["a", "b"])), s(&["b"]));
}

#[test]
fn opening_a_queued_app_from_launchpad_brings_it() {
    // Launchpad/Spotlight/tray note an intent for the app, or bring it directly.
    let intent = Intent {
        hwnd: 9,
        app: Some("discord".into()),
        age_ms: 50,
    };
    assert!(intent_matches(Some(&intent), 11, Some("discord")));
    assert_eq!(observe_decision(&queued_fg(), true), Observed::Process);
    let mut st = Stage::default();
    let running = s(&["chrome", "discord"]);
    st.focus("chrome", &running);
    st.focus("discord", &running);
    assert_eq!(st.current, s(&["discord"]));
}

#[test]
fn closing_claude_never_brings_queued_chrome_even_right_after_a_click() {
    // A fresh click (e.g. on Claude's X, or a toast) is not an explicit Azr action:
    // only queue card, Dock, Alt+Tab, Launchpad/Spotlight or tray opens bring an app.
    let fg = Fg {
        recent_input: true,
        ..queued_fg()
    };
    assert_eq!(observe_decision(&fg, false), Observed::GiveFocusBack);
}

#[test]
fn queued_app_stealing_focus_without_user_input_is_given_back() {
    assert!(!input_is_intent(5_000, None), "old input");
    // Minimize button: the click came BEFORE the minimize event.
    assert!(!input_is_intent(120, Some(60)));
    assert_eq!(
        observe_decision(&queued_fg(), false),
        Observed::GiveFocusBack
    );
}

#[test]
fn startup_keeps_all_windows_of_a_queued_app_parked() {
    let saved = [
        ("chrome.exe".to_string(), true, true),
        ("chrome.exe".to_string(), true, true),
    ];
    assert_eq!(adoptable(&saved), vec![0, 1]);
    let mut st = Stage::default();
    assert!(st.adopt(&s(&["chrome.exe", "chrome.exe"])).is_empty());
    assert_eq!(st.strip.len(), 1, "one card for the app");
}

#[test]
fn the_minimize_button_after_a_dock_reopen_sends_the_window_to_the_strip() {
    use azr_core::stage::{brought_back_since, minimize_is_echo};
    // Chrome, 31/12: down by the Dock, up by the Dock 2 s ago, then the button.
    let (raised, handled) = (Some(2_000), Some(2_900));
    assert!(!minimize_is_echo(
        handled,
        brought_back_since(true, raised, handled)
    ));
    // Opened first, sent down by the Dock after: that minimize stays in the Dock.
    assert!(!brought_back_since(true, Some(2_000), Some(4)));
    // Windows reporting the old minimize late, the window already coming up.
    assert!(!brought_back_since(false, raised, handled));
    // Nobody brought it back: a Win+M burst must not go round forever.
    assert!(!brought_back_since(true, None, handled));
    assert!(!brought_back_since(true, raised, None));
}

#[test]
fn minimizing_again_right_after_bringing_it_back_goes_to_the_queue() {
    use azr_core::stage::minimize_is_echo;
    // Windows repeats one minimize event: ignored for a while...
    assert!(minimize_is_echo(Some(120), false));
    // ...but once the user brought the window back, the next minimize is real,
    // even a second later (it used to be ignored and the window vanished).
    assert!(!minimize_is_echo(Some(900), true));
    assert!(!minimize_is_echo(None, false));
    assert!(!minimize_is_echo(Some(5_000), false), "old entries expire");
}

#[test]
fn a_white_chrome_card_shows_the_dark_card_instead() {
    use azr_core::stage::shot_looks_blank;
    let white = [250u8, 250, 250];
    // Chrome captured while not painting: white page, only the tab strip differs.
    let mut chrome = vec![white; 144];
    for px in chrome.iter_mut().take(12) {
        *px = [222, 228, 236];
    }
    assert!(shot_looks_blank(&chrome));
    // A real window (Explorer list, text lines) is kept.
    let mut explorer = vec![white; 144];
    for (i, px) in explorer.iter_mut().enumerate() {
        if i % 4 == 0 {
            *px = [40, 40, 40];
        }
    }
    assert!(!shot_looks_blank(&explorer));
    assert!(shot_looks_blank(&[]), "no picture at all");
}

#[test]
fn third_dock_click_brings_the_app_back_even_during_the_minimize_animation() {
    // Click 1 sent VS Code down; the 420 ms animation still runs and Windows
    // still reports the window as the one in front. Click 3 must not minimize
    // it again, it must bring it up.
    let raw = dock_click(false, true, false, false);
    assert_eq!(raw, DockClick::MinimizeToDock);
    assert_eq!(dock_click_after_dock_minimize(raw, true), DockClick::Open);
}

#[test]
fn dock_click_after_dock_minimize_restores() {
    let raw = dock_click(false, false, true, false);
    assert_eq!(dock_click_after_dock_minimize(raw, true), DockClick::Open);
    // Nothing changes for a click that has no Dock minimize behind it.
    let front = dock_click(false, true, false, false);
    assert_eq!(
        dock_click_after_dock_minimize(front, false),
        DockClick::MinimizeToDock
    );
    // A queued app and a settling click keep their own answer.
    assert_eq!(
        dock_click_after_dock_minimize(DockClick::BringFromQueue, true),
        DockClick::BringFromQueue
    );
    assert_eq!(
        dock_click_after_dock_minimize(DockClick::Ignore, true),
        DockClick::Ignore
    );
}

#[test]
fn only_the_minimize_click_may_send_the_app_down() {
    assert!(dock_activation_may_minimize(DockClick::MinimizeToDock));
    assert!(!dock_activation_may_minimize(DockClick::Open));
    assert!(!dock_activation_may_minimize(DockClick::BringFromQueue));
}

#[test]
fn maximized_card_is_restored_under_the_flying_picture() {
    // A maximized app needs a few frames to repaint at full size: it is put
    // back while the flying picture still covers the screen, not after it lands.
    let total = 420;
    let at = early_restore_delay_ms(true, total).expect("maximized app returns early");
    assert!(at < total, "before the picture lands");
    assert!(
        at >= total / 2,
        "not before the picture covers most of the screen"
    );
    // A normal window keeps today's timing (back after the landing).
    assert_eq!(early_restore_delay_ms(false, total), None);
}

#[test]
fn a_very_short_flight_still_restores_a_maximized_app_in_its_second_half() {
    assert_eq!(early_restore_delay_ms(true, 100), Some(50));
    assert_eq!(early_restore_delay_ms(true, 0), None);
}

// ---- Dock minimize must not bring up the neighbour app ----

#[test]
fn dock_minimize_does_not_bring_up_the_neighbour_app() {
    use azr_core::stage::{dock_minimize_echo, DOCK_MINIMIZE_QUIET_MS};
    // Windows hands focus to the neighbour right after the Dock minimized the
    // foreground app: that is not the user's choice.
    assert_eq!(DOCK_MINIMIZE_QUIET_MS, 800);
    assert!(dock_minimize_echo(Some(0), false, 5_000));
    assert!(dock_minimize_echo(
        Some(DOCK_MINIMIZE_QUIET_MS - 1),
        false,
        5_000
    ));
    // Later, or with no Dock minimize at all, it is a normal switch.
    assert!(!dock_minimize_echo(
        Some(DOCK_MINIMIZE_QUIET_MS),
        false,
        5_000
    ));
    assert!(!dock_minimize_echo(None, false, 5_000));
    // An Azr action (the user clicked another Dock icon) still counts.
    assert!(!dock_minimize_echo(Some(100), true, 5_000));
}

#[test]
fn a_real_click_on_another_app_right_after_a_dock_minimize_is_honoured() {
    use azr_core::stage::dock_minimize_echo;
    // The user clicked another window 300 ms after the Dock minimize: the last
    // input (50 ms ago) is newer than the minimize, so it is a real switch.
    assert!(!dock_minimize_echo(Some(300), false, 50));
    // The click that pressed the Dock icon came before the minimize: still echo.
    assert!(dock_minimize_echo(Some(300), false, 400));
}

#[test]
fn live_captures_wait_only_briefly_after_a_card_lands() {
    use azr_core::stage::{live_may_start, LIVE_AFTER_FLY_MS};
    assert_eq!(LIVE_AFTER_FLY_MS, 150);
    assert!(!live_may_start(false, Some(149)));
    assert!(live_may_start(false, Some(150)));
}

#[test]
fn pinned_strip_stays_visible_when_an_ordinary_window_covers_it() {
    assert!(strip_wanted(true, true, false, false, false));
    assert!(strip_wanted(true, true, false, true, false));
}

#[test]
fn pinned_strip_hides_under_a_maximized_app_and_comes_back_after() {
    // Claude maximized over the whole screen: the cards must not float on it.
    assert!(!strip_wanted(true, true, true, false, false));
    // Restored to a normal size, or minimized: the strip shows by itself.
    assert!(strip_wanted(true, true, false, false, false));
    assert!(strip_wanted(true, false, false, false, false));
}

#[test]
fn touching_the_screen_edge_still_reaches_the_cards_under_a_maximized_app() {
    assert!(strip_wanted(true, true, true, true, false));
    assert!(!strip_wanted(true, true, true, true, true));
}

#[test]
fn pinned_strip_still_hides_for_fullscreen_and_game() {
    assert!(!strip_wanted(true, false, false, false, true));
    assert!(!strip_wanted(true, true, false, true, true));
}

#[test]
fn auto_hide_strip_hides_when_a_window_covers_it() {
    assert!(!strip_wanted(false, true, false, false, false));
    assert!(strip_wanted(false, false, false, false, false));
}

#[test]
fn auto_hide_strip_peeks_when_hovered() {
    assert!(strip_wanted(false, true, false, true, false));
    assert!(!strip_wanted(false, true, false, true, true));
}

// ---- A queued window that something else brought back on the main screen ----

#[test]
fn clicking_a_queued_window_that_is_back_on_screen_keeps_the_focus_on_it() {
    // Zed, 30/12: put back once, on screen again, still in Stage's record.
    // Each click on it sent the focus to the desktop.
    let parked = still_queued(true, false, false, true);
    assert!(!parked);
    let zed = Fg {
        parked,
        on_screen: true,
        ..queued_fg()
    };
    assert_eq!(observe_decision(&zed, false), Observed::Process);
}

#[test]
fn a_window_off_screen_or_minimized_in_the_queue_is_still_queued() {
    // At its parked spot, with or without a record.
    for put_back in [false, true] {
        assert!(still_queued(true, true, false, put_back));
        assert!(still_queued(false, true, false, put_back));
        // Minimized by Windows while queued: its card stays.
        assert!(still_queued(true, false, true, put_back));
        // Never queued.
        assert!(!still_queued(false, false, false, put_back));
        assert!(!still_queued(false, false, true, put_back));
    }
}

#[test]
fn a_queued_window_a_game_pulled_on_screen_does_not_switch_the_stage() {
    // Not put back yet: that comes next, right after the focus went back.
    let pulled = Fg {
        parked: still_queued(true, false, false, false),
        on_screen: true,
        ..queued_fg()
    };
    assert_eq!(observe_decision(&pulled, false), Observed::GiveFocusBack);
}

#[test]
fn a_window_queued_again_may_be_put_back_again() {
    // Put back once; then the user took it out and queued it anew.
    let mut tried = vec![7, 8];
    queued_anew(&mut tried, 7);
    assert_eq!(
        reconcile_targets_once(&[(7, true, false), (8, true, false)], &tried),
        vec![7]
    );
}

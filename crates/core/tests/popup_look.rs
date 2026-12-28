//! Sound, Wi-Fi, Bluetooth and Control Center popups: one right-edge gap (the
//! widget column's) and one theme-following look.

use azr_core::controls::{popup_x, popup_y, POPUP_EDGE_GAP};
use azr_core::settings::{panel_ink, panel_muted_ink};
use azr_core::widgets::desktop_area;

#[test]
fn the_sound_popup_sits_as_far_from_the_right_edge_as_the_widget_column() {
    let (work_w, width) = (1920, 346);
    let x = popup_x(0, work_w, width, 0, 1.0);
    let widgets = desktop_area((0, 0), (work_w, 1080), 1.0);
    let widget_gap = work_w - (widgets.0 + widgets.2);
    assert_eq!(work_w - (x + width), widget_gap);
    assert_eq!(widget_gap, POPUP_EDGE_GAP as i32);
}

#[test]
fn control_center_measures_the_gap_to_its_visible_panel_not_its_shadow_margin() {
    // The window has an 8 px transparent margin around the visible panel.
    let x = popup_x(0, 1920, 400, 8, 1.0);
    let visible_right = x + 400 - 8;
    assert_eq!(1920 - visible_right, POPUP_EDGE_GAP as i32);
}

#[test]
fn the_gap_scales_with_display_scaling() {
    let x = popup_x(0, 2880, 500, 0, 1.5);
    assert_eq!(2880 - (x + 500), 30);
}

#[test]
fn a_popup_wider_than_the_screen_stays_on_screen() {
    assert_eq!(popup_x(100, 600, 900, 0, 1.0), 100);
}

#[test]
fn on_a_second_monitor_the_gap_is_from_that_monitors_right_edge() {
    let x = popup_x(1920, 3840, 346, 0, 1.0);
    assert_eq!(3840 - (x + 346), 20);
    assert!(x >= 1920);
}

#[test]
fn a_light_theme_popup_gets_dark_text_and_a_dark_one_white_text() {
    assert_eq!(panel_ink(true), [255, 255, 255]);
    let light = panel_ink(false);
    assert!(light.iter().all(|c| *c < 60), "dark text on a light panel");
    assert_eq!(panel_muted_ink(true), [201, 208, 219]);
    assert_eq!(panel_muted_ink(false), [76, 80, 89]);
}

#[test]
fn control_center_opens_right_under_the_menu_bar_not_a_whole_bar_lower() {
    // 2560 x 1440 at 175 %, 52 px bar, 14 px transparent margin around the panel.
    let visible = |work_top| popup_y(52, (work_top, 1440), 1200, 14, 1.75) + 14 - 52;
    assert!(
        (0..=14).contains(&visible(52)),
        "bar taken off the work area"
    );
    assert!(
        (0..=14).contains(&visible(0)),
        "bar floating over the desktop"
    );
}

#[test]
fn a_tall_control_center_stays_on_a_short_or_upper_screen() {
    assert_eq!(popup_y(40, (40, 700), 640, 8, 1.0), 40);
    assert_eq!(popup_y(40, (40, 700), 900, 8, 1.0), 40);
    assert_eq!(popup_y(-870, (-870, 0), 500, 8, 1.0), -870);
}

//! Static fallback pictures on queue cards. The picture is retaken every time
//! a window leaves the screen for the queue, so a card never keeps an old
//! picture, or the picture of a window that has since become its own card.

use azr_core::stage::{shoot_before_park, SHOTS_PER_SWITCH};

#[test]
fn chrome_brought_back_then_sent_away_again_gets_a_fresh_card_picture() {
    // The card already had a picture from an earlier visit to the queue.
    assert!(shoot_before_park(false, 0));
}

#[test]
fn the_chrome_card_left_after_a_window_split_off_shows_the_window_it_holds() {
    // Window B was split off into its own card; window A (still under the app
    // card) is parked on the next switch and must replace B's old picture.
    assert!(shoot_before_park(false, 1));
}

#[test]
fn a_window_that_came_out_blank_before_is_not_shot_again() {
    assert!(!shoot_before_park(true, 0));
}

#[test]
fn no_more_than_two_pictures_per_switch() {
    assert_eq!(SHOTS_PER_SWITCH, 2);
    assert!(!shoot_before_park(false, SHOTS_PER_SWITCH));
    assert!(!shoot_before_park(false, SHOTS_PER_SWITCH + 5));
}

#[test]
fn a_card_whose_window_never_paints_is_not_photographed_without_end() {
    use azr_core::stage::shoot_again;
    assert!(shoot_again(None));
    // It just came out blank.
    assert!(!shoot_again(Some((1, 0))));
    assert!(shoot_again(Some((1, 3_000))));
    // Less and less often, but never given up.
    assert!(!shoot_again(Some((3, 11_000))));
    assert!(shoot_again(Some((3, 12_000))));
    assert!(!shoot_again(Some((500, 59_000))));
    assert!(shoot_again(Some((500, 60_000))));
}

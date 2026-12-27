//! Windows follow their screen when it slides (pure). A fullscreen game that
//! changes the main screen's mode (2560x1440 -> 1600x1200) makes Windows
//! re-lay the screens: a phone screen on the right (spacedesk) slides from
//! x=2560 to x=1600, but the windows on it stay where they were, so they show
//! shifted and cut off. Azr moves them by the same amount, and back again.

pub type Rect = (i32, i32, i32, i32);

/// One screen: its number (`\\.\DISPLAYn`) and its rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub id: u8,
    pub rect: Rect,
}

fn size(r: Rect) -> (i32, i32) {
    (r.2 - r.0, r.3 - r.1)
}

fn overlap(a: Rect, b: Rect) -> i64 {
    let w = (a.2.min(b.2) - a.0.max(b.0)).max(0) as i64;
    let h = (a.3.min(b.3) - a.1.max(b.1)).max(0) as i64;
    w * h
}

/// Screens that kept their size but moved: (where it was, dx, dy).
/// A screen that changed size (the one the game switched) never counts.
pub fn slid(old: &[Screen], new: &[Screen]) -> Vec<(Rect, i32, i32)> {
    old.iter()
        .filter_map(|o| {
            let n = new.iter().find(|n| n.id == o.id)?;
            let (dx, dy) = (n.rect.0 - o.rect.0, n.rect.1 - o.rect.1);
            (size(n.rect) == size(o.rect) && (dx, dy) != (0, 0)).then_some((o.rect, dx, dy))
        })
        .collect()
}

/// Where each window must go so it stays on its screen. A window belongs to
/// the old screen holding most of it; only windows of a screen that slid move.
/// A window covering its whole screen (a game, a fullscreen video) is left to
/// Windows and its app.
pub fn follow(old: &[Screen], new: &[Screen], windows: &[(isize, Rect)]) -> Vec<(isize, Rect)> {
    let moved = slid(old, new);
    if moved.is_empty() {
        return Vec::new();
    }
    windows
        .iter()
        .filter_map(|&(hwnd, r)| {
            let home = old
                .iter()
                .map(|s| (s.rect, overlap(r, s.rect)))
                .filter(|(_, area)| *area > 0)
                .max_by_key(|(_, area)| *area)?
                .0;
            let covers = r.0 <= home.0 && r.1 <= home.1 && r.2 >= home.2 && r.3 >= home.3;
            if covers {
                return None;
            }
            let &(_, dx, dy) = moved.iter().find(|(was, _, _)| *was == home)?;
            Some((hwnd, (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy)))
        })
        .collect()
}

/// Where a window really is for the next follow: a move Azr asked for (async)
/// that has not happened yet (`pending` = (from, to), the window still at
/// `from`) counts as done, or two quick changes (Alt+Tab) would lose one.
pub fn effective(current: Rect, pending: Option<(Rect, Rect)>) -> Rect {
    match pending {
        Some((from, to)) if from == current => to,
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_alt_tab_before_the_first_move_lands_still_ends_in_place() {
        // Into the game: Discord asked to go to 1710, still at 2670.
        let pending = Some((DISCORD, (1710, 748, 3131, 1414)));
        let now = effective(DISCORD, pending);
        // Out again at once: it must come back to where it was, not 3630.
        let moves = follow(
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[LAPTOP, PHONE],
            &[(7, now)],
        );
        assert_eq!(moves, vec![(7, DISCORD)]);
    }

    #[test]
    fn a_move_that_landed_or_a_window_the_user_moved_is_taken_as_it_is() {
        let pending = Some((DISCORD, (1710, 748, 3131, 1414)));
        assert_eq!(
            effective((1710, 748, 3131, 1414), pending),
            (1710, 748, 3131, 1414)
        );
        assert_eq!(
            effective((100, 100, 500, 500), pending),
            (100, 100, 500, 500)
        );
        assert_eq!(effective(DISCORD, None), DISCORD);
    }

    const LAPTOP: Screen = Screen {
        id: 1,
        rect: (0, 0, 2560, 1440),
    };
    const PHONE: Screen = Screen {
        id: 42,
        rect: (2560, 720, 4130, 1440),
    };
    // Delta Force at 1600x1200: Windows slides the phone screen to x=1600.
    const LAPTOP_IN_GAME: Screen = Screen {
        id: 1,
        rect: (0, 0, 1600, 1200),
    };
    const PHONE_IN_GAME: Screen = Screen {
        id: 42,
        rect: (1600, 720, 3170, 1440),
    };
    const DISCORD: Rect = (2670, 748, 4091, 1414);

    #[test]
    fn discord_on_the_right_screen_stays_put_when_a_game_shrinks_the_laptop() {
        let moves = follow(
            &[LAPTOP, PHONE],
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[(7, DISCORD)],
        );
        assert_eq!(moves, vec![(7, (1710, 748, 3131, 1414))]);
    }

    #[test]
    fn leaving_the_game_takes_discord_back_with_its_screen() {
        let in_game = (1710, 748, 3131, 1414);
        let moves = follow(
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[LAPTOP, PHONE],
            &[(7, in_game)],
        );
        assert_eq!(moves, vec![(7, DISCORD)]);
    }

    #[test]
    fn windows_on_the_laptop_are_left_to_the_game() {
        let code = (19, 59, 2254, 1331);
        let moves = follow(
            &[LAPTOP, PHONE],
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[(3, code)],
        );
        assert!(moves.is_empty());
    }

    #[test]
    fn a_game_window_covering_the_phone_screen_is_not_moved() {
        let game = PHONE.rect;
        let moves = follow(
            &[LAPTOP, PHONE],
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[(9, game)],
        );
        assert!(moves.is_empty());
    }

    #[test]
    fn a_screen_on_the_left_does_not_slide_so_nothing_moves() {
        let left = Screen {
            id: 42,
            rect: (-1570, 216, 0, 936),
        };
        let moves = follow(
            &[LAPTOP, left],
            &[LAPTOP_IN_GAME, left],
            &[(7, (-1424, 225, -222, 887))],
        );
        assert!(moves.is_empty());
    }

    #[test]
    fn a_window_across_both_screens_goes_with_the_one_holding_most_of_it() {
        // Mostly on the phone (2500..4000), a little on the laptop.
        let w = (2500, 800, 4000, 1400);
        let moves = follow(
            &[LAPTOP, PHONE],
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[(5, w)],
        );
        assert_eq!(moves, vec![(5, (1540, 800, 3040, 1400))]);
    }

    #[test]
    fn a_phone_screen_that_changed_size_is_not_followed() {
        let bigger = Screen {
            id: 42,
            rect: (1600, 0, 3520, 1080),
        };
        let moves = follow(&[LAPTOP, PHONE], &[LAPTOP_IN_GAME, bigger], &[(7, DISCORD)]);
        assert!(moves.is_empty());
    }

    #[test]
    fn a_phone_screen_that_was_unplugged_moves_nothing() {
        let moves = follow(&[LAPTOP, PHONE], &[LAPTOP], &[(7, DISCORD)]);
        assert!(moves.is_empty());
    }

    #[test]
    fn a_window_off_every_screen_is_left_alone() {
        let parked = (-2382, -1245, 8, -1);
        let moves = follow(
            &[LAPTOP, PHONE],
            &[LAPTOP_IN_GAME, PHONE_IN_GAME],
            &[(4, parked)],
        );
        assert!(moves.is_empty());
    }

    #[test]
    fn nothing_changed_nothing_moves() {
        let moves = follow(&[LAPTOP, PHONE], &[LAPTOP, PHONE], &[(7, DISCORD)]);
        assert!(moves.is_empty());
    }
}

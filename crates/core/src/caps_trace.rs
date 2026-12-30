//! What changed on screen around a Caps Lock press in a game: the screen was
//! reported to get darker there, and only there, so Azr writes down which of
//! the things that can darken it moved.

/// How long and how often to look after the press.
pub const WATCH_MS: u64 = 2500;
pub const EVERY_MS: u64 = 100;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Look {
    /// Panel brightness in percent, when Windows tells it.
    pub brightness: Option<u8>,
    /// Middle of the colour curve games use for their own brightness slider.
    pub gamma: Option<u16>,
    pub screen: (i32, i32),
    /// The window in front: its class.
    pub front: String,
    /// Every visible window: program, class and size.
    pub windows: Vec<String>,
}

/// What `now` has that `before` had not, as one log line; `None` if nothing.
pub fn changes(before: &Look, now: &Look) -> Option<String> {
    let mut out = Vec::new();
    if before.brightness != now.brightness {
        out.push(format!(
            "brightness {:?} -> {:?}",
            before.brightness, now.brightness
        ));
    }
    if before.gamma != now.gamma {
        out.push(format!("gamma {:?} -> {:?}", before.gamma, now.gamma));
    }
    if before.screen != now.screen {
        out.push(format!("screen {:?} -> {:?}", before.screen, now.screen));
    }
    if before.front != now.front {
        out.push(format!("front {} -> {}", before.front, now.front));
    }
    for w in now.windows.iter().filter(|w| !before.windows.contains(w)) {
        out.push(format!("appeared {w}"));
    }
    for w in before.windows.iter().filter(|w| !now.windows.contains(w)) {
        out.push(format!("gone {w}"));
    }
    (!out.is_empty()).then(|| out.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lol() -> Look {
        Look {
            brightness: Some(37),
            gamma: Some(32896),
            screen: (1680, 1050),
            front: "RiotWindowClass".into(),
            windows: vec!["League of Legends.exe RiotWindowClass 1680x1050".into()],
        }
    }

    #[test]
    fn a_press_that_changes_nothing_is_said_to_change_nothing() {
        assert_eq!(changes(&lol(), &lol()), None);
    }

    #[test]
    fn a_pop_up_over_the_game_is_named() {
        let mut now = lol();
        now.windows.push("helper.exe Osd 300x80".into());
        let line = changes(&lol(), &now).unwrap();
        assert_eq!(line, "appeared helper.exe Osd 300x80");
        assert_eq!(changes(&now, &lol()).unwrap(), "gone helper.exe Osd 300x80");
    }

    #[test]
    fn a_darker_panel_and_a_darker_colour_curve_are_told_apart() {
        let mut panel = lol();
        panel.brightness = Some(27);
        assert!(changes(&lol(), &panel).unwrap().starts_with("brightness"));
        let mut curve = lol();
        curve.gamma = Some(20000);
        assert!(changes(&lol(), &curve).unwrap().starts_with("gamma"));
    }

    #[test]
    fn leaving_the_games_own_screen_mode_shows() {
        let mut now = lol();
        now.screen = (2560, 1440);
        now.front.clear();
        let line = changes(&lol(), &now).unwrap();
        assert!(line.contains("screen (1680, 1050) -> (2560, 1440)"));
        assert!(line.contains("front RiotWindowClass -> "));
    }

    #[test]
    fn watching_ends_soon_and_looks_seldom() {
        assert!(WATCH_MS <= 3000 && EVERY_MS >= 100);
    }
}

//! What becomes of the other windows when a match starts: they go down to the
//! Dock, and with the setting on their apps are asked to close.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Stay,
    Fold,
    /// Asked, as with the X button: an app may still say no.
    Close,
}

/// Closing one of these would hurt the match, or is not what the user wants.
const KEPT_OPEN: [&str; 3] = ["chrome.exe", "discord.exe", "explorer.exe"];

/// Shops and launchers that sit in a folder of their own: a game started from
/// one may end with it.
const LAUNCHERS: [&str; 11] = [
    "epicgameslauncher.exe",
    "battle.net.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "eadesktop.exe",
    "ealauncher.exe",
    "galaxyclient.exe",
    "rockstarservice.exe",
    "launcher.exe",
    "xboxpcapp.exe",
    "garena.exe",
];

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once(['\\', '/']).unwrap_or(("", path))
}

/// The game itself, and the client it was started from: that one lives in a
/// folder above the game's (LoL), or is a known launcher.
pub fn part_of_game(path: &str, game: &str) -> bool {
    let (path, game) = (path.to_lowercase(), game.to_lowercase());
    // Stage names one window of an app "path#window".
    let path = path.split(".exe#").next().unwrap_or("");
    let path = match path.ends_with(".exe") {
        true => path.to_string(),
        false => format!("{path}.exe"),
    };
    let (dir, file) = split(&path);
    if crate::gamemode::game_launcher(file)
        || file.starts_with("leagueclient")
        || file.starts_with("riotclient")
        || file == "riot client.exe"
        || LAUNCHERS.contains(&file)
    {
        return true;
    }
    // Not a bare drive: everything on it is above the game.
    dir.len() > 3
        && game
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with(['\\', '/']))
}

/// `beside`: the window is on another monitor than the game.
pub fn at_match_start(path: &str, game: &str, beside: bool, fold: bool, close: bool) -> Fate {
    // Unknown program: it may be the game or its guard.
    if path.is_empty() || path.starts_with('?') || part_of_game(path, game) {
        return Fate::Stay;
    }
    let file = split(path).1.to_lowercase();
    if close && !KEPT_OPEN.contains(&file.as_str()) {
        Fate::Close
    } else if fold && !beside {
        Fate::Fold
    } else {
        Fate::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOL: &str = r"D:\Riot Games\League of Legends\Game\League of Legends.exe";
    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    const DISCORD: &str = r"C:\Users\a\AppData\Local\Discord\app-1.0\Discord.exe";
    const ZALO: &str = r"C:\Users\a\AppData\Local\Programs\Zalo\Zalo.exe";

    #[test]
    fn a_match_starts_and_every_window_goes_down_to_the_dock() {
        for app in [CHROME, DISCORD, ZALO] {
            assert_eq!(at_match_start(app, LOL, false, true, false), Fate::Fold);
        }
    }

    #[test]
    fn with_closing_on_only_chrome_and_discord_stay_open() {
        assert_eq!(at_match_start(ZALO, LOL, false, true, true), Fate::Close);
        assert_eq!(at_match_start(CHROME, LOL, false, true, true), Fate::Fold);
        assert_eq!(at_match_start(DISCORD, LOL, false, true, true), Fate::Fold);
    }

    #[test]
    fn the_game_and_its_client_are_never_touched() {
        for exe in [
            LOL,
            r"d:\riot games\league of legends\LeagueClientUx.exe",
            r"D:\Riot Games\Riot Client\RiotClientServices.exe",
            r"D:\Steam\steamwebhelper.exe",
            r"C:\Program Files\Epic\EpicGamesLauncher.exe",
            r"D:\Riot Games\Riot Client\Riot Client.exe#12345",
            "",
            "?1234",
        ] {
            assert_eq!(at_match_start(exe, LOL, false, true, true), Fate::Stay);
        }
        // The game's path cannot be read: its client is known by name.
        let client = r"E:\LoL\LeagueClientUx.exe";
        assert_eq!(at_match_start(client, "", false, true, true), Fate::Stay);
        // Same start of the name, or only the same drive: not the game's.
        for other in [r"D:\Riot\a.exe", r"D:\a.exe"] {
            assert_eq!(at_match_start(other, LOL, false, true, false), Fate::Fold);
        }
    }

    #[test]
    fn a_film_on_the_second_screen_keeps_playing() {
        assert_eq!(at_match_start(CHROME, LOL, true, true, true), Fate::Stay);
    }

    #[test]
    fn both_rows_off_leaves_every_window_as_before() {
        assert_eq!(at_match_start(ZALO, LOL, false, false, false), Fate::Stay);
    }
}

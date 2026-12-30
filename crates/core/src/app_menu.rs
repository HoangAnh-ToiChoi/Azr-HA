//! What the File, Edit and View menus of the bar offer for the app in front:
//! only commands that app answers to. The bar sends its keys, so a command the
//! app does not know would be a row that does nothing.

pub const CTRL: u16 = 0x11;
const SHIFT: u16 = 0x10;
const INSERT: u16 = 0x2D;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Browser,
    /// Code editors.
    Editor,
    Office,
    Notepad,
    Explorer,
    /// Windows Terminal.
    Terminal,
    /// The classic console: cmd, PowerShell.
    Console,
    /// Web apps in a window of their own that know the zoom keys.
    Web,
    Other,
}

/// By the program's file name; a full path is fine.
pub fn kind(exe: &str) -> Kind {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    match name.as_str() {
        "chrome.exe" | "msedge.exe" | "firefox.exe" | "brave.exe" | "opera.exe" | "vivaldi.exe" => {
            Kind::Browser
        }
        "code.exe" | "cursor.exe" | "zed.exe" | "antigravity.exe" | "sublime_text.exe"
        | "notepad++.exe" => Kind::Editor,
        "winword.exe" | "excel.exe" | "powerpnt.exe" => Kind::Office,
        "notepad.exe" => Kind::Notepad,
        "explorer.exe" => Kind::Explorer,
        "windowsterminal.exe" => Kind::Terminal,
        "cmd.exe" | "powershell.exe" | "pwsh.exe" | "conhost.exe" | "openconsole.exe" => {
            Kind::Console
        }
        "discord.exe" | "claude.exe" | "slack.exe" | "notion.exe" => Kind::Web,
        _ => Kind::Other,
    }
}

/// The keys that run menu command `id` in such an app; `None`: not offered.
pub fn keys(kind: Kind, id: usize) -> Option<&'static [u16]> {
    use Kind::*;
    let shell = matches!(kind, Terminal | Console);
    let documents = matches!(kind, Browser | Editor | Office | Notepad);
    let keys: &'static [u16] = match id {
        300 if documents || kind == Explorer => &[CTRL, b'N' as u16],
        301 if documents => &[CTRL, b'O' as u16],
        302 if documents => &[CTRL, b'S' as u16],
        304 if documents && kind != Editor => &[CTRL, b'P' as u16],
        400 if !shell => &[CTRL, b'Z' as u16],
        401 if !shell => &[CTRL, b'Y' as u16],
        402 if !shell => &[CTRL, b'X' as u16],
        // Ctrl+C would stop the program that runs in there.
        403 if shell => &[CTRL, INSERT],
        403 => &[CTRL, b'C' as u16],
        404 => &[CTRL, b'V' as u16],
        405 if kind == Terminal => &[CTRL, SHIFT, b'A' as u16],
        405 => &[CTRL, b'A' as u16],
        406 if kind == Terminal => &[CTRL, SHIFT, b'F' as u16],
        406 if documents || matches!(kind, Explorer | Console) => &[CTRL, b'F' as u16],
        501 if zooms(kind) => &[CTRL, 0xBB],
        502 if zooms(kind) => &[CTRL, 0xBD],
        // In code editors this goes to the side bar.
        503 if zooms(kind) && kind != Editor => &[CTRL, b'0' as u16],
        _ => return None,
    };
    Some(keys)
}

fn zooms(kind: Kind) -> bool {
    use Kind::*;
    matches!(kind, Browser | Editor | Notepad | Terminal | Web)
}

/// The keys as written at the right of the row.
pub fn label(keys: &[u16]) -> String {
    keys.iter()
        .map(|k| match *k {
            CTRL => "Ctrl".to_string(),
            SHIFT => "Shift".to_string(),
            INSERT => "Ins".to_string(),
            0xBB => "+".to_string(),
            0xBD => "-".to_string(),
            k => char::from_u32(k as u32).unwrap_or('?').to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Drops the commands that are not offered, and the groups this leaves empty.
pub fn offered(groups: &[&[usize]], has: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    groups
        .iter()
        .map(|g| g.iter().copied().filter(|id| has(*id)).collect::<Vec<_>>())
        .filter(|g| !g.is_empty())
        .collect()
}

/// The window the menus act on: the one with the focus, else the one the bar
/// names while it is still on screen. Stage takes the focus away for a moment
/// when apps change places.
pub fn target(focused: Option<isize>, named: isize, named_on_screen: bool) -> Option<isize> {
    focused.or((named != 0 && named_on_screen).then_some(named))
}

/// A menu that just opened because the pointer came over its title.
const JUST_OPENED_MS: u64 = 600;

/// Whether a click on the title of the open menu closes it. With another menu
/// open, the pointer alone opens the next one: the click that follows was meant
/// to open it, not to close it.
pub fn click_closes(opened_by_pointer_ms: Option<u64>) -> bool {
    opened_by_pointer_ms.is_none_or(|ms| ms > JUST_OPENED_MS)
}

/// Whether the full screen row is offered: only when there is a way back. F11
/// leaves it in the apps that know the key, the dots in the others.
pub fn offers_full_screen(own_key: bool, dots: bool) -> bool {
    own_key || dots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_has_no_save_or_print_that_would_do_nothing() {
        let k = kind(r"C:\Users\x\AppData\Local\Discord\app-1\Discord.exe");
        for id in [300, 301, 302, 304, 406] {
            assert_eq!(keys(k, id), None, "{id}");
        }
        assert_eq!(label(keys(k, 501).unwrap()), "Ctrl++");
        assert_eq!(label(keys(k, 403).unwrap()), "Ctrl+C");
    }

    #[test]
    fn copy_in_a_console_does_not_stop_the_program_running_there() {
        for exe in ["cmd.exe", "PowerShell.exe", "WindowsTerminal.exe"] {
            let copy = keys(kind(exe), 403).unwrap();
            assert_ne!(copy, &[CTRL, b'C' as u16], "{exe}");
            assert_eq!(keys(kind(exe), 402), None);
        }
    }

    #[test]
    fn a_browser_and_word_keep_their_file_menu() {
        for exe in ["chrome.exe", "WINWORD.EXE", "notepad.exe"] {
            for id in [300, 301, 302, 304] {
                assert!(keys(kind(exe), id).is_some(), "{exe} {id}");
            }
        }
    }

    #[test]
    fn an_unknown_app_only_gets_the_text_commands_every_text_box_knows() {
        let k = kind("something.exe");
        let known: Vec<usize> = (300..600).filter(|id| keys(k, *id).is_some()).collect();
        assert_eq!(known, [400, 401, 402, 403, 404, 405]);
        assert_eq!(kind(""), Kind::Other);
    }

    #[test]
    fn clicking_edit_while_file_is_open_opens_edit() {
        // The pointer got there first and opened it a moment ago.
        assert!(!click_closes(Some(0)));
        assert!(!click_closes(Some(400)));
        // Opened by a click, or looked at for a while: a click closes it.
        assert!(click_closes(None));
        assert!(click_closes(Some(2_000)));
    }

    #[test]
    fn nobody_is_sent_into_a_full_screen_without_a_way_out() {
        assert!(offers_full_screen(true, false));
        assert!(offers_full_screen(false, true));
        assert!(!offers_full_screen(false, false));
    }

    #[test]
    fn a_group_with_nothing_left_leaves_no_line_behind() {
        let groups: &[&[usize]] = &[&[300, 301], &[302, 303], &[304]];
        assert_eq!(offered(groups, |id| id == 303), vec![vec![303]]);
        assert!(offered(groups, |_| false).is_empty());
    }

    #[test]
    fn the_menu_still_acts_on_the_app_named_in_the_bar_when_the_focus_slipped() {
        assert_eq!(target(Some(7), 9, true), Some(7));
        assert_eq!(target(None, 9, true), Some(9));
        assert_eq!(target(None, 9, false), None, "queued or minimized");
        assert_eq!(target(None, 0, true), None);
    }
}

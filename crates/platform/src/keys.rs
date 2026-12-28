use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY,
};

pub const CTRL: u16 = 0x11;
pub const SHIFT: u16 = 0x10;
pub const ALT: u16 = 0x12;
pub const WIN: u16 = 0x5B;

pub fn input_language() -> String {
    use windows::Win32::Globalization::LCIDToLocaleName;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut locale = [0u16; 85];
    let length = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let lang = GetKeyboardLayout(thread).0 as usize as u16;
        LCIDToLocaleName(u32::from(lang), Some(&mut locale), 0)
    };
    if length < 2 {
        return String::new();
    }
    String::from_utf16_lossy(&locale[..length as usize - 1])
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

pub fn input_utility() -> Option<crate::tray::TrayApp> {
    crate::tray::running_input_app()
}

pub fn input_utility_mode(app: &crate::tray::TrayApp) -> Option<char> {
    crate::tray::accessible_input_mode(app, mode_from_tooltip).or_else(|| {
        crate::tray_state::tooltip(&app.pids)
            .as_deref()
            .and_then(mode_from_tooltip)
    })
}

fn mode_from_tooltip(tip: &str) -> Option<char> {
    let tip = tip.trim().to_lowercase();
    // Explorer can briefly append the updated accessible label to the old
    // label when the tray icon is replaced. Use the last label in that case.
    let tip = tip
        .rsplit_once("evkey - ")
        .map_or(tip.as_str(), |(_, latest)| latest);
    let tip = tip.rfind("click to turn").map_or(tip, |at| &tip[at..]);
    let turns_on = tip.contains("để mở") || tip.contains("turn on") || tip.contains("enable");
    let turns_off = tip.contains("để tắt") || tip.contains("turn off") || tip.contains("disable");
    if turns_on && turns_off {
        return None;
    }
    let vi = tip.contains("tiếng việt") || tip.contains("vietnamese");
    let en = tip.contains("tiếng anh") || tip.contains("english");
    if vi == en {
        return None;
    }
    let describes_target = turns_on
        || turns_off
        || tip.contains("kích để")
        || tip.contains("nhấp để")
        || tip.contains("bấm để")
        || tip.contains("click to")
        || tip.contains("switch to");
    Some(if vi != (describes_target && !turns_off) {
        'V'
    } else {
        'E'
    })
}

#[cfg(test)]
#[test]
fn tooltip_distinguishes_switch_target_from_current_mode() {
    assert_eq!(
        mode_from_tooltip("EVKey - Kích để mở bàn phím Tiếng Việt"),
        Some('E')
    );
    assert_eq!(
        mode_from_tooltip("EVKey - Click to switch to English"),
        Some('V')
    );
    assert_eq!(mode_from_tooltip("UniKey - Vietnamese"), Some('V'));
    assert_eq!(
        mode_from_tooltip("EVKey - Kích để tắt bàn phím Tiếng Việt"),
        Some('V')
    );
    assert_eq!(mode_from_tooltip("EVKey"), None);
    // The two texts of UniKey 4.6's own icon.
    assert_eq!(
        mode_from_tooltip("Click to turn off Vietnamese mode"),
        Some('V')
    );
    assert_eq!(
        mode_from_tooltip("Click to turn on Vietnamese mode"),
        Some('E')
    );
    // Right after a switch Explorer reads out the old label, then the new one.
    let (on, off) = (
        "Click to turn on Vietnamese mode",
        "Click to turn off Vietnamese mode",
    );
    assert_eq!(mode_from_tooltip(&format!("{off} {on}")), Some('E'));
    assert_eq!(mode_from_tooltip(&format!("{on} {off}")), Some('V'));
}

#[cfg(test)]
#[test]
#[ignore = "requires EVKey or UniKey in the interactive Windows session"]
fn live_input_switch_and_restore() {
    use std::{thread::sleep, time::Duration};

    let app = input_utility().expect("EVKey or UniKey must be running");
    let mode = input_utility_mode(&app).expect("Explorer must provide the live tooltip");
    assert!(crate::tray::switch_input_mode(&app));
    let switched = (0..12).find_map(|_| {
        sleep(Duration::from_millis(120));
        input_utility_mode(&app).filter(|&state| state != mode)
    });
    assert_eq!(switched, Some(if mode == 'E' { 'V' } else { 'E' }));
    assert!(crate::tray::switch_input_mode(&app));
    let restored = (0..12).any(|_| {
        sleep(Duration::from_millis(120));
        input_utility_mode(&app) == Some(mode)
    });
    assert!(restored);
    eprintln!("{} {mode} → {} → {mode}", app.name, switched.unwrap());
}
fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn chord(vks: &[u16]) {
    let mut seq: Vec<INPUT> = vks.iter().map(|v| key(*v, false)).collect();
    seq.extend(vks.iter().rev().map(|v| key(*v, true)));
    unsafe {
        SendInput(&seq, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Whether the user holds Shift, Ctrl, Alt or Win: Ctrl+V would mean something else.
pub fn modifier_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    const RIGHT_WIN: u16 = 0x5C;
    [SHIFT, CTRL, ALT, WIN, RIGHT_WIN]
        .iter()
        .any(|&vk| unsafe { GetAsyncKeyState(vk as i32) } < 0)
}

/// Sends Ctrl+V to the current foreground window.
pub fn paste() -> bool {
    let seq = [
        key(CTRL, false),
        key(b'V' as u16, false),
        key(b'V' as u16, true),
        key(CTRL, true),
    ];
    unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) == seq.len() as u32 }
}

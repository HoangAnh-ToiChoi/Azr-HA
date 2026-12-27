//! Joining a Wi-Fi network that asks for a password, inside Azr.

use crate::netlist::Network;

/// How a network is locked, as far as Azr can open it itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lock {
    #[default]
    Open,
    /// One shared password.
    Password(Auth),
    /// Company logins, WEP...: Windows has to ask.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Auth {
    /// Names used in a Windows WLAN profile.
    pub authentication: &'static str,
    pub encryption: &'static str,
}

/// From the `DOT11_AUTH_ALGORITHM` and `DOT11_CIPHER_ALGORITHM` numbers.
pub fn lock(secured: bool, auth: i32, cipher: i32) -> Lock {
    if !secured {
        return Lock::Open;
    }
    let authentication = match auth {
        4 => "WPAPSK",
        7 => "WPA2PSK",
        9 => "WPA3SAE",
        _ => return Lock::Other,
    };
    let encryption = match cipher {
        2 => "TKIP",
        4 => "AES",
        _ => return Lock::Other,
    };
    Lock::Password(Auth {
        authentication,
        encryption,
    })
}

/// What pressing a network in the list does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Nothing,
    Join,
    AskPassword(Auth),
    Windows,
}

pub fn pick(n: &Network, pages_in_azr: bool) -> Pick {
    if n.connected {
        return Pick::Nothing;
    }
    match n.lock {
        _ if n.known() || !n.secured => Pick::Join,
        Lock::Password(auth) if pages_in_azr => Pick::AskPassword(auth),
        _ => Pick::Windows,
    }
}

/// The password being typed. It is wiped when dropped and never printed.
pub struct Password {
    text: String,
    pub visible: bool,
}

const LONGEST: usize = 64;

impl Default for Password {
    fn default() -> Self {
        Password {
            // Never grows, so no half-typed copy is left behind in memory.
            text: String::with_capacity(LONGEST),
            visible: false,
        }
    }
}

impl Password {
    /// False when Wi-Fi passwords cannot hold this character (accents).
    pub fn type_char(&mut self, c: char) -> bool {
        let fits = c == ' ' || c.is_ascii_graphic();
        if fits && self.text.len() < LONGEST {
            self.text.push(c);
        }
        fits
    }

    /// Pastes the first line; false when some of it had to be left out.
    pub fn paste(&mut self, text: &str) -> bool {
        let line = text.lines().next().unwrap_or_default();
        let mut whole = line.len() <= LONGEST - self.text.len();
        for c in line.chars().take(LONGEST) {
            whole &= self.type_char(c);
        }
        whole
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    pub fn clear(&mut self) {
        wipe(std::mem::replace(
            &mut self.text,
            String::with_capacity(LONGEST),
        ));
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// 8 to 63 characters, or the 64 digits of a raw key.
    pub fn can_join(&self) -> bool {
        match self.text.len() {
            8..=63 => true,
            64 => is_raw_key(&self.text),
            _ => false,
        }
    }

    /// What the field shows: dots or the text, only the end when it is long.
    pub fn shown(&self, max: usize) -> String {
        let skip = self.text.len().saturating_sub(max);
        if self.visible {
            // Only ASCII gets in, so any byte is a character.
            let mut end = String::with_capacity(LONGEST + 4);
            end.push_str(&self.text[skip..]);
            end
        } else {
            "\u{2022}".repeat(self.text.len() - skip)
        }
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        self.clear();
    }
}

fn is_raw_key(password: &str) -> bool {
    password.len() == 64 && password.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn wipe(s: String) {
    let mut bytes = s.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// The Windows WLAN profile that joins `ssid`, saved under `name`.
pub fn profile_xml(name: &str, ssid: &str, auth: Auth, password: &str) -> String {
    // One buffer that never grows: no stray copy of the password.
    let safe = |s: &str| {
        let mut out = String::with_capacity(s.len() * 6);
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&apos;"),
                c => out.push(c),
            }
        }
        out
    };
    let hex: String = ssid.bytes().map(|b| format!("{b:02X}")).collect();
    // Routers offering WPA2 and WPA3 under one name.
    let transition = if auth.authentication == "WPA3SAE" {
        "<transitionMode xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v4\">true</transitionMode>"
    } else {
        ""
    };
    let key_type = if is_raw_key(password) {
        "networkKey"
    } else {
        "passPhrase"
    };
    let key = safe(password);
    let xml = format!(
        "<?xml version=\"1.0\"?>\
         <WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
         <name>{}</name>\
         <SSIDConfig><SSID><hex>{hex}</hex><name>{}</name></SSID></SSIDConfig>\
         <connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
         <MSM><security><authEncryption>\
         <authentication>{}</authentication><encryption>{}</encryption>\
         <useOneX>false</useOneX>{transition}</authEncryption>\
         <sharedKey><keyType>{key_type}</keyType><protected>false</protected>\
         <keyMaterial>{}</keyMaterial></sharedKey></security></MSM></WLANProfile>",
        safe(name),
        safe(ssid),
        auth.authentication,
        auth.encryption,
        key,
    );
    wipe(key);
    xml
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Joined,
    WrongPassword,
    Failed,
}

/// From the `WLAN_REASON_CODE` Windows gives when a connection ends.
pub fn outcome(reason: u32) -> Outcome {
    match reason {
        0 => Outcome::Joined,
        // Key exchange: start and success timeouts, and "the key looks wrong".
        294914..=294917 | 294932 => Outcome::WrongPassword,
        _ => Outcome::Failed,
    }
}

/// How far the password page is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Typing,
    Joining,
    Joined,
}

/// What pressing Connect (or Enter) does. It never does nothing in silence
/// while a password is being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Say what is wrong with the password.
    Explain,
    Join,
    /// Already on it, and the button shows so.
    Wait,
}

/// The look of the Connect button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Dim,
    Ready,
    Busy,
    Done,
}

impl Stage {
    pub fn press(self, password: &Password) -> Press {
        match self {
            Stage::Typing if password.can_join() => Press::Join,
            Stage::Typing => Press::Explain,
            Stage::Joining | Stage::Joined => Press::Wait,
        }
    }

    pub fn button(self, password: &Password) -> Button {
        match self {
            Stage::Typing if password.can_join() => Button::Ready,
            Stage::Typing => Button::Dim,
            Stage::Joining => Button::Busy,
            Stage::Joined => Button::Done,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stage::Typing => "Connect",
            Stage::Joining => "Connecting\u{2026}",
            Stage::Joined => "Connected",
        }
    }
}

/// Follows one attempt to connect. A router with several access points can fail
/// on one of them and still let the computer in through the next.
#[derive(Default)]
pub struct Attempt {
    last_failure: Option<u32>,
}

impl Attempt {
    /// One access point refused; the attempt goes on.
    pub fn point_failed(&mut self, reason: u32) {
        self.last_failure = Some(reason).filter(|r| *r != 0);
    }

    /// Windows says the attempt is over.
    pub fn completed(&self, reason: u32) -> Outcome {
        match outcome(reason) {
            Outcome::Failed => self.timed_out(),
            known => known,
        }
    }

    /// Windows never said it was over.
    pub fn timed_out(&self) -> Outcome {
        self.last_failure.map_or(Outcome::Failed, outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WPA2: Auth = Auth {
        authentication: "WPA2PSK",
        encryption: "AES",
    };

    fn net(lock: Lock, profile: Option<&str>) -> Network {
        Network {
            ssid: "Quan ca phe".into(),
            secured: lock != Lock::Open,
            profile: profile.map(Into::into),
            lock,
            ..Default::default()
        }
    }

    fn typed(text: &str) -> Password {
        let mut p = Password::default();
        p.paste(text);
        p
    }

    #[test]
    fn a_new_network_with_a_password_asks_for_it_in_azr() {
        let n = net(Lock::Password(WPA2), None);
        assert_eq!(pick(&n, true), Pick::AskPassword(WPA2));
        assert_eq!(pick(&n, false), Pick::Windows, "option off: as before");
    }

    #[test]
    fn saved_and_open_networks_join_without_asking() {
        assert_eq!(
            pick(&net(Lock::Password(WPA2), Some("x")), true),
            Pick::Join
        );
        assert_eq!(pick(&net(Lock::Other, Some("x")), true), Pick::Join);
        assert_eq!(pick(&net(Lock::Open, None), true), Pick::Join);
    }

    #[test]
    fn a_company_network_still_opens_windows() {
        assert_eq!(pick(&net(Lock::Other, None), true), Pick::Windows);
    }

    #[test]
    fn pressing_the_network_in_use_does_nothing() {
        let mut n = net(Lock::Password(WPA2), Some("x"));
        n.connected = true;
        assert_eq!(pick(&n, true), Pick::Nothing);
    }

    #[test]
    fn home_networks_are_told_from_company_and_old_ones() {
        assert_eq!(lock(true, 7, 4), Lock::Password(WPA2));
        assert!(matches!(lock(true, 9, 4), Lock::Password(a) if a.authentication == "WPA3SAE"));
        assert!(matches!(lock(true, 4, 2), Lock::Password(a) if a.encryption == "TKIP"));
        assert_eq!(lock(true, 6, 4), Lock::Other, "company login");
        assert_eq!(lock(true, 1, 257), Lock::Other, "WEP");
        assert_eq!(lock(false, 1, 0), Lock::Open);
    }

    #[test]
    fn join_wakes_up_only_for_a_possible_password() {
        assert!(!typed("").can_join());
        assert!(!typed("1234567").can_join());
        assert!(typed("12345678").can_join());
        assert!(typed(&"a".repeat(63)).can_join());
        assert!(typed(&"a".repeat(64)).can_join(), "raw key");
        assert!(!typed(&"z".repeat(64)).can_join());
    }

    #[test]
    fn the_password_stays_hidden_until_the_eye_is_pressed() {
        let mut p = typed("matkhau1");
        assert_eq!(p.shown(20), "\u{2022}".repeat(8));
        p.visible = true;
        assert_eq!(p.shown(20), "matkhau1");
        assert_eq!(p.shown(3), "au1", "the end being typed stays in sight");
    }

    #[test]
    fn accents_from_a_vietnamese_keyboard_are_refused() {
        let mut p = typed("abc");
        assert!(!p.type_char('ê'));
        assert!(p.type_char(' ') && p.type_char('~'));
        assert_eq!(p.text(), "abc ~");
        assert!(!p.type_char('\n'));
    }

    #[test]
    fn pasting_takes_the_first_line_and_never_too_much() {
        let mut p = Password::default();
        assert!(p.paste("matkhau1\r\n"));
        assert_eq!(p.text(), "matkhau1");
        assert!(!p.paste(&"x".repeat(500)));
        assert_eq!(p.text().len(), 64);
        p.backspace();
        assert_eq!(p.text().len(), 63);
        p.clear();
        p.backspace();
        assert!(p.is_empty());
    }

    #[test]
    fn odd_names_and_passwords_cannot_break_the_profile() {
        let xml = profile_xml("A&B <2>", "A&B <2>", WPA2, "a<b>&\"'cd");
        assert!(xml.contains("<name>A&amp;B &lt;2&gt;</name>"));
        assert!(xml.contains("<keyMaterial>a&lt;b&gt;&amp;&quot;&apos;cd</keyMaterial>"));
        assert!(xml.contains("<hex>412642203C323E</hex>"));
        assert!(xml.contains("<keyType>passPhrase</keyType>"));
        assert!(!xml.contains("transitionMode"));
        let raw = profile_xml("x", "x", WPA2, &"a".repeat(64));
        assert!(raw.contains("<keyType>networkKey</keyType>"));
    }

    #[test]
    fn a_wpa3_network_also_accepts_its_wpa2_points() {
        let Lock::Password(auth) = lock(true, 9, 4) else {
            panic!()
        };
        assert!(profile_xml("x", "x", auth, "12345678").contains(">true</transitionMode>"));
    }

    #[test]
    fn pressing_connect_too_early_says_why_instead_of_nothing() {
        for text in ["", "1234567", &"z".repeat(64)] {
            assert_eq!(Stage::Typing.press(&typed(text)), Press::Explain);
            assert_eq!(Stage::Typing.button(&typed(text)), Button::Dim);
        }
    }

    #[test]
    fn the_connect_button_shows_every_step() {
        let p = typed("12345678");
        let steps = [Stage::Typing, Stage::Joining, Stage::Joined];
        let shown = steps.map(|s| (s.button(&p), s.label()));
        assert_eq!(
            shown,
            [
                (Button::Ready, "Connect"),
                (Button::Busy, "Connecting\u{2026}"),
                (Button::Done, "Connected"),
            ]
        );
    }

    #[test]
    fn pressing_twice_does_not_connect_twice() {
        let p = typed("12345678");
        assert_eq!(Stage::Typing.press(&p), Press::Join);
        assert_eq!(Stage::Joining.press(&p), Press::Wait);
        assert_eq!(Stage::Joined.press(&p), Press::Wait);
    }

    #[test]
    fn a_house_with_several_access_points_joins_after_one_refuses() {
        let mut a = Attempt::default();
        a.point_failed(294916);
        assert_eq!(a.completed(0), Outcome::Joined);
    }

    #[test]
    fn the_wrong_password_reason_survives_a_vague_ending() {
        let mut a = Attempt::default();
        assert_eq!(a.timed_out(), Outcome::Failed);
        a.point_failed(294932);
        assert_eq!(a.completed(163851), Outcome::WrongPassword);
        assert_eq!(a.timed_out(), Outcome::WrongPassword);
        a.point_failed(0);
        assert_eq!(a.timed_out(), Outcome::Failed, "never joined by a failure");
    }

    #[test]
    fn a_wrong_password_is_told_apart_from_a_lost_network() {
        assert_eq!(outcome(0), Outcome::Joined);
        assert_eq!(outcome(294932), Outcome::WrongPassword);
        assert_eq!(
            outcome(294916),
            Outcome::WrongPassword,
            "key exchange never began"
        );
        assert_eq!(outcome(163851), Outcome::Failed);
    }
}

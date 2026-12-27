//! Red number on a Dock icon: notifications that arrived since the app was
//! last in front, shown only while the app runs (a tray app counts).

use super::items::{key_of, package_family};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub app_id: String,
    pub name: String,
    /// 100 ns since 1601.
    pub created: i64,
}

/// A Dock item as the badge rules see it.
pub struct App<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub has_window: bool,
    /// Application ids of its windows, when they carry one.
    pub ids: &'a [String],
}

impl App<'_> {
    pub fn owns(&self, n: &Notice) -> bool {
        let same = |a: &str| !a.is_empty() && a.eq_ignore_ascii_case(&n.app_id);
        let family = n.app_id.split('!').next().unwrap_or_default();
        same(self.path.rsplit('\\').next().unwrap_or_default())
            || self.ids.iter().any(|i| same(i))
            || package_family(self.path).is_some_and(|f| f.eq_ignore_ascii_case(family))
            || (!n.name.trim().is_empty() && n.name.trim().eq_ignore_ascii_case(self.name.trim()))
    }

    /// `images` holds the lower-case file names of the running programs.
    pub fn runs(&self, images: &HashSet<String>) -> bool {
        let lower = self.path.to_lowercase();
        let image = if lower.starts_with("shell:") {
            format!("{}.exe", self.name.trim().to_lowercase())
        } else {
            lower.rsplit(['\\', '/']).next().unwrap_or("").to_owned()
        };
        self.has_window || images.contains(&image)
    }
}

/// When each app was last in front. Older notifications count as read.
pub struct Read {
    start: i64,
    apps: HashMap<String, i64>,
}

impl Read {
    /// Notifications from before Azr started do not come back as unread.
    pub fn since(start: i64) -> Self {
        Self {
            start,
            apps: HashMap::new(),
        }
    }

    pub fn opened(&mut self, path: &str, now: i64) {
        self.apps.insert(key_of(path), now);
    }

    pub fn unread(&self, app: &App, notices: &[Notice], images: &HashSet<String>) -> usize {
        let n = self.arrived(app, notices);
        if n > 0 && app.runs(images) {
            n
        } else {
            0
        }
    }

    /// Notifications since the app was last in front, running or not.
    pub fn arrived(&self, app: &App, notices: &[Notice]) -> usize {
        let from = self.apps.get(&key_of(app.path)).unwrap_or(&self.start);
        notices
            .iter()
            .filter(|n| n.created > *from && app.owns(n))
            .count()
    }
}

/// Decides which rounds list the notifications again.
#[derive(Default)]
pub struct Rounds {
    seen: Option<u32>,
    blind: u32,
}

/// Rounds between two listings when the change counter cannot be read.
const BLIND_ROUNDS: u32 = 15;

impl Rounds {
    /// `counter` moves whenever Windows stores or removes a notification.
    pub fn must_list(&mut self, counter: Option<u32>) -> bool {
        if counter.is_none() {
            let now = self.blind % BLIND_ROUNDS == 0;
            self.blind += 1;
            return now;
        }
        let moved = self.seen != counter;
        self.seen = counter;
        moved
    }

    /// The listing failed: try again next round.
    pub fn failed(&mut self) {
        *self = Self::default();
    }
}

pub fn label(unread: usize) -> Option<String> {
    match unread {
        0 => None,
        1..=99 => Some(unread.to_string()),
        _ => Some("99+".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZALO: &str = r"C:\Users\Lan\AppData\Local\Programs\Zalo\Zalo.exe";

    fn app<'a>(path: &'a str, name: &'a str, has_window: bool) -> App<'a> {
        App {
            path,
            name,
            has_window,
            ids: &[],
        }
    }

    fn notice(app_id: &str, name: &str, created: i64) -> Notice {
        Notice {
            app_id: app_id.into(),
            name: name.into(),
            created,
        }
    }

    fn images(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn zalo_in_the_tray_shows_its_number_and_a_closed_zalo_shows_none() {
        let read = Read::since(100);
        let n = [
            notice("com.vng.zalo", "Zalo", 150),
            notice("com.vng.zalo", "Zalo", 160),
        ];
        let zalo = app(ZALO, "Zalo", false);
        assert_eq!(read.unread(&zalo, &n, &images(&["zalo.exe"])), 2);
        assert_eq!(read.unread(&zalo, &n, &images(&["chrome.exe"])), 0);
    }

    #[test]
    fn opening_the_app_clears_its_number_until_the_next_message() {
        let mut read = Read::since(100);
        let zalo = app(ZALO, "Zalo", true);
        let mut n = vec![notice("com.vng.zalo", "Zalo", 150)];
        assert_eq!(read.unread(&zalo, &n, &images(&[])), 1);
        read.opened(ZALO, 155);
        assert_eq!(read.unread(&zalo, &n, &images(&[])), 0);
        n.push(notice("com.vng.zalo", "Zalo", 170));
        assert_eq!(read.unread(&zalo, &n, &images(&[])), 1);
    }

    #[test]
    fn restarting_azr_does_not_bring_back_old_notifications() {
        let zalo = app(ZALO, "Zalo", true);
        let old = [notice("com.vng.zalo", "Zalo", 90)];
        assert_eq!(Read::since(100).unread(&zalo, &old, &images(&[])), 0);
    }

    #[test]
    fn a_message_counts_only_for_its_own_app() {
        let docker = app(
            r"C:\Program Files\Docker\Docker Desktop.exe",
            "Docker Desktop",
            true,
        );
        assert!(!docker.owns(&notice("com.vng.zalo", "Zalo", 1)));
        assert!(!docker.owns(&notice("", "", 1)));
        let nameless = app(r"C:\x\y.exe", "", true);
        assert!(!nameless.owns(&notice("a.b", " ", 1)));
    }

    #[test]
    fn store_apps_and_window_ids_are_recognised() {
        let n = notice("5319275A.WhatsApp_cv1g1gvanyjgm!App", "", 1);
        let packaged = r"C:\Program Files\WindowsApps\5319275A.WhatsApp_2.1.0.0_x64__cv1g1gvanyjgm\WhatsApp.exe";
        assert!(app(packaged, "WA", true).owns(&n));
        assert!(app(
            r"shell:AppsFolder\5319275A.WhatsApp_cv1g1gvanyjgm!App",
            "WA",
            true
        )
        .owns(&n));
        let ids = ["com.squirrel.Discord.Discord".to_string()];
        let discord = App {
            path: r"C:\d\Discord.exe",
            name: "D",
            has_window: true,
            ids: &ids,
        };
        assert!(discord.owns(&notice("com.squirrel.discord.discord", "", 1)));
    }

    #[test]
    fn a_quiet_desktop_lists_notifications_once_not_every_round() {
        let mut r = Rounds::default();
        assert!(r.must_list(Some(459)));
        assert!((0..100).all(|_| !r.must_list(Some(459))));
        assert!(r.must_list(Some(460)), "a new message is seen next round");
    }

    #[test]
    fn a_message_is_not_lost_when_one_listing_fails() {
        let mut r = Rounds::default();
        assert!(r.must_list(Some(5)));
        r.failed();
        assert!(r.must_list(Some(5)));
    }

    #[test]
    fn without_the_counter_the_list_is_read_only_now_and_then() {
        let mut r = Rounds::default();
        let listed = (0..30).filter(|_| r.must_list(None)).count();
        assert_eq!(listed, 2);
    }

    #[test]
    fn long_counts_stay_short_and_zero_shows_nothing() {
        assert_eq!(label(0), None);
        assert_eq!(label(7).as_deref(), Some("7"));
        assert_eq!(label(250).as_deref(), Some("99+"));
    }
}

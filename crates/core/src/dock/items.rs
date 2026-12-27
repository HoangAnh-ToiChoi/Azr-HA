#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Win {
    pub hwnd: isize,
    /// The app the window counts as: Steam for a steamwebhelper window.
    pub path: String,
    /// The exe that really owns the window; empty when nobody asked.
    pub exe: String,
    pub title: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub name: String,
    pub path: String,
    pub pinned: bool,
    /// The pinned exe, when the running app counts as another one: Docker is
    /// pinned as `Docker Desktop.exe` and runs as `com.docker.backend.exe`.
    pub pin_path: Option<String>,
    pub hwnds: Vec<isize>,
}

impl Item {
    /// What to start: the pinned exe, never the background one behind it.
    pub fn launch_path(&self) -> &str {
        self.pin_path.as_deref().unwrap_or(&self.path)
    }

    /// The pin at `path` is the one this icon stands for.
    pub fn is_pin(&self, path: &str) -> bool {
        key_of(path) == key_of(self.launch_path()) || key_of(path) == self.key
    }

    pub fn running(&self) -> bool {
        !self.hwnds.is_empty()
    }
}

/// What the Dock draws for an item: (key, pinned, running dot, icon path).
pub type Drawn = (String, bool, bool, String);

/// The Dock is rebuilt only when this changes. A second window of an app
/// changes nothing on screen: there is one dot, however many windows.
pub fn drawn(items: &[Item]) -> Vec<Drawn> {
    items
        .iter()
        .map(|i| (i.key.clone(), i.pinned, i.running(), i.path.clone()))
        .collect()
}

pub fn key_of(path: &str) -> String {
    path.replace('/', "\\")
        .to_lowercase()
        .split('\\')
        .map(stable_segment)
        .collect::<Vec<_>>()
        .join("\\")
}

/// The key without the version of an app that updates itself into a new folder
/// named after its own: `Zalo\Zalo-26.12.20`. Two versions kept side by side
/// look the same, so this is only a hint: see `followed_pin`.
fn any_version(path: &str) -> String {
    let key = key_of(path);
    let mut parent = "";
    let mut out = Vec::new();
    for seg in key.split('\\') {
        let version = seg
            .strip_prefix(parent)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(is_version);
        out.push(if version && !parent.is_empty() {
            format!("{parent}-*")
        } else {
            seg.to_string()
        });
        parent = seg;
    }
    out.join("\\")
}

/// The app opened from `now` is the one started from `old`, updated or not.
pub fn same_app(old: &str, now: &str) -> bool {
    any_version(old) == any_version(now)
}

/// The pin that an app running from `path` updated away from. `None` when a
/// pin has that very path, or when several pins could be meant.
pub fn followed_pin(pins: &[Pin], path: &str) -> Option<usize> {
    let mut same = (0..pins.len()).filter(|i| same_app(&pins[*i].path, path));
    let only = same.next().filter(|_| same.next().is_none())?;
    (key_of(&pins[only].path) != key_of(path)).then_some(only)
}

/// The one window an updated pin now belongs to.
fn updated_alias<'a>(at: usize, pins: &[Pin], wins: &'a [Win]) -> Option<&'a Win> {
    let mut same = wins.iter().filter(|w| same_app(&pins[at].path, &w.path));
    let first = same.next()?;
    let one_version = same.all(|w| key_of(&w.path) == key_of(&first.path));
    (one_version && followed_pin(pins, &first.path) == Some(at)).then_some(first)
}

fn is_version(s: &str) -> bool {
    s.contains('.') && s.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn package_parts(seg: &str) -> Option<(&str, &str, &str)> {
    let parts: Vec<&str> = seg.split('_').collect();
    if parts.len() == 5 && is_version(parts[1]) && !parts[0].is_empty() && !parts[4].is_empty() {
        Some((parts[0], parts[3], parts[4]))
    } else {
        None
    }
}

fn stable_segment(seg: &str) -> String {
    if let Some(v) = seg.strip_prefix("app-") {
        if is_version(v) || v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() {
            return "app-*".to_string();
        }
    }
    match package_parts(seg) {
        Some((name, resource, publisher)) => format!("{name}__{resource}__{publisher}"),
        None => seg.to_string(),
    }
}

pub fn package_family(path: &str) -> Option<String> {
    let p = path.replace('/', "\\");
    let lower = p.to_lowercase();
    let at = lower.find("\\windowsapps\\")? + "\\windowsapps\\".len();
    let seg = p[at..].split('\\').next()?;
    let (name, _, publisher) = package_parts(seg)?;
    Some(format!("{name}_{publisher}"))
}

fn display_name(w: &Win) -> String {
    if !w.name.trim().is_empty() {
        return w.name.trim().to_string();
    }
    if w.path.to_lowercase().starts_with("shell:") {
        let t = w.title.split(" - ").next().unwrap_or(&w.title).trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    name_from_path(&w.path)
}

/// A pinned classic executable can later be exposed by Windows through its
/// AppsFolder identity. Reuse that identity only if it maps to one distinct
/// shell app.
fn shell_alias<'a>(pin: &Pin, wins: &'a [Win]) -> Option<&'a Win> {
    let mut found: Option<&Win> = None;
    for win in wins.iter().filter(|win| {
        win.path
            .to_ascii_lowercase()
            .starts_with(r"shell:appsfolder\")
            && display_name(win)
                .trim()
                .eq_ignore_ascii_case(pin.name.trim())
    }) {
        if found.is_some_and(|prev| key_of(&prev.path) != key_of(&win.path)) {
            return None;
        }
        found = Some(win);
    }
    found
}

/// A window of the pinned exe that counts as the exe behind it, unless that
/// one is pinned too or several pins share it.
fn brain_alias<'a>(pin: &Pin, pins: &[Pin], wins: &'a [Win]) -> Option<&'a Win> {
    let owns = |p: &Pin, w: &Win| !w.exe.is_empty() && key_of(&w.exe) == key_of(&p.path);
    let found = wins.iter().find(|w| owns(pin, w))?;
    let brain = key_of(&found.path);
    let pinned = pins.iter().any(|p| key_of(&p.path) == brain);
    let of_brain = |w: &&Win| key_of(&w.path) == brain;
    let sharing = pins
        .iter()
        .filter(|p| wins.iter().filter(of_brain).any(|w| owns(p, w)))
        .count();
    (!pinned && sharing == 1).then_some(found)
}

pub fn name_from_path(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    for suffix in [".Root", ".Desktop", ".App", ".Win32", ".x64"] {
        if let Some(base) = stem.strip_suffix(suffix) {
            if !base.is_empty() {
                return base.to_string();
            }
        }
    }
    stem.to_string()
}

pub fn merge(
    pins: &[Pin],
    wins: &[Win],
    recent: &dyn Fn(isize) -> i64,
    seen: &mut Vec<String>,
) -> Vec<Item> {
    let mut pinned_keys = std::collections::HashSet::new();
    let mut items: Vec<Item> = pins
        .iter()
        .enumerate()
        .map(|(at, p)| {
            let brain = brain_alias(p, pins, wins);
            let path = brain
                .or_else(|| shell_alias(p, wins))
                .or_else(|| updated_alias(at, pins, wins))
                .map(|win| win.path.clone())
                .unwrap_or_else(|| p.path.clone());
            Item {
                key: key_of(&path),
                name: p.name.clone(),
                path,
                pinned: true,
                pin_path: brain.map(|_| p.path.clone()),
                hwnds: vec![],
            }
        })
        .filter(|i| pinned_keys.insert(i.key.clone()))
        .collect();

    let mut extra: Vec<Item> = Vec::new();
    for w in wins {
        let key = key_of(&w.path);
        let slot = items
            .iter_mut()
            .chain(extra.iter_mut())
            .find(|i| i.key == key);
        match slot {
            Some(i) => {
                if i.hwnds.is_empty() && !w.path.is_empty() {
                    i.path = w.path.clone();
                }
                i.hwnds.push(w.hwnd);
            }
            None => extra.push(Item {
                key,
                name: display_name(w),
                path: w.path.clone(),
                pinned: false,
                pin_path: None,
                hwnds: vec![w.hwnd],
            }),
        }
    }

    seen.retain(|k| extra.iter().any(|i| &i.key == k));
    for i in &extra {
        if !seen.contains(&i.key) {
            seen.push(i.key.clone());
        }
    }
    extra.sort_by_key(|i| seen.iter().position(|k| k == &i.key).unwrap_or(usize::MAX));
    items.extend(extra);

    for i in &mut items {
        i.hwnds.sort_by_key(|h| std::cmp::Reverse(recent(*h)));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with(hwnds: Vec<isize>) -> Vec<Item> {
        vec![Item {
            key: "zalo.exe".into(),
            name: "Zalo".into(),
            path: "zalo.exe".into(),
            pinned: true,
            pin_path: None,
            hwnds,
        }]
    }

    #[test]
    fn a_second_window_of_an_app_does_not_rebuild_the_dock() {
        assert_eq!(drawn(&app_with(vec![1])), drawn(&app_with(vec![1, 2])));
    }

    #[test]
    fn opening_or_closing_an_app_updates_its_dot() {
        assert_ne!(drawn(&app_with(vec![])), drawn(&app_with(vec![1])));
    }

    fn pin(p: &str) -> Pin {
        Pin {
            path: p.into(),
            name: name_from_path(p),
        }
    }
    fn win(h: isize, p: &str) -> Win {
        Win {
            hwnd: h,
            path: p.into(),
            exe: p.into(),
            title: String::new(),
            name: String::new(),
        }
    }

    #[test]
    fn pins_come_first_in_pin_order_even_when_not_running() {
        let mut seen = vec![];
        let items = merge(
            &[pin("C:\\a.exe"), pin("C:\\b.exe")],
            &[],
            &|_| 0,
            &mut seen,
        );
        assert_eq!(
            items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert!(items.iter().all(|i| i.pinned && !i.running()));
    }

    #[test]
    fn running_pinned_app_gets_its_windows_and_stays_in_place() {
        let mut seen = vec![];
        let items = merge(
            &[pin("C:\\a.exe"), pin("C:\\b.exe")],
            &[win(5, "c:\\B.EXE")],
            &|_| 0,
            &mut seen,
        );
        assert!(!items[0].running());
        assert_eq!(items[1].hwnds, vec![5]);
    }

    #[test]
    fn updated_store_app_still_matches_its_old_pin() {
        let old = "C:\\Program Files\\WindowsApps\\Claude_5.11492.2.0_x64__pzs8sxrjxfjjc\\app\\claude.exe";
        let new = "C:\\Program Files\\WindowsApps\\Claude_5.11492.5.0_x64__pzs8sxrjxfjjc\\app\\claude.exe";
        assert_eq!(key_of(old), key_of(new));
        let mut seen = vec![];
        let items = merge(&[pin(old)], &[win(7, new)], &|_| 0, &mut seen);
        assert_eq!(items.len(), 1);
        assert!(items[0].pinned && items[0].running());
        assert_eq!(items[0].path, new);
        assert_eq!(package_family(old).as_deref(), Some("Claude_pzs8sxrjxfjjc"));
        assert_eq!(package_family("C:\\Windows\\notepad.exe"), None);
    }

    #[test]
    fn squirrel_versioned_folder_is_ignored_in_key() {
        assert_eq!(
            key_of("C:\\Users\\u\\AppData\\Local\\Discord\\app-1.0.9001\\Discord.exe"),
            key_of("C:\\Users\\u\\AppData\\Local\\Discord\\app-1.0.9002\\Discord.exe")
        );
        assert_ne!(
            key_of("C:\\a\\app-data\\x.exe"),
            key_of("C:\\a\\app-1.0\\x.exe")
        );
    }

    #[test]
    fn a_pinned_zalo_that_updated_itself_opens_on_its_own_icon() {
        let old = "C:\\Users\\u\\AppData\\Local\\Programs\\Zalo\\Zalo-26.12.10\\Zalo.exe";
        let new = "C:\\Users\\u\\AppData\\Local\\Programs\\Zalo\\Zalo-26.12.20\\Zalo.exe";
        let items = merge(&[pin(old)], &[win(7, new)], &|_| 0, &mut vec![]);
        assert_eq!(items.len(), 1);
        assert!(items[0].pinned && items[0].running());
        assert_eq!(items[0].path, new);
    }

    #[test]
    fn two_versions_installed_side_by_side_keep_their_own_icons() {
        let a = "D:\\Blender\\blender-3.6\\blender.exe";
        let b = "D:\\Blender\\blender-4.2\\blender.exe";
        let items = merge(&[pin(a), pin(b)], &[win(7, b)], &|_| 0, &mut vec![]);
        assert_eq!(items.len(), 2);
        assert!(!items[0].running() && items[1].running());
        let items = merge(&[pin(a)], &[win(6, a), win(7, b)], &|_| 0, &mut vec![]);
        assert_eq!(items.len(), 2);
        assert_eq!((&items[0].hwnds, items[0].path.as_str()), (&vec![6], a));
    }

    const DOCKER: &str = "C:\\Program Files\\Docker\\Docker\\frontend\\Docker Desktop.exe";
    const BACKEND: &str = "C:\\Program Files\\Docker\\Docker\\resources\\com.docker.backend.exe";

    fn behind(hwnd: isize, exe: &str, brain: &str) -> Win {
        Win {
            exe: exe.into(),
            ..win(hwnd, brain)
        }
    }

    #[test]
    fn docker_opened_from_its_pin_stays_on_the_pinned_icon() {
        let items = merge(
            &[pin("C:\\a.exe"), pin(DOCKER)],
            &[behind(7, DOCKER, BACKEND), behind(8, BACKEND, BACKEND)],
            &|_| 0,
            &mut vec![],
        );
        assert_eq!(items.len(), 2);
        assert!(items[1].pinned && items[1].name == "Docker Desktop");
        assert_eq!(items[1].hwnds, vec![7, 8]);
        // Stage and force quit know the running app by its background exe...
        assert_eq!(items[1].path, BACKEND);
        // ...but opening it or taking it off the Dock means the pinned one.
        assert_eq!(items[1].launch_path(), DOCKER);
        assert!(items[1].is_pin(DOCKER) && !items[0].is_pin(DOCKER));
    }

    #[test]
    fn a_closed_docker_still_opens_through_its_pinned_exe() {
        let items = merge(&[pin(DOCKER)], &[], &|_| 0, &mut vec![]);
        assert_eq!(
            (items[0].path.as_str(), items[0].launch_path()),
            (DOCKER, DOCKER)
        );
    }

    #[test]
    fn two_pins_behind_one_background_exe_are_both_kept() {
        let (a, b, brain) = ("C:\\S\\x\\a.exe", "C:\\S\\x\\b.exe", "C:\\S\\s.exe");
        let wins = [behind(1, a, brain), behind(2, b, brain)];
        let items = merge(&[pin(a), pin(b)], &wins, &|_| 0, &mut vec![]);
        assert_eq!(items.iter().filter(|i| i.pinned).count(), 2);
        let items = merge(&[pin(a), pin(brain)], &wins, &|_| 0, &mut vec![]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].hwnds, vec![1, 2]);
    }

    #[test]
    fn unpinned_apps_keep_first_seen_order_across_calls() {
        let mut seen = vec![];
        merge(&[], &[win(1, "C:\\x.exe")], &|_| 0, &mut seen);
        let items = merge(
            &[],
            &[win(2, "C:\\y.exe"), win(1, "C:\\x.exe")],
            &|_| 0,
            &mut seen,
        );
        assert_eq!(items[0].name, "x");
        assert_eq!(items[1].name, "y");
    }

    #[test]
    fn closed_apps_are_forgotten_so_they_reappear_last() {
        let mut seen = vec![];
        merge(
            &[],
            &[win(1, "C:\\x.exe"), win(2, "C:\\y.exe")],
            &|_| 0,
            &mut seen,
        );
        merge(&[], &[win(2, "C:\\y.exe")], &|_| 0, &mut seen);
        let items = merge(
            &[],
            &[win(2, "C:\\y.exe"), win(1, "C:\\x.exe")],
            &|_| 0,
            &mut seen,
        );
        assert_eq!(items[0].name, "y");
        assert_eq!(items[1].name, "x");
    }

    #[test]
    fn windows_of_one_app_are_grouped_and_sorted_by_recent_focus() {
        let mut seen = vec![];
        let recent = |h: isize| match h {
            10 => 100,
            11 => 300,
            12 => 200,
            _ => 0,
        };
        let items = merge(
            &[],
            &[
                win(10, "C:\\x.exe"),
                win(11, "C:\\x.exe"),
                win(12, "C:\\x.exe"),
            ],
            &recent,
            &mut seen,
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].hwnds, vec![11, 12, 10]);
    }

    #[test]
    fn store_apps_are_named_from_their_window_title() {
        let mut seen = vec![];
        let w = Win {
            hwnd: 1,
            path: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            exe: String::new(),
            title: "Calculator - Standard".into(),
            name: String::new(),
        };
        let items = merge(&[], &[w], &|_| 0, &mut seen);
        assert_eq!(items[0].name, "Calculator");
    }

    #[test]
    fn friendly_name_from_metadata_wins_over_file_stem() {
        let mut seen = vec![];
        let w = Win {
            hwnd: 1,
            path: "C:\\Office\\WINWORD.EXE".into(),
            exe: String::new(),
            title: "Doc1 - Word".into(),
            name: "Microsoft Word".into(),
        };
        let items = merge(&[], &[w], &|_| 0, &mut seen);
        assert_eq!(items[0].name, "Microsoft Word");
    }

    #[test]
    fn names_come_from_file_stem() {
        assert_eq!(
            name_from_path("C:\\Program Files\\App\\my.app.exe"),
            "my.app"
        );
        assert_eq!(name_from_path("noext"), "noext");
    }
}

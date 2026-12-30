//! Pick what the Dock should actually launch for an app (pure).
//!
//! A Dock item carries the EXE path of a running process. Some of those EXEs
//! cannot be started directly (game exes launched by a launcher, versioned
//! Squirrel folders, Store apps), so we propose an ordered list of candidates.

/// One installed app (Start Menu entry). `target` is the shortcut's resolved
/// EXE path when known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub path: String,
    pub target: Option<String>,
    /// Shown in the Start menu. Auto-discovered exes (e.g. a CLI) are not.
    pub listed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidate {
    /// Open this file / `shell:AppsFolder\...` entry.
    Open(String),
    /// Run `file` with `params`.
    Run { file: String, params: String },
}

/// Lowercase, drop "(TM)"/"(R)", a trailing "client", and collapse spaces/punctuation.
pub fn name_key(name: &str) -> String {
    let lower = name.to_lowercase().replace("(tm)", " ").replace("(r)", " ");
    let cleaned: String = lower
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.len() > 1 && words.last() == Some(&"client") {
        words.pop();
    }
    words.join(" ")
}

fn norm(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn components(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|c| !c.is_empty()).collect()
}

fn file_stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// For `...\Name\app-1.2.3\Exe.exe` returns (`...\Name\Update.exe`, `Exe.exe`).
fn squirrel(path: &str) -> Option<(String, String)> {
    let parts = components(path);
    let n = parts.len();
    if n < 3 {
        return None;
    }
    let version = parts[n - 2].to_lowercase();
    let version = version.strip_prefix("app-")?;
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let cut = path.len() - parts[n - 1].len() - parts[n - 2].len() - 2;
    Some((format!("{}\\Update.exe", &path[..cut]), parts[n - 1].into()))
}

const GENERIC: &[&str] = &[
    "program files",
    "program files x86",
    "programs",
    "common files",
    "appdata",
    "local",
    "roaming",
    "users",
    "bin",
    "app",
    "application",
    "games",
    "windows",
    "microsoft",
    "google",
    "steam",
    "steamapps",
    "common",
];

/// Names of the exe's own folder and its parent, minus generic ones.
fn folder_keys(path: &str, user: &str) -> Vec<String> {
    let parts = components(path);
    let n = parts.len();
    let user = name_key(user);
    parts[..n.saturating_sub(1)]
        .iter()
        .rev()
        .take(2)
        .map(|d| name_key(d))
        .filter(|k| !k.is_empty() && k != &user && !GENERIC.contains(&k.as_str()))
        .collect()
}

/// Cheap pre-filter: could this installed app's name matter for the item?
/// Lets the caller resolve shortcut targets only for plausible entries.
pub fn may_match(path: &str, name: &str, user: &str, app_name: &str) -> bool {
    let key = name_key(app_name);
    same_app(app_name, name)
        || installed_under(path, app_name)
        || key == name_key(name)
        || key == name_key(file_stem(path))
        || folder_keys(path, user).contains(&key)
}

/// Fallbacks after the raw exe was rejected, best first.
pub fn fallbacks(path: &str, name: &str, installed: &[Installed], user: &str) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut push = |c: Candidate| {
        if !out.contains(&c) {
            out.push(c);
        }
    };
    // (a) shortcut whose target is this exe AND whose name is the item's name
    let exact = norm(path);
    let own = [name_key(name), name_key(file_stem(path))];
    for app in installed {
        let same_target = app.target.as_deref().is_some_and(|t| norm(t) == exact);
        if same_target && own.contains(&name_key(&app.name)) {
            push(Candidate::Open(app.path.clone()));
        }
    }
    // (b) name match: item name or the exe's own/parent folder name
    let mut keys = folder_keys(path, user);
    keys.push(name_key(name));
    for app in installed.iter().filter(|a| a.listed) {
        if keys.contains(&name_key(&app.name)) {
            push(Candidate::Open(app.path.clone()));
        }
    }
    // (c) Squirrel: parent folder's Update.exe --processStart
    if let Some((update, exe)) = squirrel(path) {
        push(Candidate::Run {
            file: update,
            params: format!("--processStart \"{exe}\""),
        });
    }
    out
}

/// Every candidate in order: the raw exe first (today's behaviour), then fallbacks.
pub fn candidates(path: &str, name: &str, installed: &[Installed], user: &str) -> Vec<Candidate> {
    let mut out = vec![Candidate::Open(path.to_string())];
    out.extend(fallbacks(path, name, installed, user));
    out
}

fn tight(name: &str) -> String {
    name_key(name).replace(' ', "")
}

/// "DeltaForce" and "Delta Force" are the same app.
fn same_app(a: &str, b: &str) -> bool {
    let a = tight(a);
    !a.is_empty() && a == tight(b)
}

/// The exe lives under a folder named like the app (`D:\Delta Force\...`).
fn installed_under(path: &str, app_name: &str) -> bool {
    let key = tight(app_name);
    let parts = components(path);
    !key.is_empty()
        && !GENERIC.contains(&name_key(app_name).as_str())
        && parts[..parts.len().saturating_sub(1)]
            .iter()
            .any(|d| tight(d) == key)
}

/// What the Dock tries, in order. A Start-menu shortcut that is clearly this
/// app (its target is this exe, or it carries the item's own name) goes first:
/// it keeps the shortcut's "Run as administrator" flag and arguments, and for a
/// game whose exe is started by a launcher it opens the launcher. The raw exe
/// and the other fallbacks follow.
/// Apps that keep running windowless in the background (started with
/// Windows) and only show their window through their own link: launching the
/// exe or Start shortcut again shows nothing.
fn app_link(path: &str) -> Option<&'static str> {
    is_docker_desktop(path).then_some("docker-desktop://dashboard/open")
}

fn is_docker_desktop(path: &str) -> bool {
    norm(path).contains(r"\docker\docker\")
        && file_stem(path).eq_ignore_ascii_case("Docker Desktop")
}

/// The background process an app's own link talks to. The link only works
/// while it runs: otherwise it quits silently, though Windows reports the
/// launch as accepted.
pub fn app_link_service(path: &str) -> Option<&'static str> {
    is_docker_desktop(path).then_some("com.docker.backend.exe")
}

/// `link_ready`: the [`app_link_service`] of `path` is running.
pub fn launch_order(
    path: &str,
    name: &str,
    installed: &[Installed],
    user: &str,
    link_ready: bool,
) -> Vec<Candidate> {
    let exact = norm(path);
    let mut out: Vec<Candidate> = installed
        .iter()
        .filter(|app| app.listed)
        .filter(|app| {
            app.target.as_deref().is_some_and(|t| norm(t) == exact)
                || same_app(&app.name, name)
                || installed_under(path, &app.name)
        })
        .map(|app| Candidate::Open(app.path.clone()))
        .collect();
    out.dedup();
    if let Some(link) = app_link(path).filter(|_| link_ready) {
        out.insert(0, Candidate::Open(link.to_string()));
    }
    for c in candidates(path, name, installed, user) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Who starts the app. Windows files a new process under the one that started
/// it, so Task Manager counts a game opened by Azr as Azr's own memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opener {
    /// Explorer starts it: the app gets its own group in Task Manager.
    Explorer,
    /// Azr starts it and learns at once if Windows refuses.
    Azr,
}

/// Explorer shows its own error box and never reports a refusal, so it only
/// gets targets that should open; the rest keep Azr's fallback chain.
pub fn opener(file: &str, verb: &str, exists: bool) -> Opener {
    let path = norm(file);
    let installed_app = path.starts_with(r"shell:appsfolder\");
    let protected = path.contains(r"\windowsapps\");
    if verb == "open" && (installed_app || (exists && !protected)) {
        Opener::Explorer
    } else {
        Opener::Azr
    }
}

/// Edge's stand-in for web apps from the Store (Facebook): it starts the Edge
/// that owns the window, so it is found as the app behind it, but it cannot be
/// pinned or started. The window carries the id of the real app.
pub fn hosts_store_web_app(path: &str) -> bool {
    let file = path.rsplit('\\').next().unwrap_or(path);
    file.eq_ignore_ascii_case("pwahelper.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_opened_from_the_dock_is_not_counted_as_azr_memory() {
        let launcher = r"shell:AppsFolder\D:\Delta Force\launcher\df_garena_launcher.exe";
        assert_eq!(opener(launcher, "open", false), Opener::Explorer);
        assert_eq!(opener(r"D:\Games\game.exe", "open", true), Opener::Explorer);
    }

    #[test]
    fn a_missing_exe_still_falls_back_to_the_next_candidate() {
        let old = r"C:\Users\a\AppData\Local\Discord\app-1.0.1\Discord.exe";
        assert_eq!(opener(old, "open", false), Opener::Azr);
    }

    #[test]
    fn a_protected_store_exe_still_falls_back_to_the_next_candidate() {
        let store = r"C:\Program Files\WindowsApps\Claude_1.0_x64\app\claude.exe";
        assert_eq!(opener(store, "open", true), Opener::Azr);
        assert_eq!(opener(&store.replace('\\', "/"), "open", true), Opener::Azr);
    }

    #[test]
    fn run_as_administrator_and_links_keep_the_direct_way() {
        assert_eq!(opener(r"C:\a.exe", "runas", true), Opener::Azr);
        assert_eq!(opener("ms-settings:display", "open", false), Opener::Azr);
        assert_eq!(opener("", "open", false), Opener::Azr);
    }

    const USER: &str = "bob";

    fn app(name: &str, path: &str, target: Option<&str>) -> Installed {
        Installed {
            name: name.into(),
            path: path.into(),
            target: target.map(Into::into),
            listed: true,
        }
    }
    fn unlisted(name: &str, path: &str) -> Installed {
        Installed {
            listed: false,
            ..app(name, path, None)
        }
    }
    fn open(p: &str) -> Candidate {
        Candidate::Open(p.into())
    }
    fn go(path: &str, name: &str, list: &[Installed]) -> Vec<Candidate> {
        candidates(path, name, list, USER)
    }
    fn apps() -> Vec<Installed> {
        vec![
            app(
                "League of Legends",
                r"shell:AppsFolder\lol",
                Some(r"D:\Riot Games\Riot Client\RiotClientServices.exe"),
            ),
            app(
                "Discord",
                r"shell:AppsFolder\discord",
                Some(r"C:\Users\bob\AppData\Local\Discord\Update.exe"),
            ),
            app(
                "Notepad",
                r"shell:AppsFolder\np",
                Some(r"C:\Windows\notepad.exe"),
            ),
        ]
    }

    const DOCKER_EXE: &str = r"C:\Program Files\Docker\Docker\frontend\Docker Desktop.exe";
    const DOCKER_CLI: &str = r"C:\Program Files\Docker\Docker\resources\bin\docker.exe";
    const DOCKER_DASHBOARD: &str = "docker-desktop://dashboard/open";
    const DOCKER_LNK: &str = r"C:\ProgramData\Microsoft\Windows\Start Menu\Docker Desktop.lnk";

    #[test]
    fn docker_cli_under_bin_does_not_outrank_docker_desktop() {
        let list = [
            unlisted("docker", DOCKER_CLI),
            app("Docker Desktop", DOCKER_LNK, None),
        ];
        let c = launch_order(DOCKER_EXE, "Docker Desktop", &list, USER, true);
        assert!(c[1] == open(DOCKER_LNK) || c[1] == open(DOCKER_EXE));
        assert!(!c.contains(&open(DOCKER_CLI)));
        let only_cli = [unlisted("docker", DOCKER_CLI)];
        let c = launch_order(DOCKER_EXE, "Docker Desktop", &only_cli, USER, true);
        assert_eq!(c[1], open(DOCKER_EXE));
        assert!(!c.contains(&open(DOCKER_CLI)));
    }

    #[test]
    fn start_menu_shortcut_still_outranks_raw_exe() {
        let list = [app("Notepad++", r"C:\Start\Notepad++.lnk", None)];
        let exe = r"C:\Program Files\Notepad++\notepad++.exe";
        let c = launch_order(exe, "Notepad++", &list, USER, true);
        assert_eq!(c, vec![open(r"C:\Start\Notepad++.lnk"), open(exe)]);
    }

    #[test]
    fn docker_desktop_running_in_the_background_opens_its_dashboard() {
        // Docker starts with Windows, windowless; launching its exe or Start
        // shortcut again shows nothing. Its own link opens the dashboard.
        let list = [app("Docker Desktop", DOCKER_LNK, None)];
        let c = launch_order(DOCKER_EXE, "Docker Desktop", &list, USER, true);
        assert_eq!(c[0], open(DOCKER_DASHBOARD));
        assert_eq!(&c[1..], &[open(DOCKER_LNK), open(DOCKER_EXE)]);
    }

    #[test]
    fn docker_desktop_not_started_yet_opens_its_shortcut_not_the_dashboard_link() {
        // Docker is not running: its link asks the Docker backend, finds no
        // backend, quits silently, yet Windows reports the launch as accepted,
        // so nothing would open. Start Docker the normal way instead.
        let list = [app("Docker Desktop", DOCKER_LNK, None)];
        let c = launch_order(DOCKER_EXE, "Docker Desktop", &list, USER, false);
        assert_eq!(c, vec![open(DOCKER_LNK), open(DOCKER_EXE)]);
        assert_eq!(app_link_service(DOCKER_EXE), Some("com.docker.backend.exe"));
        assert_eq!(app_link_service(r"C:\Tools\notepad.exe"), None);
    }

    #[test]
    fn other_apps_get_no_dashboard_link() {
        let exe = r"C:\Program Files\Notepad++\notepad++.exe";
        let c = launch_order(exe, "Notepad++", &[], USER, true);
        assert!(!c.contains(&open(DOCKER_DASHBOARD)));
    }

    #[test]
    fn delta_force_dock_icon_opens_the_garena_launcher_not_the_game_exe() {
        let exe = r"D:\Delta Force\Delta Force\DeltaForce\Binaries\Win64\DeltaForceClient-Win64-Shipping.exe";
        let list = vec![app(
            "Delta Force",
            r"shell:AppsFolder\df",
            Some(r"D:\Delta Force\launcher\df_garena_launcher.exe"),
        )];
        let c = launch_order(exe, "Delta Force", &list, USER, true);
        assert_eq!(c[0], open(r"shell:AppsFolder\df"));
        assert!(c.contains(&open(exe)), "raw exe stays as a fallback");
    }

    #[test]
    fn delta_force_named_without_space_still_opens_the_launcher() {
        let exe = r"D:\Delta Force\Delta Force\DeltaForce\Binaries\Win64\DeltaForceClient-Win64-Shipping.exe";
        let list = vec![app("Delta Force", r"shell:AppsFolder\df", None)];
        for name in ["DeltaForce", "DeltaForceClient-Win64-Shipping"] {
            assert!(may_match(exe, name, USER, "Delta Force"));
            assert_eq!(
                launch_order(exe, name, &list, USER, true)[0],
                open(r"shell:AppsFolder\df")
            );
        }
    }

    #[test]
    fn app_with_its_own_shortcut_opens_through_the_shortcut() {
        let exe = r"C:\Windows\notepad.exe";
        let c = launch_order(exe, "Notepad", &apps(), USER, true);
        assert_eq!(c, vec![open(r"shell:AppsFolder\np"), open(exe)]);
    }

    #[test]
    fn app_without_a_shortcut_still_opens_its_exe() {
        let exe = r"D:\Tools\thing.exe";
        assert_eq!(
            launch_order(exe, "Thing", &apps(), USER, true),
            vec![open(exe)]
        );
    }

    #[test]
    fn raw_exe_is_tried_first() {
        for (exe, name) in [
            (
                r"D:\Riot Games\League of Legends\Game\League of Legends.exe",
                "League of Legends",
            ),
            (r"C:\Windows\notepad.exe", "Notepad"),
            (
                r"C:\Users\bob\AppData\Local\Discord\app-1.0.9271\Discord.exe",
                "Discord",
            ),
        ] {
            assert_eq!(go(exe, name, &apps())[0], open(exe));
        }
    }

    #[test]
    fn league_game_exe_launches_through_the_riot_shortcut() {
        let exe = r"D:\Riot Games\League of Legends\Game\League of Legends.exe";
        let c = go(exe, "League of Legends", &apps());
        assert_eq!(c, vec![open(exe), open(r"shell:AppsFolder\lol")]);
    }

    #[test]
    fn league_client_exe_launches_through_the_riot_shortcut() {
        let exe = r"D:\Riot Games\League of Legends\LeagueClientUx.exe";
        let c = go(exe, "LeagueClientUx", &apps());
        assert_eq!(c, vec![open(exe), open(r"shell:AppsFolder\lol")]);
    }

    #[test]
    fn exact_shortcut_target_wins() {
        let exe = r"C:\Windows\notepad.exe";
        let c = go(exe, "Notepad", &apps());
        assert_eq!(c, vec![open(exe), open(r"shell:AppsFolder\np")]);
    }

    #[test]
    fn versioned_discord_path_uses_update_exe_or_shortcut() {
        let exe = r"C:\Users\bob\AppData\Local\Discord\app-1.0.9271\Discord.exe";
        let run = Candidate::Run {
            file: r"C:\Users\bob\AppData\Local\Discord\Update.exe".into(),
            params: "--processStart \"Discord.exe\"".into(),
        };
        let c = go(exe, "Discord", &apps());
        assert_eq!(
            c,
            vec![open(exe), open(r"shell:AppsFolder\discord"), run.clone()]
        );
        assert_eq!(go(exe, "Discord", &[]), vec![open(exe), run]);
    }

    #[test]
    fn unknown_exe_falls_back_to_itself() {
        let c = go(r"C:\Tools\weird.exe", "Weird", &apps());
        assert_eq!(c, vec![open(r"C:\Tools\weird.exe")]);
    }

    #[test]
    fn name_matching_ignores_tm_and_client_suffixes() {
        assert_eq!(name_key("Riot Client"), name_key("riot  client (TM)"));
        assert_eq!(name_key("Battle.net Client"), name_key("Battle.net"));
        let list = [
            app("Epic Games Launcher", "p1", None),
            app("Riot", "p2", None),
        ];
        let c = go(r"C:\X\Riot Client\y.exe", "Riot Client", &list);
        assert_eq!(c[1], open("p2"));
    }

    #[test]
    fn no_installed_apps_still_returns_the_exe() {
        let exe = r"D:\Riot Games\League of Legends\Game\a.exe";
        assert_eq!(go(exe, "A", &[]), vec![open(exe)]);
    }

    #[test]
    fn facebook_from_the_store_is_its_own_app_and_browsers_stay_browsers() {
        assert!(hosts_store_web_app(
            r"C:\Program Files (x86)\Microsoft\Edge\Application\pwahelper.exe"
        ));
        assert!(!hosts_store_web_app(r"C:\Edge\msedge.exe"));
        assert!(!hosts_store_web_app("chrome.exe"));
        assert!(!hosts_store_web_app(""));
    }

    #[test]
    fn chrome_pwa_shortcuts_never_replace_chrome() {
        let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let target = Some(exe);
        let both = [
            app("YouTube", "shell:AppsFolder\\yt", target),
            app("Google Chrome", "shell:AppsFolder\\chrome", target),
        ];
        let c = go(exe, "Google Chrome", &both);
        assert_eq!(c[0], open(exe));
        assert_eq!(c[1], open("shell:AppsFolder\\chrome"));
        assert!(!c.contains(&open("shell:AppsFolder\\yt")));
        let only_pwa = [app("YouTube", "shell:AppsFolder\\yt", target)];
        assert_eq!(go(exe, "Google Chrome", &only_pwa), vec![open(exe)]);
    }

    #[test]
    fn steam_game_never_falls_back_to_the_steam_client() {
        let exe = r"D:\Steam\steamapps\common\Hades\Hades.exe";
        let list = [app(
            "Steam",
            "shell:AppsFolder\\steam",
            Some(r"D:\Steam\steam.exe"),
        )];
        assert_eq!(go(exe, "Hades", &list), vec![open(exe)]);
    }

    #[test]
    fn username_folder_never_matches_an_app() {
        let exe = r"C:\Users\bob\tool.exe";
        let list = [app("Bob", "shell:AppsFolder\\bob", None)];
        assert_eq!(go(exe, "Tool", &list), vec![open(exe)]);
    }

    #[test]
    fn visual_studio_code_does_not_match_visual_studio_installer() {
        let exe = r"C:\Users\bob\AppData\Local\Programs\Microsoft VS Code\Code.exe";
        let list = [app(
            "Visual Studio Installer",
            "shell:AppsFolder\\vsi",
            None,
        )];
        assert_eq!(go(exe, "Visual Studio Code", &list), vec![open(exe)]);
    }
}

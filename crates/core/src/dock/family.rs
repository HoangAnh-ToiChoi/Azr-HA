//! Force quit reaches the app's "brain": the parent process that would start
//! a killed window process again (Steam.exe brings steamwebhelper back,
//! com.docker.backend brings Docker Desktop back). Pure rules only.
//!
//! An ordinary app (Chrome, Zalo) has a parent outside its own folder
//! (explorer.exe), so nothing extra is killed and force quit stays as before.

/// One row of a process snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub image: String,
}

const MAX_CLIMB: usize = 8;

fn norm(path: &str) -> String {
    path.replace('/', "\\").to_ascii_lowercase()
}

fn dir_of(path: &str) -> String {
    match path.rfind('\\') {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

/// Folders below `C:\`, `D:\`… counted: `d:\steam` is 1.
fn depth(dir: &str) -> usize {
    dir.split('\\')
        .filter(|s| !s.is_empty())
        .count()
        .saturating_sub(1)
}

fn under(path: &str, dir: &str) -> bool {
    !dir.is_empty() && path.starts_with(dir) && path[dir.len()..].starts_with('\\')
}

/// A game in a Steam library is its own app, never part of Steam's family.
fn in_game_library(path: &str) -> bool {
    path.contains("\\steamapps\\")
}

/// Folders that hold many apps side by side, never one app's own folder.
fn shared_folder(dir: &str) -> bool {
    let last = dir.rsplit('\\').next().unwrap_or_default();
    matches!(
        last,
        "program files"
            | "program files (x86)"
            | "windowsapps"
            | "programs"
            | "appdata"
            | "local"
            | "roaming"
            | "programdata"
            | "downloads"
            | "desktop"
            | "documents"
            | "games"
    )
}

fn eligible(path: &str, windows_dir: &str) -> bool {
    !path.is_empty() && !under(path, windows_dir) && !in_game_library(path)
}

/// The install folder the parent and the child share, if the parent is the
/// child's brain: the child lives inside the parent's folder (Steam), or both
/// live in sibling folders of one app folder at least two levels deep
/// (`Program Files\Docker\Docker\{resources,frontend}`).
fn shared_root(parent: &str, child: &str) -> Option<String> {
    let p = dir_of(parent);
    if under(child, &p) && depth(&p) >= 1 && !shared_folder(&p) {
        return Some(p);
    }
    let up = dir_of(&p);
    (depth(&up) >= 2 && !shared_folder(&up) && under(child, &up)).then_some(up)
}

/// A helper without a publisher that is plainly the parent's own: inside its
/// folder and named after it (`Zalo.exe` starts `plugins\capture\ZaloCall.exe`).
fn named_helper(parent: &str, child: &str) -> bool {
    let file = |p: &str| p.rsplit('\\').next().unwrap_or_default().to_string();
    let name = file(parent);
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    stem.len() >= 3 && under(child, &dir_of(parent)) && file(child).starts_with(stem)
}

/// The app the window's process belongs to: the brain pid of `start` and
/// the app folder they share, or `None` when `start` is its own app (Chrome,
/// Zalo, a game started by a launcher of another publisher).
fn climb(
    start: u32,
    procs: &[Proc],
    windows_dir: &str,
    company: impl Fn(&str) -> String,
) -> Option<(u32, String)> {
    let find = |pid: u32| procs.iter().find(|p| p.pid == pid && pid != 0);
    let first = find(start)?;
    let mut child = norm(&first.image);
    if !eligible(&child, windows_dir) {
        return None;
    }
    let mut brain = start;
    let mut root = String::new();
    let mut seen = vec![start];
    let mut cur = first;
    for _ in 0..MAX_CLIMB {
        let Some(parent) = find(cur.parent).filter(|p| !seen.contains(&p.pid)) else {
            break;
        };
        let image = norm(&parent.image);
        if !eligible(&image, windows_dir) {
            break;
        }
        let Some(r) = shared_root(&image, &child) else {
            break;
        };
        let publisher = company(&parent.image).trim().to_lowercase();
        let own = company(&cur.image).trim().to_lowercase();
        let same = publisher == own || (own.is_empty() && named_helper(&image, &child));
        if publisher.is_empty() || !same {
            break;
        }
        if root.is_empty() || r.len() < root.len() {
            root = r;
        }
        seen.push(parent.pid);
        brain = parent.pid;
        child = image;
        cur = parent;
    }
    (brain != start).then_some((brain, root))
}

/// The exe the Dock should show and start for a window of process `start`:
/// Steam.exe for a steamwebhelper window. `None` keeps the window's own exe.
pub fn brain_image(
    start: u32,
    procs: &[Proc],
    windows_dir: &str,
    company: impl Fn(&str) -> String,
) -> Option<String> {
    let windows_dir = norm(windows_dir.trim_end_matches(['\\', '/']));
    let (brain, _) = climb(start, procs, &windows_dir, company)?;
    procs
        .iter()
        .find(|p| p.pid == brain)
        .map(|p| p.image.clone())
}

/// The processes to kill besides `start` (the window's own process), brain
/// first so it cannot start the child again. Empty when `start` has no brain:
/// force quit then behaves exactly as before. A parent is the brain only when
/// it shares the app folder AND the publisher (`company` reads it from the
/// exe): a launcher by another publisher next to its game is another app.
pub fn family_to_kill(
    start: u32,
    procs: &[Proc],
    windows_dir: &str,
    company: impl Fn(&str) -> String,
) -> Vec<u32> {
    let windows_dir = norm(windows_dir.trim_end_matches(['\\', '/']));
    let Some((brain, root)) = climb(start, procs, &windows_dir, company) else {
        return Vec::new();
    };
    // The brain, then everything below it that lives in the same app folder.
    let mut out = vec![brain];
    let mut i = 0;
    while i < out.len() {
        let pid = out[i];
        for p in procs.iter().filter(|p| p.parent == pid && p.pid != 0) {
            let image = norm(&p.image);
            if !out.contains(&p.pid) && eligible(&image, &windows_dir) && under(&image, &root) {
                out.push(p.pid);
            }
        }
        i += 1;
    }
    out.retain(|&pid| pid != start);
    out
}

/// Programs that run other people's code: many unrelated things share the
/// exe, so only the chosen window's own process may be killed.
pub fn shared_runtime(image: &str) -> bool {
    let image = norm(image);
    let file = image.rsplit('\\').next().unwrap_or_default();
    matches!(
        file,
        "python.exe"
            | "pythonw.exe"
            | "py.exe"
            | "node.exe"
            | "deno.exe"
            | "bun.exe"
            | "dotnet.exe"
            | "wsl.exe"
            | "wt.exe"
            | "openconsole.exe"
            | "cscript.exe"
            | "java.exe"
            | "javaw.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "bash.exe"
            | "conhost.exe"
            | "windowsterminal.exe"
            | "wscript.exe"
            | "mshta.exe"
            | "msedgewebview2.exe"
    )
}

/// Every process of the Dock app `image`, with or without a window: its
/// brain first, its own processes, then what they started inside the app's
/// folder. Games in a Steam library never take Steam along, nor Steam them.
pub fn app_to_kill(
    image: &str,
    procs: &[Proc],
    windows_dir: &str,
    company: impl Fn(&str) -> String,
) -> Vec<u32> {
    use super::items::key_of;
    if image.is_empty() || shared_runtime(image) {
        return Vec::new();
    }
    let key = key_of(image);
    let own: Vec<&Proc> = procs
        .iter()
        .filter(|p| p.pid != 0 && key_of(&p.image) == key)
        .collect();
    let mut out: Vec<u32> = Vec::new();
    for p in &own {
        for pid in family_to_kill(p.pid, procs, windows_dir, &company) {
            if !out.contains(&pid) {
                out.push(pid);
            }
        }
    }
    let start = out.len();
    for p in &own {
        if !out.contains(&p.pid) {
            out.push(p.pid);
        }
    }
    let windows_dir = norm(windows_dir.trim_end_matches(['\\', '/']));
    let mut i = start;
    while i < out.len() {
        let parent = out[i];
        let home = own.first().map(|p| dir_of(&norm(&p.image)));
        if let Some(home) = home.filter(|h| depth(h) >= 1 && !shared_folder(h)) {
            for p in procs.iter().filter(|p| p.parent == parent && p.pid != 0) {
                let child = norm(&p.image);
                if !out.contains(&p.pid) && eligible(&child, &windows_dir) && under(&child, &home) {
                    out.push(p.pid);
                }
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: &str = r"C:\Windows";

    /// Publisher by install folder, as the exe would report it.
    fn company(image: &str) -> String {
        let i = image.to_lowercase();
        if i.contains("steam") && !i.contains("steamapps") {
            "Valve Corporation".into()
        } else if i.contains("docker") {
            "Docker Inc.".into()
        } else if i.contains("launcher") {
            "Tencent".into()
        } else if i.contains("\\same\\") {
            "Same Corp".into()
        } else {
            "Other".into()
        }
    }

    fn kill(start: u32, procs: &[Proc]) -> Vec<u32> {
        family_to_kill(start, procs, WIN, company)
    }

    fn p(pid: u32, parent: u32, image: &str) -> Proc {
        Proc {
            pid,
            parent,
            image: image.to_string(),
        }
    }

    fn steam() -> Vec<Proc> {
        vec![
            p(4, 0, r"C:\Windows\explorer.exe"),
            p(14280, 4, r"D:\Steam\Steam.exe"),
            p(
                9940,
                14280,
                r"D:\Steam\bin\cef\cef.win64\steamwebhelper.exe",
            ),
            p(
                29256,
                9940,
                r"D:\Steam\bin\cef\cef.win64\steamwebhelper.exe",
            ),
            p(
                29064,
                9940,
                r"D:\Steam\bin\cef\cef.win64\steamwebhelper.exe",
            ),
            p(
                500,
                14280,
                r"D:\Steam\steamapps\common\Counter-Strike 2\cs2.exe",
            ),
        ]
    }

    #[test]
    fn force_quit_steam_window_also_kills_steam_exe() {
        let kill = kill(9940, &steam());
        assert_eq!(kill.first(), Some(&14280), "brain first: {kill:?}");
        assert!(kill.contains(&29256) && kill.contains(&29064));
        assert!(
            !kill.contains(&9940),
            "the window's own process is killed as before"
        );
    }

    #[test]
    fn force_quit_steam_leaves_a_running_steam_game_alone() {
        assert!(!kill(9940, &steam()).contains(&500));
    }

    #[test]
    fn force_quit_never_climbs_from_a_steam_game_into_steam() {
        assert!(kill(500, &steam()).is_empty());
    }

    #[test]
    fn force_quit_chrome_still_kills_only_chrome() {
        let procs = vec![
            p(4, 0, r"C:\Windows\explorer.exe"),
            p(
                10,
                4,
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
            p(
                11,
                10,
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
        ];
        assert!(kill(10, &procs).is_empty());
    }

    #[test]
    fn force_quit_docker_window_also_kills_its_backend() {
        let r = r"C:\Program Files\Docker\Docker";
        let procs = vec![
            p(
                920,
                18536,
                &format!(r"{r}\resources\com.docker.backend.exe"),
            ),
            p(
                26960,
                920,
                &format!(r"{r}\resources\com.docker.backend.exe"),
            ),
            p(
                29692,
                26960,
                &format!(r"{r}\resources\com.docker.build.exe"),
            ),
            p(12844, 26960, &format!(r"{r}\frontend\Docker Desktop.exe")),
            p(26412, 12844, &format!(r"{r}\frontend\Docker Desktop.exe")),
            p(4644, 12844, &format!(r"{r}\resources\bin\cagent.exe")),
        ];
        let kill = kill(12844, &procs);
        assert_eq!(kill.first(), Some(&920), "{kill:?}");
        for pid in [26960, 29692, 26412, 4644] {
            assert!(kill.contains(&pid), "{pid} in {kill:?}");
        }
    }

    #[test]
    fn force_quit_never_climbs_into_another_app_in_the_same_parent_folder() {
        // A launcher in D:\Games\Launcher starting D:\Games\Game: two apps.
        let procs = vec![
            p(1, 0, r"D:\Games\Launcher\launcher.exe"),
            p(2, 1, r"D:\Games\Game\game.exe"),
        ];
        assert!(kill(2, &procs).is_empty());
    }

    #[test]
    fn force_quit_never_climbs_into_windows_programs() {
        let procs = vec![
            p(1, 0, r"C:\Windows\System32\cmd.exe"),
            p(2, 1, r"C:\Windows\System32\notepad.exe"),
            p(3, 0, r"C:\Windows\System32\cmd.exe"),
            p(4, 3, r"C:\Windows\app.exe"),
        ];
        assert!(kill(2, &procs).is_empty());
        assert!(kill(4, &procs).is_empty());
    }

    #[test]
    fn a_parent_loop_or_missing_process_ends_the_climb() {
        let looped = vec![p(1, 2, r"D:\App\a.exe"), p(2, 1, r"D:\App\sub\b.exe")];
        assert_eq!(kill(2, &looped), vec![1]);
        assert!(kill(99, &looped).is_empty());
        assert!(kill(1, &[]).is_empty());
    }

    #[test]
    fn force_quit_game_never_kills_a_launcher_by_another_publisher_beside_it() {
        // D:\DATA\Games: deep enough for the sibling rule, different publishers.
        let procs = vec![
            p(1, 0, r"D:\DATA\Games\Launcher\launcher.exe"),
            p(2, 1, r"D:\DATA\Games\Game\game.exe"),
        ];
        assert!(kill(2, &procs).is_empty());
    }

    #[test]
    fn force_quit_never_climbs_across_shared_install_folders() {
        let local = r"C:\Users\a\AppData\Local\Programs";
        let apps = r"C:\Program Files\WindowsApps";
        let procs = vec![
            p(1, 0, &format!(r"{local}\Same\a.exe")),
            p(2, 1, &format!(r"{local}\Other\Same\b.exe")),
            p(3, 0, &format!(r"{apps}\Same\a.exe")),
            p(4, 3, &format!(r"{apps}\PkgB\Same\b.exe")),
            p(5, 0, r"D:\Games\Same\tool.exe"),
            p(6, 0, r"D:\Downloads\same-setup.exe"),
            p(7, 6, r"D:\Downloads\Same\app.exe"),
        ];
        assert!(kill(2, &procs).is_empty());
        assert!(kill(4, &procs).is_empty());
        assert!(kill(7, &procs).is_empty());
    }

    #[test]
    fn an_exe_without_a_publisher_is_never_a_brain() {
        let procs = vec![
            p(1, 0, r"D:\Tool\tool.exe"),
            p(2, 1, r"D:\Tool\sub\child.exe"),
        ];
        assert!(family_to_kill(2, &procs, WIN, |_| String::new()).is_empty());
    }

    #[test]
    fn steam_window_belongs_to_steam_on_the_dock() {
        assert_eq!(
            brain_image(9940, &steam(), WIN, company).as_deref(),
            Some(r"D:\Steam\Steam.exe")
        );
    }

    #[test]
    fn docker_window_belongs_to_docker_on_the_dock_and_chrome_stays_chrome() {
        let r = r"C:\Program Files\Docker\Docker";
        let procs = vec![
            p(920, 0, &format!(r"{r}\resources\com.docker.backend.exe")),
            p(12844, 920, &format!(r"{r}\frontend\Docker Desktop.exe")),
            p(4, 0, r"C:\Windows\explorer.exe"),
            p(
                10,
                4,
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
        ];
        assert!(brain_image(12844, &procs, WIN, company).is_some());
        assert_eq!(brain_image(10, &procs, WIN, company), None);
    }

    #[test]
    fn delta_force_game_keeps_its_own_identity() {
        // The Garena launcher starts the game from a sibling folder of a
        // top-level game folder: the game stays its own Dock app.
        let procs = vec![
            p(1, 0, r"D:\Delta Force\launcher\df_garena_launcher.exe"),
            p(
                2,
                1,
                r"D:\Delta Force\Game\DeltaForce\Binaries\Win64\DeltaForceClient-Win64-Shipping.exe",
            ),
        ];
        assert_eq!(brain_image(2, &procs, WIN, company), None);
        assert_eq!(brain_image(2, &procs, WIN, |_| "Tencent".into()), None);
    }

    fn quit(image: &str, procs: &[Proc]) -> Vec<u32> {
        app_to_kill(image, procs, WIN, company)
    }

    #[test]
    fn force_quit_zalo_in_the_tray_kills_every_zalo_process() {
        let z = r"C:\Users\me\AppData\Local\Programs\Zalo\Zalo-26.12.10";
        let procs = vec![
            p(4, 0, r"C:\Windows\explorer.exe"),
            p(10, 4, &format!(r"{z}\Zalo.exe")),
            p(11, 10, &format!(r"{z}\Zalo.exe")),
            p(12, 10, &format!(r"{z}\plugins\capture\ZaloCall.exe")),
            p(
                13,
                4,
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
        ];
        let mut k = quit(&format!(r"{z}\Zalo.exe"), &procs);
        k.sort();
        assert_eq!(k, [10, 11, 12]);
    }

    #[test]
    fn force_quit_steam_also_kills_its_frozen_leftovers() {
        // Recorded: two suspended steam.exe kept Steam in the tray list.
        let mut procs = steam();
        procs.push(p(12376, 27932, r"D:\Steam\steam.exe"));
        procs.push(p(700, 14280, r"D:\Steam\steamapps\common\cs2\cs2.exe"));
        let k = quit(r"D:\Steam\steam.exe", &procs);
        assert!([14280, 9940, 29256, 12376].iter().all(|x| k.contains(x)));
        assert!(!k.contains(&700), "the game it started lives on");
        assert!(!k.contains(&4));
    }

    #[test]
    fn force_quit_docker_in_the_tray_kills_its_backend_first() {
        let r = r"C:\Program Files\Docker\Docker";
        let procs = vec![
            p(920, 4, &format!(r"{r}\resources\com.docker.backend.exe")),
            p(930, 920, &format!(r"{r}\frontend\Docker Desktop.exe")),
        ];
        let k = quit(&format!(r"{r}\frontend\Docker Desktop.exe"), &procs);
        assert_eq!(k, [920, 930]);
    }

    #[test]
    fn force_quit_a_python_tool_leaves_other_python_scripts_alone() {
        let procs = vec![
            p(10, 4, r"C:\Python314\python.exe"),
            p(11, 5, r"C:\Python314\python.exe"),
        ];
        assert!(quit(r"C:\Python314\python.exe", &procs).is_empty());
        assert!(shared_runtime(r"C:\Program Files\dotnet\dotnet.exe"));
    }

    #[test]
    fn force_quit_a_steam_game_kills_only_that_game() {
        let mut procs = steam();
        procs.push(p(700, 14280, r"D:\Steam\steamapps\common\cs2\cs2.exe"));
        assert_eq!(
            quit(r"D:\Steam\steamapps\common\cs2\cs2.exe", &procs),
            [700]
        );
    }

    #[test]
    fn an_app_in_downloads_does_not_take_its_neighbours_along() {
        let procs = vec![
            p(10, 4, r"D:\Downloads\tool.exe"),
            p(11, 10, r"D:\Downloads\other.exe"),
        ];
        assert_eq!(quit(r"D:\Downloads\tool.exe", &procs), [10]);
        assert!(quit("", &procs).is_empty());
        assert!(quit(r"D:\Downloads\gone.exe", &procs).is_empty());
    }

    #[test]
    fn zalo_call_helper_shows_as_zalo_not_as_its_own_tiny_icon() {
        let dir = r"C:\Users\u\AppData\Local\Programs\Zalo\Zalo-26.12.20";
        let row = |pid, parent, image: String| Proc { pid, parent, image };
        let zalo = format!(r"{dir}\Zalo.exe");
        let brain = |helper: &str, maker: &str| {
            let helper = format!(r"{dir}\{helper}");
            let procs = [row(2, 1, helper.clone()), row(1, 0, zalo.clone())];
            brain_image(2, &procs, r"C:\Windows", |p| {
                if p == helper { maker } else { "VNG Corp." }.to_string()
            })
        };
        assert_eq!(
            brain(r"plugins\capture\ZaloCall.exe", ""),
            Some(zalo.clone())
        );
        // Another name, or another maker, stays its own app.
        assert_eq!(brain(r"plugins\game.exe", ""), None);
        assert_eq!(brain(r"plugins\ZaloGame.exe", "Other Ltd"), None);
    }
}

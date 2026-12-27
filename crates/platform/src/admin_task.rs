//! The admin helper's file and scheduled task. Both are written by an elevated
//! copy of Azr after one Windows prompt; `install`/`remove` run in that copy.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use azr_core::admin_helper as rules;

const TASK: &str = "Azr-HA\\AzrAdmin";
const LOG: &str = "admin.log";

/// Program Files, asked from Windows: the environment variable can be changed
/// by any program of the user.
fn program_files() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let ptr = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let path = ptr.to_string().ok();
        CoTaskMemFree(Some(ptr.0 as *const _));
        path.map(PathBuf::from)
    }
}

fn dir() -> Option<PathBuf> {
    program_files().map(|p| p.join("Azr-HA"))
}

/// The only file the admin task may start.
pub fn exe() -> Option<PathBuf> {
    dir().map(|d| d.join(rules::file_name()))
}

/// The helper's log. It runs as administrator, so it must not write into the
/// user's folder (a planted link there could redirect the write).
pub fn log() -> Option<PathBuf> {
    dir().map(|d| d.join(LOG))
}

/// Is this process the installed helper file?
pub fn is_installed_helper() -> bool {
    match (std::env::current_exe(), exe()) {
        (Ok(me), Some(exe)) => {
            rules::same_path(&me.display().to_string(), &exe.display().to_string())
        }
        _ => false,
    }
}

/// schtasks by full path: looked up by name, a planted schtasks.exe next to
/// azr.exe would run as administrator.
fn schtasks(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return None;
    }
    let tool = Path::new(&String::from_utf16_lossy(&buf[..n])).join("schtasks.exe");
    Command::new(tool)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
}

fn task_xml() -> Option<String> {
    let out = schtasks(&["/Query", "/TN", TASK, "/XML"])?;
    let bytes: Vec<u8> = out.stdout.into_iter().filter(|b| *b != 0).collect();
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Is the helper file in place, and where does the task point?
pub fn state() -> (bool, rules::Task) {
    let exe = exe();
    let task = match (task_xml(), &exe) {
        (None, _) => rules::Task::Missing,
        (Some(xml), Some(exe)) if rules::task_runs(&xml, &exe.display().to_string()) => {
            rules::Task::Safe
        }
        _ => rules::Task::Unsafe,
    };
    (exe.is_some_and(|exe| exe.is_file()), task)
}

/// Start the helper through its task (no prompt).
pub fn run() -> bool {
    schtasks(&["/Run", "/TN", TASK]).is_some()
}

/// Anything of the helper left on this machine?
pub fn leftovers() -> bool {
    dir().is_some_and(|d| !helper_files(&d).is_empty()) || task_xml().is_some()
}

fn helper_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| rules::is_helper_file(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect()
}

/// Copy `source` into `dir` as the helper, with the runtime files shipped
/// beside it (absent when Windows has them).
fn place(source: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for name in rules::RUNTIME {
        let shipped = source.with_file_name(name);
        if shipped.is_file() {
            put(&shipped, &dir.join(name))?;
        }
    }
    let target = dir.join(rules::file_name());
    put(source, &target)?;
    Ok(target)
}

/// Written aside first, so a copy cut short never becomes the real file.
fn put(source: &Path, target: &Path) -> std::io::Result<()> {
    let part = target.with_extension("part");
    let placed = std::fs::copy(source, &part).and_then(|_| std::fs::rename(&part, target));
    if placed.is_err() {
        let _ = std::fs::remove_file(&part);
        // Already there and in use by the running helper: keep it.
        if target.is_file() {
            return Ok(());
        }
    }
    placed
}

/// Elevated: put the helper into Program Files and register its task for `user`.
pub fn install(user: &str, arg: &str) -> bool {
    let (Some(dir), Ok(me)) = (dir(), std::env::current_exe()) else {
        return false;
    };
    let Ok(exe) = place(&me, &dir) else {
        return false;
    };
    // The task's XML waits in the protected folder too: in Temp it could be
    // swapped before schtasks reads it.
    let file = dir.join("task.xml");
    let xml = crate::startup::task_xml(user, &exe.display().to_string(), arg, false, true);
    let made = std::fs::write(&file, crate::startup::utf16_file(&xml)).is_ok()
        && schtasks(&[
            "/Create",
            "/TN",
            TASK,
            "/XML",
            &file.display().to_string(),
            "/F",
        ])
        .is_some();
    let _ = std::fs::remove_file(&file);
    if made {
        for old in helper_files(&dir).into_iter().filter(|f| *f != exe) {
            let _ = std::fs::remove_file(old);
        }
    }
    made
}

/// Elevated: remove the task and the helper's own files.
pub fn remove() -> bool {
    let _ = schtasks(&["/End", "/TN", TASK]);
    let _ = schtasks(&["/Delete", "/TN", TASK, "/F"]);
    let Some(dir) = dir() else { return false };
    // Windows frees the file a moment after the helper ends.
    for _ in 0..20 {
        for file in helper_files(&dir) {
            let _ = std::fs::remove_file(file);
        }
        if helper_files(&dir).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    for name in rules::RUNTIME.into_iter().chain([LOG, "admin.log.1"]) {
        let _ = std::fs::remove_file(dir.join(name));
    }
    // Only when empty: never someone else's files.
    let _ = std::fs::remove_dir(&dir);
    !leftovers()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_admin_task_only_starts_a_file_in_program_files() {
        let exe = exe().unwrap();
        assert!(exe.starts_with(program_files().unwrap()));
        assert!(log().unwrap().starts_with(program_files().unwrap()));
        assert!(!is_installed_helper());
    }

    #[test]
    fn a_normal_program_cannot_write_where_the_helper_lives() {
        if crate::wins::elevation::current_is_elevated() {
            return; // CI runs as administrator
        }
        let probe = program_files().unwrap().join("azr-write-probe.tmp");
        assert!(std::fs::write(&probe, b"x").is_err());
    }

    #[test]
    fn placing_the_helper_copies_it_whole_and_can_be_repeated() {
        let dir = std::env::temp_dir().join(format!("azr-admin-test-{}", std::process::id()));
        let source = dir.join("azr.exe");
        std::fs::create_dir_all(&dir).unwrap();
        for body in [&b"first"[..], &b"second"[..]] {
            std::fs::write(&source, body).unwrap();
            let placed = place(&source, &dir.join("safe")).unwrap();
            assert_eq!(std::fs::read(&placed).unwrap(), body);
            assert_eq!(helper_files(&dir.join("safe")), vec![placed]);
        }
        assert!(!dir.join("safe").join(rules::RUNTIME[0]).exists());
        std::fs::write(dir.join(rules::RUNTIME[0]), b"runtime").unwrap();
        place(&source, &dir.join("safe")).unwrap();
        let runtime = std::fs::read(dir.join("safe").join(rules::RUNTIME[0])).unwrap();
        assert_eq!(runtime, b"runtime");
        assert!(place(&dir.join("missing.exe"), &dir.join("empty")).is_err());
        assert!(helper_files(&dir.join("empty")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn schtasks_is_found_in_the_system_folder() {
        assert!(schtasks(&["/?"]).is_some());
    }
}

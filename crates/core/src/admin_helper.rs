//! Rules for Azr's admin helper: which file its scheduled task may run and
//! when to ask the user for admin rights.
//!
//! The task runs as administrator without a prompt, so the file it starts must
//! sit where only an administrator can replace it (Program Files). Azr's own
//! folder is writable by normal programs: a task pointing there would hand
//! admin rights to anything able to overwrite azr.exe.

/// Raise when the helper process or its messages change. It names the file, so
/// a normal Azr update keeps the installed helper and does not ask again.
const VERSION: u32 = 1;
const PREFIX: &str = "azr-admin-";

pub fn file_name() -> String {
    format!("{PREFIX}{VERSION}.exe")
}

/// A helper file of any version (what setup and uninstall may delete).
pub fn is_helper_file(name: &str) -> bool {
    name.to_ascii_lowercase()
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(".exe"))
        .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

pub fn same_path(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Does the task described by `xml` start exactly `exe`?
pub fn task_runs(xml: &str, exe: &str) -> bool {
    let mut commands = xml.split("<Command>").skip(1);
    let (Some(first), None) = (commands.next(), commands.next()) else {
        return false;
    };
    let Some((command, _)) = first.split_once("</Command>") else {
        return false;
    };
    let command = command
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    same_path(command.trim().trim_matches('"'), exe)
}

/// Files azr.exe needs beside it on machines without the VC++ Redistributable.
pub const RUNTIME: [&str; 2] = ["vcruntime140.dll", "vcruntime140_1.dll"];

/// Where the registered task points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Missing,
    /// Starts some other file: the writable azr.exe of an older Azr.
    Unsafe,
    Safe,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The helper is in its protected place: start it.
    Start,
    /// Not there yet, or the task still points at the old place: ask for admin.
    Install,
    /// Not wanted, but an older Azr left an unsafe task: ask to take it away.
    Remove,
    Nothing,
}

/// `wanted`: Azr's Alt+Tab is on. `asked`: Windows already asked during this
/// run, so a "No" is not asked again.
pub fn next_step(wanted: bool, file_ready: bool, task: Task, asked: bool) -> Step {
    match (wanted, task) {
        (true, Task::Safe) if file_ready => Step::Start,
        _ if asked => Step::Nothing,
        (true, _) => Step::Install,
        (false, Task::Unsafe) => Step::Remove,
        (false, _) => Step::Nothing,
    }
}

/// Dock click on an open window: must the helper bring it up? Only for a
/// program running as administrator, and never for the click that minimizes.
/// Every other app keeps the Dock's normal way.
pub fn dock_needs_helper(may_minimize: bool, elevated: bool) -> bool {
    elevated && !may_minimize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_delta_force_on_the_dock_goes_through_the_helper() {
        assert!(dock_needs_helper(false, true));
    }

    #[test]
    fn docker_and_other_normal_apps_never_go_through_the_helper() {
        assert!(!dock_needs_helper(false, false));
        assert!(!dock_needs_helper(true, false));
    }

    #[test]
    fn the_dock_click_that_minimizes_a_window_does_not_raise_it() {
        assert!(!dock_needs_helper(true, true));
    }

    const SAFE: &str = r"C:\Program Files\Azr-HA\azr-admin-1.exe";

    fn xml(command: &str) -> String {
        format!("<Task><Actions><Exec><Command>{command}</Command><Arguments>--admin-helper</Arguments></Exec></Actions></Task>")
    }

    #[test]
    fn a_task_left_by_an_older_azr_is_moved_out_of_the_writable_folder() {
        assert!(!task_runs(&xml(r"D:\DATA\Azr-HA\azr.exe"), SAFE));
        for file_ready in [true, false] {
            let step = next_step(true, file_ready, Task::Unsafe, false);
            assert_eq!(step, Step::Install);
        }
    }

    #[test]
    fn with_alt_tab_off_an_old_unsafe_task_is_taken_away() {
        assert_eq!(next_step(false, false, Task::Unsafe, false), Step::Remove);
        assert_eq!(next_step(false, false, Task::Unsafe, true), Step::Nothing);
    }

    #[test]
    fn with_alt_tab_off_nobody_is_asked_for_admin_without_reason() {
        assert_eq!(next_step(false, false, Task::Missing, false), Step::Nothing);
        assert_eq!(next_step(false, true, Task::Safe, false), Step::Nothing);
    }

    #[test]
    fn once_installed_azr_starts_the_helper_without_asking() {
        assert!(task_runs(&xml(SAFE), SAFE));
        assert!(task_runs(&xml(&SAFE.to_uppercase()), SAFE));
        for asked in [true, false] {
            assert_eq!(next_step(true, true, Task::Safe, asked), Step::Start);
        }
    }

    #[test]
    fn saying_no_is_not_asked_again_and_never_runs_the_old_task() {
        assert_eq!(next_step(true, false, Task::Missing, true), Step::Nothing);
        assert_eq!(next_step(true, true, Task::Unsafe, true), Step::Nothing);
    }

    #[test]
    fn a_deleted_helper_file_is_installed_again() {
        assert_eq!(next_step(true, false, Task::Safe, false), Step::Install);
    }

    #[test]
    fn odd_task_descriptions_are_not_trusted() {
        assert!(!task_runs("", SAFE));
        assert!(!task_runs("<Command>", SAFE));
        assert!(!task_runs(&xml(""), SAFE));
        assert!(!task_runs(&(xml(SAFE) + &xml(r"D:\x.exe")), SAFE));
        assert!(!task_runs(&xml(&format!("{SAFE}.bat")), SAFE));
        assert!(task_runs(&xml(r"C:\A &amp; B\a.exe"), r"C:\A & B\a.exe"));
    }

    #[test]
    fn cleaning_up_only_touches_helper_files() {
        assert!(is_helper_file(&file_name()));
        assert!(is_helper_file("AZR-ADMIN-12.EXE"));
        for other in [
            "azr.exe",
            "azr-admin-.exe",
            "azr-admin-x.exe",
            "azr-admin-1.dll",
        ] {
            assert!(!is_helper_file(other), "{other}");
        }
    }
}

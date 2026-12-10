use std::path::Path;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Azr");

pub fn current() -> Option<String> {
    unsafe {
        let mut size = 0u32;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
            || size == 0
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .is_err()
        {
            return None;
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

pub fn is_enabled() -> bool {
    current().is_some()
}

pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    unsafe {
        if enabled {
            let cmd = command_for(exe);
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let err = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                NAME,
                REG_SZ.0,
                Some(wide.as_ptr() as *const _),
                (wide.len() * 2) as u32,
            );
            if err.is_err() {
                return Err(format!("RegSetKeyValue: {err:?}"));
            }
        } else {
            let err = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME);
            if err.is_err() && err != ERROR_FILE_NOT_FOUND {
                return Err(format!("RegDeleteKeyValue: {err:?}"));
            }
        }
    }
    Ok(())
}

/// Scheduled task that starts Azr at logon. Windows holds back "Run" entries
/// for 10-20 s after sign-in (Azr started 18 s late, measured); a logon task
/// is not held back.
const TASK: &str = "Azr-HA\\Azr";

fn schtasks(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Is the logon task registered?
pub fn task_exists() -> bool {
    schtasks(&["/Query", "/TN", TASK])
}

/// Autostart through the logon task; falls back to the "Run" entry when the
/// task cannot be made (no right to create tasks). Off removes both.
/// Returns which way is in use.
pub fn set_fast(enabled: bool, exe: &Path) -> Result<&'static str, String> {
    if !enabled {
        let _ = schtasks(&["/Delete", "/TN", TASK, "/F"]);
        set(false, exe)?;
        return Ok("off");
    }
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    // A logon trigger for THIS user only: a standard account may create it
    // (`/SC ONLOGON` means every user and needs admin). Priority 5 = normal;
    // tasks default to below normal, which would slow Azr down.
    let made = create_task(TASK, &user, &exe.display().to_string(), "", true, false);
    if made {
        // One way only, so Windows does not start it twice.
        set(false, exe)?;
        Ok("task")
    } else {
        set(true, exe)?;
        Ok("run")
    }
}

fn task_xml(user: &str, command: &str, args: &str, at_logon: bool, admin: bool) -> String {
    let esc = |v: &str| {
        v.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let triggers = if at_logon {
        format!(
            "<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{}</UserId></LogonTrigger></Triggers>",
            esc(user)
        )
    } else {
        String::new()
    };
    let level = if admin {
        "HighestAvailable"
    } else {
        "LeastPrivilege"
    };
    let arguments = if args.is_empty() {
        String::new()
    } else {
        format!("<Arguments>{}</Arguments>", esc(args))
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  {triggers}
  <Principals><Principal id="Author"><UserId>{u}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings>
  <Actions Context="Author"><Exec><Command>{c}</Command>{arguments}</Exec></Actions>
</Task>
"#,
        u = esc(user),
        c = esc(command)
    )
}

/// Register a task from XML. `elevated`: through the "Run as administrator"
/// prompt (needed for a task that itself runs as administrator).
fn create_task(
    name: &str,
    user: &str,
    command: &str,
    args: &str,
    at_logon: bool,
    admin: bool,
) -> bool {
    let xml = task_xml(user, command, args, at_logon, admin);
    let file = std::env::temp_dir().join(format!(
        "azr-task-{}-{}.xml",
        std::process::id(),
        admin as u8
    ));
    // schtasks reads the XML as UTF-16 with a byte-order mark.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(|c| c.to_le_bytes()));
    if std::fs::write(&file, bytes).is_err() {
        return false;
    }
    let path = file.display().to_string();
    let made = if admin {
        crate::launch::run_elevated_and_wait(
            "schtasks.exe",
            &format!("/Create /TN \"{name}\" /XML \"{path}\" /F"),
        )
    } else {
        schtasks(&["/Create", "/TN", name, "/XML", &path, "/F"])
    };
    let _ = std::fs::remove_file(&file);
    made
}

/// On-demand task that starts Azr's admin helper without a prompt each time.
const ADMIN_TASK: &str = "Azr-HA\\AzrAdmin";

/// Is the admin helper's task registered?
pub fn admin_task_exists() -> bool {
    schtasks(&["/Query", "/TN", ADMIN_TASK])
}

/// Register the admin helper's task. Windows asks the user for admin rights once.
pub fn create_admin_task(exe: &Path, arg: &str) -> bool {
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    create_task(
        ADMIN_TASK,
        &user,
        &exe.display().to_string(),
        arg,
        false,
        true,
    )
}

/// Start the admin helper through its task (no prompt).
pub fn run_admin_task() -> bool {
    schtasks(&["/Run", "/TN", ADMIN_TASK])
}

//! Tiny crash/exit diagnostics: who started Azr, and why it (or its guard's parent) ended.
use crate::process::{wait_for_exit, WaitOutcome};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetExitCodeProcess, OpenProcess, WaitForSingleObject,
    INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

/// Minimal mirrors of the Win32 crash structs (the `windows` features for them are not enabled).
#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    next: *const ExceptionRecord,
    address: *const core::ffi::c_void,
}

#[repr(C)]
struct ExceptionPointers {
    record: *const ExceptionRecord,
    context: *const core::ffi::c_void,
}

type Filter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn IsProcessInJob(process: HANDLE, job: HANDLE, result: *mut i32) -> i32;
    fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
}

/// `parent=<pid> <exe>` of the current process, from a ToolHelp snapshot.
fn parent_info() -> String {
    unsafe {
        let me = GetCurrentProcessId();
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return "parent=?".into();
        };
        let mut all = Vec::new();
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            all.push((
                e.th32ProcessID,
                e.th32ParentProcessID,
                String::from_utf16_lossy(&e.szExeFile[..n]),
            ));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        let ppid = all.iter().find(|p| p.0 == me).map(|p| p.1);
        match ppid.and_then(|pp| all.iter().find(|p| p.0 == pp)) {
            Some(p) => format!("parent={} {}", p.0, p.2),
            None => format!("parent={}", ppid.unwrap_or(0)),
        }
    }
}

fn in_job() -> bool {
    let mut r = 0i32;
    unsafe { IsProcessInJob(GetCurrentProcess(), HANDLE::default(), &mut r) != 0 && r != 0 }
}

/// Logs who started us, whether a job object holds us, and the command line.
pub fn log_startup() {
    let args: Vec<String> = std::env::args().collect();
    crate::log::line(
        "boot",
        &format!("{} job={} args={:?}", parent_info(), in_job(), args),
    );
}

unsafe extern "system" fn on_crash(info: *const ExceptionPointers) -> i32 {
    let (code, addr) = info
        .as_ref()
        .and_then(|i| i.record.as_ref())
        .map_or((0, 0), |r| (r.code, r.address as usize));
    crate::log::line("crash", &format!("code=0x{code:08X} addr=0x{addr:X}"));
    0 // EXCEPTION_CONTINUE_SEARCH: Windows still runs its normal crash handling
}

/// Logs `crash: code=0x... addr=0x...` for any unhandled native exception.
pub fn install_crash_log() {
    unsafe {
        SetUnhandledExceptionFilter(Some(on_crash));
    }
}

/// Like `wait_for_exit`, and logs `guard: parent exit code=0x...` once the process is gone.
pub fn wait_for_exit_logged(pid: u32) -> WaitOutcome {
    unsafe {
        let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        let Ok(h) = OpenProcess(access, false, pid) else {
            return wait_for_exit(pid);
        };
        let outcome = if WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
            let mut code = 0u32;
            match GetExitCodeProcess(h, &mut code) {
                Ok(()) => crate::log::line("guard", &format!("parent exit code=0x{code:08X}")),
                Err(e) => crate::log::line("guard", &format!("parent exit code unknown: {e}")),
            }
            WaitOutcome::Exited
        } else {
            WaitOutcome::Unknown
        };
        let _ = CloseHandle(h);
        outcome
    }
}

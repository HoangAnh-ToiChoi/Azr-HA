use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, FILE_MAP_ALL_ACCESS};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, HCBT_MINMAX, SW_FORCEMINIMIZE, SW_MINIMIZE, SW_SHOWMINIMIZED,
    SW_SHOWMINNOACTIVE, WM_APP,
};

const SHARED_NAME: windows::core::PCWSTR = w!("Local\\AzrCbtMinimizeV1");
const WM_CBT_MINIMIZE: u32 = WM_APP + 118;
const BYPASS_SLOTS: usize = 64;

#[repr(C, align(8))]
struct SharedState {
    active: AtomicU32,
    controller: AtomicU64,
    bypass: [AtomicU64; BYPASS_SLOTS],
}

static SHARED: OnceLock<Option<usize>> = OnceLock::new();

fn shared() -> Option<&'static SharedState> {
    let ptr = SHARED
        .get_or_init(|| unsafe {
            let mapping = OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, SHARED_NAME).ok()?;
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value;
            let _ = windows::Win32::Foundation::CloseHandle(mapping);
            (!view.is_null()).then_some(view as usize)
        })
        .as_ref()
        .copied()?;
    Some(unsafe { &*(ptr as *const SharedState) })
}

fn is_minimize_command(show: u32) -> bool {
    show == SW_MINIMIZE.0 as u32
        || show == SW_SHOWMINIMIZED.0 as u32
        || show == SW_SHOWMINNOACTIVE.0 as u32
        || show == SW_FORCEMINIMIZE.0 as u32
}

fn take_bypass(state: &SharedState, hwnd: u64) -> bool {
    state.bypass.iter().any(|slot| {
        slot.compare_exchange(hwnd, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    })
}

/// Global CBT hook entry point. Keep this callback small: it runs synchronously
/// in the app being minimized and must never do capture or Stage work itself.
#[no_mangle]
pub unsafe extern "system" fn AzrCbtProc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HCBT_MINMAX as i32 && is_minimize_command(lp.0 as u32) {
        if let Some(state) = shared() {
            if state.active.load(Ordering::Acquire) != 0 {
                let hwnd = wp.0 as u64;
                if !take_bypass(state, hwnd) {
                    let controller =
                        HWND(state.controller.load(Ordering::Acquire) as usize as *mut _);
                    if !controller.is_invalid()
                        && PostMessageW(
                            Some(controller),
                            WM_CBT_MINIMIZE,
                            WPARAM(hwnd as usize),
                            LPARAM(lp.0),
                        )
                        .is_ok()
                    {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

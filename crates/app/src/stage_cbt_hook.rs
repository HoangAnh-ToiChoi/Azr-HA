use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use windows::core::{s, w, Error, Result};
use windows::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HINSTANCE, HWND};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, HOOKPROC, WH_CBT,
};

const SHARED_NAME: windows::core::PCWSTR = w!("Local\\AzrCbtMinimizeV1");
const BYPASS_SLOTS: usize = 64;

#[repr(C, align(8))]
struct SharedState {
    active: AtomicU32,
    controller: AtomicU64,
    bypass: [AtomicU64; BYPASS_SLOTS],
}

pub struct MinimizeHook {
    mapping: HANDLE,
    view: *mut SharedState,
    module: windows::Win32::Foundation::HMODULE,
    hook: HHOOK,
}

impl MinimizeHook {
    pub fn install(controller: HWND) -> Result<Self> {
        unsafe {
            let mapping = CreateFileMappingW(
                HANDLE(-1isize as *mut _),
                None,
                PAGE_READWRITE,
                0,
                std::mem::size_of::<SharedState>() as u32,
                SHARED_NAME,
            )?;
            let view = MapViewOfFile(
                mapping,
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                std::mem::size_of::<SharedState>(),
            )
            .Value
            .cast::<SharedState>();
            if view.is_null() {
                let _ = CloseHandle(mapping);
                return Err(Error::empty());
            }
            // Azr is single-instance, so this named mapping is new for each
            // Stage lifetime. Initialize it before the hook can see callbacks.
            view.write(SharedState {
                active: AtomicU32::new(1),
                controller: AtomicU64::new(controller.0 as usize as u64),
                bypass: std::array::from_fn(|_| AtomicU64::new(0)),
            });

            let exe = std::env::current_exe().map_err(|_| Error::empty())?;
            let dll = exe
                .parent()
                .ok_or_else(Error::empty)?
                .join("azr_minimize_hook.dll");
            let dll_wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
            let module = match LoadLibraryW(windows::core::PCWSTR(dll_wide.as_ptr())) {
                Ok(module) => module,
                Err(e) => {
                    let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.cast() });
                    let _ = CloseHandle(mapping);
                    return Err(e);
                }
            };
            let Some(proc) = GetProcAddress(module, s!("AzrCbtProc")) else {
                let _ = FreeLibrary(module);
                let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.cast() });
                let _ = CloseHandle(mapping);
                return Err(Error::empty());
            };
            let callback: HOOKPROC = Some(std::mem::transmute(proc));
            let hook = match SetWindowsHookExW(WH_CBT, callback, Some(HINSTANCE(module.0)), 0) {
                Ok(hook) => hook,
                Err(e) => {
                    let _ = FreeLibrary(module);
                    let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.cast() });
                    let _ = CloseHandle(mapping);
                    return Err(e);
                }
            };
            Ok(Self {
                mapping,
                view,
                module,
                hook,
            })
        }
    }

    pub fn allow_next_minimize(&self, hwnd: isize) -> bool {
        let target = hwnd as u64;
        let state = self.shared();
        if state
            .bypass
            .iter()
            .any(|slot| slot.load(Ordering::Acquire) == target)
        {
            return true;
        }
        state.bypass.iter().any(|slot| {
            slot.compare_exchange(0, target, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        })
    }

    pub fn cancel_minimize_bypass(&self, hwnd: isize) {
        let target = hwnd as u64;
        for slot in &self.shared().bypass {
            let _ = slot.compare_exchange(target, 0, Ordering::AcqRel, Ordering::Relaxed);
        }
    }

    fn shared(&self) -> &SharedState {
        unsafe { &*self.view }
    }
}

impl Drop for MinimizeHook {
    fn drop(&mut self) {
        self.shared().active.store(0, Ordering::Release);
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.view.cast(),
            });
            let _ = CloseHandle(self.mapping);
            let _ = FreeLibrary(self.module);
        }
    }
}

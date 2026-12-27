//! Windows "Do Not Disturb": read it and switch it. Microsoft documents neither,
//! so every failure is reported instead of assumed away.

use crate::shell::energy_saver::read_state;
use std::time::Duration;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};

/// 0 while notifications are allowed, anything else while they are silenced.
const PROFILE_STATE: u64 = 0x0D83_063E_A3BF_1C75;
const CLIENT: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const ALLOW_ALL: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const PRIORITY_ONLY: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

windows::core::imp::define_interface!(
    QuietHours,
    QuietHoursVtable,
    0x6bff4732_81ec_4ffb_ae67_b6c1bc29631f
);

#[repr(C)]
pub struct QuietHoursVtable {
    base: windows::core::IUnknown_Vtbl,
    get_profile: usize,
    set_profile: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR) -> windows::core::HRESULT,
}

/// `None` when this Windows build does not tell.
pub fn is_on() -> Option<bool> {
    read_state(PROFILE_STATE).map(|(value, _)| value != 0)
}

/// Switch and wait until Windows confirms. Blocks up to a second: call it off
/// the UI thread. Returns whether Windows really changed.
pub fn set(on: bool) -> bool {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let asked = ask(on);
        if com.is_ok() {
            CoUninitialize();
        }
        if let Err(e) = asked {
            crate::log::line("quiet", &format!("switch failed: {e}"));
            return false;
        }
    }
    for _ in 0..20 {
        if is_on() == Some(on) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    crate::log::line("quiet", "Windows did not confirm the switch");
    false
}

unsafe fn ask(on: bool) -> windows::core::Result<()> {
    let settings: QuietHours = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
    let profile = if on { PRIORITY_ONLY } else { ALLOW_ALL };
    let wide: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
    (settings.vtable().set_profile)(settings.as_raw(), PCWSTR(wide.as_ptr())).ok()
}

#[cfg(test)]
mod tests {
    /// Changes the real setting and puts it back:
    /// `cargo test -p azr-platform quiet -- --ignored`
    #[test]
    #[ignore]
    fn switching_really_changes_windows_and_can_be_put_back() {
        let before = super::is_on().expect("readable on Windows 11");
        assert!(super::set(!before));
        assert_eq!(super::is_on(), Some(!before));
        assert!(super::set(before));
        assert_eq!(super::is_on(), Some(before));
    }
}

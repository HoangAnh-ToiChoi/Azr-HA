//! Takes a program's icon straight from its file, past Windows' icon cache.

use crate::icons::{from_hicon, Bitmap};
use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    EnumResourceNamesW, FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
    LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, PrivateExtractIconsW, HICON};

/// RT_GROUP_ICON.
const GROUP_ICON: PCWSTR = PCWSTR(14 as *const u16);

/// The full-size icon of a file that has no other size; `None` leaves the file
/// to Windows, also when it cannot be read now (a running game may lock it).
pub fn load(path: &str, px: i32) -> Option<Bitmap> {
    if !path.to_ascii_lowercase().ends_with(".exe")
        || !azr_core::dock::icon_file::only_full_size(&first_group(path)?)
    {
        return None;
    }
    let mut name = [0u16; 260];
    let wide: Vec<u16> = path.encode_utf16().collect();
    name.get_mut(..wide.len())?.copy_from_slice(&wide);
    if name[259] != 0 {
        return None;
    }
    unsafe {
        let mut icon = [HICON::default()];
        let got = PrivateExtractIconsW(&name, 0, 256, 256, Some(&mut icon), None, 0);
        if got != 1 || icon[0].is_invalid() {
            return None;
        }
        let bitmap = from_hicon(icon[0], px);
        let _ = DestroyIcon(icon[0]);
        bitmap
    }
}

/// The list of sizes of the file's first icon, the one Windows shows.
fn first_group(path: &str) -> Option<Vec<u8>> {
    unsafe extern "system" fn first(
        module: HMODULE,
        kind: PCWSTR,
        name: PCWSTR,
        out: isize,
    ) -> BOOL {
        unsafe {
            let found = FindResourceW(Some(module), name, kind);
            if !found.is_invalid() {
                let size = SizeofResource(Some(module), found) as usize;
                if let Ok(data) = LoadResource(Some(module), found) {
                    let at = LockResource(data) as *const u8;
                    if !at.is_null() {
                        *(out as *mut Option<Vec<u8>>) =
                            Some(std::slice::from_raw_parts(at, size).to_vec());
                    }
                }
            }
        }
        // One is enough.
        BOOL(0)
    }
    unsafe {
        let module = LoadLibraryExW(
            &HSTRING::from(path),
            None,
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )
        .ok()?;
        let mut group: Option<Vec<u8>> = None;
        let _ = EnumResourceNamesW(
            Some(module),
            GROUP_ICON,
            Some(first),
            &mut group as *mut _ as isize,
        );
        let _ = FreeLibrary(module);
        group
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_or_an_ordinary_program_is_left_to_windows() {
        assert!(load(r"C:\no\such\game.exe", 208).is_none());
        assert!(first_group(r"C:\Windows\explorer.exe").is_some());
        assert!(load(r"C:\Windows\explorer.exe", 208).is_none());
        assert!(load("shell:AppsFolder\\Some.App", 208).is_none());
    }
}

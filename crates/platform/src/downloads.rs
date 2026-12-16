use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Thư mục Tải xuống thật của người dùng (theo Windows, kể cả khi đã dời ổ).
pub fn folder() -> Option<PathBuf> {
    pick(
        known_downloads(),
        std::env::var_os("USERPROFILE").map(PathBuf::from),
        |p| p.is_dir(),
    )
}

fn pick(
    known: Option<PathBuf>,
    home: Option<PathBuf>,
    is_dir: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    known
        .filter(|p| is_dir(p))
        .or_else(|| home.map(|h| h.join("Downloads")).filter(|p| is_dir(p)))
}

fn known_downloads() -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    };
    unsafe {
        let ptr = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = ptr.to_string().ok();
        CoTaskMemFree(Some(ptr.0.cast()));
        s.map(PathBuf::from)
    }
}

fn skip(name: &str) -> bool {
    let l = name.to_lowercase();
    name.starts_with('.')
        || l == "desktop.ini"
        || [".crdownload", ".part", ".tmp", ".download", ".partial"]
            .iter()
            .any(|e| l.ends_with(e))
}

pub fn latest(n: usize) -> Vec<(String, String)> {
    let Some(dir) = folder() else {
        return Vec::new();
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut v: Vec<(SystemTime, String, String)> = Vec::new();
    for e in rd.flatten().take(3000) {
        let name = e.file_name().to_string_lossy().to_string();
        if skip(&name) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        let t = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        v.push((t, name, e.path().to_string_lossy().to_string()));
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(n).map(|(_, n, p)| (n, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_follow_the_folder_windows_says() {
        // Sếp đã dời Tải xuống sang D:\Downloads, thư mục cũ trong C:\Users vẫn còn.
        let got = pick(
            Some(PathBuf::from(r"D:\Downloads")),
            Some(PathBuf::from(r"C:\Users\a")),
            |_| true,
        );
        assert_eq!(got, Some(PathBuf::from(r"D:\Downloads")));
    }

    #[test]
    fn downloads_fall_back_to_home_when_windows_has_no_answer() {
        let home = Some(PathBuf::from(r"C:\Users\a"));
        assert_eq!(
            pick(None, home.clone(), |_| true),
            Some(PathBuf::from(r"C:\Users\a\Downloads"))
        );
        // Thư mục Windows trả về đã bị xoá: dùng thư mục nhà.
        assert_eq!(
            pick(Some(PathBuf::from(r"E:\gone")), home, |p| !p
                .starts_with(r"E:\")),
            Some(PathBuf::from(r"C:\Users\a\Downloads"))
        );
        assert_eq!(pick(None, None, |_| true), None);
    }

    #[test]
    fn partial_downloads_are_hidden() {
        assert!(skip("a.crdownload") && skip("desktop.ini") && skip(".hidden"));
        assert!(!skip("laporan.pdf"));
    }
}

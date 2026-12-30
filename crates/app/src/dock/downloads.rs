//! The Downloads stack: the newest files, and since when they are listed.
//! Clearing only empties the list; the files stay in their folder.

use azr_core::downloads_list::{newest, Entry};
use std::time::{SystemTime, UNIX_EPOCH};

fn file() -> std::path::PathBuf {
    crate::paths::config_dir().join("downloads_cleared.txt")
}

pub(super) fn list() -> Vec<Entry> {
    let cleared = std::fs::read_to_string(file())
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    newest(azr_platform::downloads::files(), cleared)
}

pub(super) fn clear() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    if let Err(e) = std::fs::write(file(), now.to_string()) {
        azr_platform::log::line("dock", &format!("downloads not cleared: {e}"));
    }
}

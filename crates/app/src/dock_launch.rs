//! Dock click on an app that has no window: launch it, falling back through
//! better candidates (installed shortcut, Squirrel Update.exe) when the raw
//! EXE is rejected by Windows.
use azr_platform::{apps, launch, log};

pub fn open(path: &str, name: &str) {
    let installed = apps::snapshot()
        .into_iter()
        .map(|app| (app.name, app.path))
        .collect();
    launch::open_with_fallbacks(path.to_owned(), name.to_owned(), installed);
    // Keep Launchpad/Spotlight ordering fed, as the old spotlight::open_app did.
    crate::spotlight::record_usage(path, false);
}

/// Running app whose window could not be activated: log it and, when Stage
/// Manager is on, pull it back from the Stage queue.
pub fn activate_failed(hwnd: isize, path: &str) {
    log::line("dock", &format!("activate failed hwnd={hwnd} path={path}"));
    if crate::stage::is_active() {
        crate::stage::bring_app(path);
    }
}

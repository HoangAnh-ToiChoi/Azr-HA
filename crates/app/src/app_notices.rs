//! Moves the message window Zalo draws itself from the bottom right to where
//! Windows notifications come in (`azr_core::notice_spot` holds the rule).

use azr_core::notice_spot;
use azr_platform::wins::{caption, notice, tracker};

pub fn init() {
    tracker::install_fx(|event, hwnd| {
        if event == tracker::EV_SHOW {
            lift(hwnd);
        }
    });
    // It is put in its corner before it is shown: moved then, it never appears
    // at the bottom.
    tracker::watch_notices(lift);
}

fn lift(hwnd: isize) {
    if !notice::may_be_one(hwnd) || !crate::prefs::get().app_notices_top {
        return;
    }
    let exe = caption::exe(hwnd).unwrap_or_default();
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("");
    if !notice_spot::known_app(name) {
        return;
    }
    let Some((win, work)) = notice::place(hwnd) else {
        return;
    };
    if let Some(at) = notice_spot::lifted(name, win, work, caption::scale(hwnd)) {
        notice::move_to(hwnd, at);
        azr_platform::log::line("notices", &format!("{name}: moved up to {at:?}"));
    }
}

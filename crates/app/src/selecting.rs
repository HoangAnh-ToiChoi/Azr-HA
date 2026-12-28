//! Keeps the text pointer while text is being selected, also beside the
//! letters (`azr_core::selecting`), and shows a closed hand while a file is
//! carried. Runs only when the pointer changes or a drag begins, on its own
//! thread, and does nothing during a game.

use azr_core::pointer_art::Kind;
use azr_core::selecting::{Seen, Selecting};
use azr_platform::cursors::{self, Event};
use std::cell::RefCell;
use std::time::Duration;

/// How soon the arrow is back after the button was let go.
const LET_GO: Duration = Duration::from_millis(8);

pub fn init() {
    let _ = std::thread::Builder::new()
        .name("azr-selecting".into())
        .spawn(|| {
            let rule = RefCell::new(Selecting::default());
            cursors::on_change(move |event| match event {
                Event::Pointer(id) => changed(&mut rule.borrow_mut(), id),
                Event::Drag(picture) => dragging(picture),
            });
        });
}

fn allowed() -> bool {
    crate::pointer::in_use() && !crate::fullscreen::gamemode::active()
}

/// Shows `kind` for as long as the button is held and `more` says so.
fn hold(kind: Kind, more: impl Fn() -> bool) {
    crate::pointer::everywhere(Some(kind));
    while cursors::main_button_down() && more() {
        std::thread::sleep(LET_GO);
    }
    crate::pointer::everywhere(None);
}

fn dragging(picture: isize) {
    let pid = crate::fullscreen::gamemode::window_pid(picture);
    let from = azr_platform::wins::enumerate::exe_path_of_pid(pid).unwrap_or_default();
    if allowed()
        && crate::pointer::hand_enabled()
        && cursors::main_button_down()
        && azr_core::pointer::carries_file(&from)
    {
        // Esc ends a drag with the button still down.
        hold(Kind::Fist, || cursors::shown(picture));
    }
}

fn changed(rule: &mut Selecting, id: u32) {
    if !allowed() {
        rule.released();
        return;
    }
    let seen = if id == Kind::Text.system_id() {
        Seen::Text
    } else if id == Kind::Arrow.system_id() || id == Kind::Hand.system_id() {
        Seen::Plain
    } else {
        Seen::Other
    };
    if !rule.changed(seen, cursors::main_button_down()) {
        return;
    }
    hold(Kind::Text, || true);
    rule.released();
}

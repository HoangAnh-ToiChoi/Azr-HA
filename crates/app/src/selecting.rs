//! Keeps the text pointer while text is being selected, also beside the
//! letters: carries out `azr_core::selecting`. Runs only when the pointer
//! changes, on its own thread, and does nothing during a game.

use azr_core::pointer_art::Kind;
use azr_core::selecting::{Seen, Selecting};
use azr_platform::cursors;
use std::cell::RefCell;
use std::time::Duration;

/// How soon the arrow is back after the button was let go.
const LET_GO: Duration = Duration::from_millis(8);

pub fn init() {
    let _ = std::thread::Builder::new()
        .name("azr-selecting".into())
        .spawn(|| {
            let rule = RefCell::new(Selecting::default());
            cursors::on_change(move |id| changed(&mut rule.borrow_mut(), id));
        });
}

fn changed(rule: &mut Selecting, id: u32) {
    if !crate::pointer::in_use() || crate::fullscreen::gamemode::active() {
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
    crate::pointer::text_everywhere(true);
    while cursors::main_button_down() {
        std::thread::sleep(LET_GO);
    }
    crate::pointer::text_everywhere(false);
    rule.released();
}

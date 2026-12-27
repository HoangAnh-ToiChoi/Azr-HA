//! One song for every surface: the island listens to Windows and publishes here,
//! Control Center reads the same state the moment it opens. UI thread only.

use azr_core::now_playing::{Cover, NowPlaying, Track};
use azr_platform::icons::Bitmap;
use azr_platform::media::{ArtUpdate, Command, Snapshot};
use std::cell::{Cell, RefCell};
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

thread_local! {
    static NOW: RefCell<NowPlaying<Bitmap>> = RefCell::default();
    static PLAYER: RefCell<Option<Sender<Command>>> = const { RefCell::new(None) };
    static LISTENER: Cell<(isize, u32)> = const { Cell::new((0, 0)) };
}

/// The island's media thread is up: its commands drive the player for everyone.
pub fn set_player(commands: Sender<Command>) {
    PLAYER.set(Some(commands));
}

/// False without an island (`--no-island`): Control Center then listens itself.
pub fn has_player() -> bool {
    PLAYER.with_borrow(|p| p.is_some())
}

pub fn send(command: Command) -> bool {
    PLAYER.with_borrow(|p| p.as_ref().is_some_and(|p| p.send(command).is_ok()))
}

/// `msg` is posted to `hwnd` each time the song, its state or its cover changes.
pub fn listen(hwnd: HWND, msg: u32) {
    LISTENER.set((hwnd.0 as isize, msg));
}

pub fn publish(s: &Snapshot) {
    let track = Track {
        title: s.title.clone(),
        artist: s.artist.clone(),
        has_media: s.has_media,
        playing: s.playing,
    };
    let cover = match &s.art {
        ArtUpdate::Unchanged => Cover::Same,
        ArtUpdate::None => Cover::None,
        ArtUpdate::New(b) => Cover::New(b.clone()),
    };
    let (hwnd, msg) = LISTENER.get();
    if NOW.with_borrow_mut(|n| n.update(track, cover)) && hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

/// Nobody listens to Windows any more: the song kept here may be over.
pub fn forget() {
    NOW.take();
}

pub fn current() -> NowPlaying<Bitmap> {
    NOW.with_borrow(|n| n.clone())
}

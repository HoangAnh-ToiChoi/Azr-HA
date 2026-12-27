//! Do Not Disturb from Azr: switch it, and end it at the chosen time.

use crate::paths;
use azr_core::focus_until::{self, Deadline, Tick, Until};
use azr_platform::{log, quiet, time};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP};

/// Posted to the window given to [`init`] once Windows answered; wParam 1 = it worked.
pub const WM_FOCUS: u32 = WM_APP + 137;
/// Timer id on that same window.
pub const TIMER: usize = 41;

static WINDOW: AtomicIsize = AtomicIsize::new(0);

#[derive(Default)]
struct State {
    deadline: Option<Deadline>,
    /// The end time that starts to count once Windows confirms the switch.
    asked: Option<Option<Deadline>>,
    /// Windows refused a switch while Do Not Disturb stood like this.
    refused_at: Option<bool>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn file() -> std::path::PathBuf {
    paths::config_dir().join("focus_until.txt")
}

fn window() -> HWND {
    HWND(WINDOW.load(Ordering::Relaxed) as *mut _)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn day_secs() -> u64 {
    let t = time::local_now();
    (t.hour * 3600 + t.minute * 60 + t.second) as u64
}

pub fn init(hwnd: HWND) {
    WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
    let saved = std::fs::read_to_string(file()).unwrap_or_default();
    STATE.with(|s| s.borrow_mut().deadline = focus_until::from_text(&saved));
    check();
}

pub fn on() -> bool {
    quiet::is_on() == Some(true)
}

/// The last switch did not go through, and nothing has changed since.
pub fn failed() -> bool {
    STATE.with(|s| s.borrow().refused_at) == Some(on())
}

/// The running end time, if any.
pub fn until() -> Option<Until> {
    STATE.with(|s| s.borrow().deadline.map(|d| d.until))
}

/// "19:00" while an end time is running.
pub fn ends_at() -> Option<String> {
    let d = STATE.with(|s| s.borrow().deadline)?;
    Some(focus_until::clock(d, unix_now(), day_secs()))
}

/// "19:00", when `until` would end if chosen now.
pub fn would_end_at(until: Until) -> String {
    let (now, day) = (unix_now(), day_secs());
    focus_until::clock(focus_until::deadline(until, now, day), now, day)
}

pub fn toggle() {
    switch(!on(), None);
}

pub fn turn_on(until: Until) {
    switch(
        true,
        Some(focus_until::deadline(until, unix_now(), day_secs())),
    );
}

/// Ask Windows on a worker thread; the answer comes back as [`WM_FOCUS`].
fn switch(on: bool, deadline: Option<Deadline>) {
    let busy = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let busy = s.asked.is_some();
        if !busy {
            s.asked = Some(deadline);
        }
        busy
    });
    if busy {
        return;
    }
    let target = window().0 as isize;
    std::thread::spawn(move || {
        let ok = quiet::set(on);
        unsafe {
            let _ = PostMessageW(
                Some(HWND(target as *mut _)),
                WM_FOCUS,
                WPARAM(ok as usize),
                LPARAM(0),
            );
        }
    });
}

/// Windows answered the last request.
pub fn answered(ok: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let asked = s.asked.take();
        s.refused_at = (!ok).then(on);
        if let (true, Some(deadline)) = (ok, asked) {
            s.deadline = deadline;
        }
    });
    save();
    schedule(ok);
}

fn save() {
    let text = STATE.with(|s| focus_until::to_text(s.borrow().deadline));
    let result = if text.is_empty() {
        match std::fs::remove_file(file()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    } else {
        std::fs::write(file(), text)
    };
    if let Err(e) = result {
        log::line("focus", &format!("end time not saved: {e}"));
    }
}

/// Look at the clock; runs only while an end time is set.
pub fn check() {
    schedule(true);
}

/// `accepted`: Windows did not just refuse a switch.
fn schedule(accepted: bool) {
    unsafe {
        let _ = KillTimer(Some(window()), TIMER);
    }
    let Some(d) = STATE.with(|s| s.borrow().deadline) else {
        return;
    };
    let wait = match focus_until::after_answer(d, unix_now(), on(), accepted) {
        Tick::Wait(ms) => ms,
        Tick::TurnOff => {
            // The answer schedules the next look.
            switch(false, None);
            return;
        }
        Tick::Forget => {
            STATE.with(|s| s.borrow_mut().deadline = None);
            save();
            return;
        }
    };
    unsafe {
        SetTimer(Some(window()), TIMER, wait, None);
    }
}

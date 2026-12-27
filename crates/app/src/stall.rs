//! UI-thread stall log: any message that keeps the thread busy longer than
//! one 60 Hz frame and a half shows up in the log as `stall`, so jank is
//! measured on the real machine (`scripts/measure-smooth.ps1`), not guessed.
use std::time::Duration;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, MSG};

const LIMIT: Duration = Duration::from_millis(24);
/// Modal loops (window move/size, menus) legitimately block inside dispatch.
const MODAL: [u32; 3] = [0x0112, 0x00A1, 0x00A4];

pub fn note(msg: &MSG, took: Duration) {
    if took < LIMIT || MODAL.contains(&msg.message) {
        return;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(msg.hwnd, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    azr_platform::log::line(
        "stall",
        &format!(
            "ms={} msg=0x{:04X} wp={} class={class}",
            took.as_millis(),
            msg.message,
            msg.wParam.0
        ),
    );
}

/// Times one step inside a slow message; logs it as `span` when it takes
/// 8 ms or more, so a `stall` line can be broken down to its cause.
pub struct Span(&'static str, std::time::Instant, u64);

impl Span {
    pub fn new(name: &'static str) -> Self {
        Span(name, std::time::Instant::now(), crate::cost::now())
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        crate::cost::step(self.0, self.2);
        let ms = self.1.elapsed().as_millis();
        if ms >= 8 {
            azr_platform::log::line("span", &format!("{} ms={ms}", self.0));
        }
    }
}

//! Who uses the processor on the UI thread. Off unless a file named `cost`
//! lies in Azr's settings folder when Azr starts; then every 20 s the log gets
//! the messages and steps that took the most thread cycles, so a CPU budget is
//! met by cutting what was measured. Only names and numbers, never content.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::GetCurrentThread;
use windows::Win32::System::WindowsProgramming::QueryThreadCycleTime;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, MSG};

static ON: AtomicBool = AtomicBool::new(false);
const REPORT_EVERY: Duration = Duration::from_secs(20);
const LINES: usize = 16;

struct Book {
    since: Instant,
    cycles: u64,
    rows: HashMap<String, (u64, u32)>,
}

thread_local! {
    static BOOK: RefCell<Option<Book>> = const { RefCell::new(None) };
}

pub fn init() {
    let on = std::env::var_os("APPDATA")
        .is_some_and(|d| std::path::Path::new(&d).join("Azr").join("cost").exists());
    ON.store(on, Ordering::Relaxed);
}

/// Cycles this thread has used, 0 while the counter is off.
pub fn now() -> u64 {
    if !ON.load(Ordering::Relaxed) {
        return 0;
    }
    let mut cycles = 0u64;
    unsafe {
        let _ = QueryThreadCycleTime(GetCurrentThread(), &mut cycles);
    }
    cycles
}

pub fn message(msg: &MSG, before: u64) {
    if before == 0 {
        return;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(msg.hwnd, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    // The timer id tells which timer; other parameters could be anything.
    let timer = if msg.message == 0x0113 {
        msg.wParam.0
    } else {
        0
    };
    add(format!("{class} 0x{:04X} {timer}", msg.message), before);
    report();
}

pub fn step(name: &str, before: u64) {
    if before != 0 {
        add(format!("  step {name}"), before);
    }
}

fn add(key: String, before: u64) {
    let used = now().saturating_sub(before);
    BOOK.with(|b| {
        let Ok(mut b) = b.try_borrow_mut() else {
            return;
        };
        let book = b.get_or_insert_with(|| Book {
            since: Instant::now(),
            cycles: before,
            rows: HashMap::new(),
        });
        let row = book.rows.entry(key).or_default();
        row.0 += used;
        row.1 += 1;
    });
}

fn report() {
    let done = BOOK.with(|b| {
        let mut b = b.try_borrow_mut().ok()?;
        (b.as_ref()?.since.elapsed() >= REPORT_EVERY)
            .then(|| b.take())
            .flatten()
    });
    let Some(book) = done else { return };
    let all = now().saturating_sub(book.cycles).max(1);
    let mut rows: Vec<_> = book.rows.into_iter().collect();
    rows.sort_by_key(|(_, (cycles, _))| std::cmp::Reverse(*cycles));
    azr_platform::log::line("cost", &format!("total Mcycles={}", all / 1_000_000));
    for (key, (cycles, times)) in rows.into_iter().take(LINES) {
        azr_platform::log::line(
            "cost",
            &format!(
                "{:5.1} % x{times} {key}",
                cycles as f64 * 100.0 / all as f64
            ),
        );
    }
}

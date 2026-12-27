//! Slow goodbyes (closing a live window capture takes 80-250 ms in Windows)
//! run one after another on a single worker, so the UI thread never waits.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

type Job = Box<dyn FnOnce() + Send>;

/// Runs `job` on the worker, after the ones handed over before it. Without a
/// worker (thread could not start) it runs right here: nothing stays open.
pub fn later(job: impl FnOnce() + Send + 'static) {
    static TX: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("azr-closer".into())
            .spawn(move || {
                unsafe {
                    let _ = windows::Win32::System::WinRT::RoInitialize(
                        windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                    );
                }
                for job in rx {
                    job();
                }
            })
            .ok()
            .map(|_| Mutex::new(tx))
    });
    let job: Job = Box::new(job);
    match tx {
        Some(tx) => {
            let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
            if let Err(unsent) = sent {
                (unsent.0)();
            }
        }
        None => job(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn hiding_the_strip_does_not_wait_for_slow_captures_to_close() {
        let (tx, rx) = channel();
        let started = Instant::now();
        for n in 0..3 {
            let tx = tx.clone();
            later(move || {
                std::thread::sleep(Duration::from_millis(80));
                let _ = tx.send(n);
            });
        }
        assert!(started.elapsed() < Duration::from_millis(80));
        let closed: Vec<i32> = rx.iter().take(3).collect();
        assert_eq!(closed, [0, 1, 2], "all closed, in order");
    }
}

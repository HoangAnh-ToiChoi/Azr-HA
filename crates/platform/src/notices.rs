//! Reads which apps have notifications waiting. Only the app and the time are
//! read, never the text, and nothing is logged about a single notification.
//!
//! One listing costs about 70 ms of CPU, and Windows sends no event to a plain
//! desktop app. So each round only looks at the change counter of the
//! notification store (under 1 ms) and lists again when it moved.

use azr_core::dock::badge::{Notice, Rounds};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::mpsc::{channel, Sender};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus as Access,
};
use windows::UI::Notifications::NotificationKinds;

pub struct Ask {
    pub windows: Vec<isize>,
    /// An app without a window has a number: check that it still runs.
    pub check_running: bool,
}

#[derive(Clone, Default)]
pub struct Waiting {
    pub notices: Vec<Notice>,
    /// Lower-case file names of the running programs; empty when nothing waits.
    pub running: HashSet<String>,
    /// Application id of each asked window that has one; empty when nothing waits.
    pub ids: HashMap<isize, String>,
}

/// A thread that answers a round only when something may have changed.
/// Notifications from before `since` are left out. It ends with the sender, or
/// when Windows does not let Azr read notifications.
pub fn spawn(since: i64, done: impl Fn(Waiting) + Send + 'static) -> Sender<Ask> {
    let (tx, rx) = channel::<Ask>();
    let started = std::thread::Builder::new()
        .name("notices".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Some(listener) = listener() else {
                return crate::log::line("notices", "Windows does not allow reading notifications");
            };
            let mut rounds = Rounds::default();
            let mut known = HashMap::new();
            let mut last = Waiting::default();
            let mut windows = Vec::new();
            while let Ok(mut ask) = rx.recv() {
                // Requests that piled up are answered once.
                while let Ok(newer) = rx.try_recv() {
                    ask = newer;
                }
                let list = rounds.must_list(change_counter());
                if list {
                    match read(&listener, since, &mut known) {
                        Ok(notices) => last.notices = notices,
                        Err(_) => {
                            rounds.failed();
                            continue;
                        }
                    }
                }
                let moved = ask.windows != windows;
                if last.notices.is_empty() {
                    (last.running, last.ids) = Default::default();
                } else {
                    if list || moved {
                        last.ids = ask
                            .windows
                            .iter()
                            .filter_map(|w| Some((*w, crate::wins::identity::aumid(*w)?)))
                            .collect();
                    }
                    if list || ask.check_running {
                        last.running = crate::process::running_images();
                    }
                }
                windows = ask.windows;
                if list || moved || ask.check_running {
                    done(last.clone());
                }
            }
        });
    if let Err(e) = started {
        crate::log::line("notices", &format!("thread: {e}"));
    }
    tx
}

/// The counter Windows' notification store bumps on every write. It is the
/// change field of the store's SQLite index; no notification data is touched.
pub(crate) fn change_counter() -> Option<u32> {
    let dir = std::env::var_os("LOCALAPPDATA")?;
    let path =
        std::path::Path::new(&dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db-shm");
    let mut head = [0u8; 12];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    Some(u32::from_le_bytes([head[8], head[9], head[10], head[11]]))
}

pub(crate) fn listener() -> Option<UserNotificationListener> {
    let l = UserNotificationListener::Current().ok()?;
    let mut access = l.GetAccessStatus().ok()?;
    if access == Access::Unspecified {
        access = l.RequestAccessAsync().ok()?.join().ok()?;
    }
    (access == Access::Allowed).then_some(l)
}

/// `known` keeps the app of each notification already seen, as asking is slow.
fn read(
    l: &UserNotificationListener,
    since: i64,
    known: &mut HashMap<u32, Notice>,
) -> windows_core::Result<Vec<Notice>> {
    let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut now = HashMap::new();
    for n in list {
        let (Ok(id), Ok(time)) = (n.Id(), n.CreationTime()) else {
            continue;
        };
        let created = time.UniversalTime;
        if created <= since {
            continue;
        }
        let notice = match known.remove(&id) {
            Some(k) if k.created == created => k,
            _ => {
                let Ok(app) = n.AppInfo() else { continue };
                Notice {
                    app_id: app
                        .AppUserModelId()
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    name: app
                        .DisplayInfo()
                        .and_then(|d| d.DisplayName())
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    created,
                }
            }
        };
        now.insert(id, notice);
    }
    *known = now;
    Ok(known.values().cloned().collect())
}

/// Now, in the unit of `Notice::created` (100 ns since 1601).
pub fn now() -> i64 {
    const UNIX_EPOCH_IN_1601: i64 = 116_444_736_000_000_000;
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_EPOCH_IN_1601 + (since.as_nanos() / 100) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by hand: where the time of one reading goes on this machine.
    #[test]
    #[ignore]
    fn measure_one_reading() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        fn cpu() -> u64 {
            use windows::Win32::Foundation::FILETIME;
            use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) }.unwrap();
            (t[2].dwLowDateTime as u64 + t[3].dwLowDateTime as u64) / 10
        }
        fn timed(what: &str, n: u32, mut f: impl FnMut()) {
            let (t, c) = (std::time::Instant::now(), cpu());
            (0..n).for_each(|_| f());
            println!(
                "{what}: {:?} each, own cpu {} us each",
                t.elapsed() / n,
                (cpu() - c) / n as u64
            );
        }
        let l = listener().expect("access");
        timed("change counter", 50, || assert!(change_counter().is_some()));
        let get = || {
            l.GetNotificationsAsync(NotificationKinds::Toast)
                .unwrap()
                .join()
                .unwrap()
        };
        timed("list", 10, || drop(get()));
        let v = get();
        timed("size", 10, || drop(v.Size()));
        timed("ids", 10, || {
            v.clone().into_iter().for_each(|n| drop(n.Id()))
        });
        timed("times", 10, || {
            v.clone().into_iter().for_each(|n| drop(n.CreationTime()))
        });
        timed("app ids", 3, || {
            v.clone()
                .into_iter()
                .for_each(|n| drop(n.AppInfo().and_then(|a| a.AppUserModelId())))
        });
        timed("names", 3, || {
            v.clone()
                .into_iter()
                .for_each(|n| drop(n.AppInfo().and_then(|a| a.DisplayInfo()?.DisplayName())))
        });
        timed("processes", 10, || drop(crate::process::running_images()));
    }
}

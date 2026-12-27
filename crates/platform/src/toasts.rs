//! The notifications waiting in Windows, with their text, for Azr's calendar
//! panel. Read only while that panel is open. Their content is never logged
//! nor written to disk.

use crate::notices::{change_counter, listener};
use azr_core::dock::badge::Rounds;
use azr_core::notice_center::Toast;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::UI::Notifications::Management::UserNotificationListener;
use windows::UI::Notifications::{NotificationKinds, ToastNotificationManager, UserNotification};

pub enum Ask {
    Remove(u32),
    /// Everything of the app with this application id.
    RemoveApp(String),
    Clear,
}

pub enum News {
    /// Windows does not let Azr read notifications.
    Denied,
    List(Vec<Toast>),
}

/// Ends its thread when dropped.
pub struct Reader {
    pub asks: Sender<Ask>,
    pub news: Receiver<News>,
}

/// The app behind each listed notification: asking Windows takes 15-50 ms a
/// piece. Kept while the panel is closed, as the Dock's badges do; no text.
static APPS: Mutex<Option<HashMap<u32, (i64, String, String)>>> = Mutex::new(None);

/// Learns the apps a while after Azr started, so that the first opening of the
/// panel is as quick as the next ones.
pub fn warm() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let Some(l) = listener() else { return };
        let list = l
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|a| a.join());
        for n in list.into_iter().flatten() {
            if let (Ok(id), Ok(time)) = (n.Id(), n.CreationTime()) {
                app_of(&n, id, time.UniversalTime);
            }
        }
    });
}

fn app_of(n: &UserNotification, id: u32, created: i64) -> (String, String) {
    let apps = || APPS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, app_id, name)) = apps().as_ref().and_then(|m| m.get(&id)) {
        if *at == created {
            return (app_id.clone(), name.clone());
        }
    }
    let app = n.AppInfo().ok();
    let app_id = app
        .as_ref()
        .and_then(|a| a.AppUserModelId().ok())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let name = app
        .and_then(|a| a.DisplayInfo().ok()?.DisplayName().ok())
        .map(|s| s.to_string())
        .unwrap_or_default();
    apps()
        .get_or_insert_with(HashMap::new)
        .insert(id, (created, app_id.clone(), name.clone()));
    (app_id, name)
}

/// Everything one app has waiting, also what lies beyond the 20 Windows lists.
fn clear_app(app_id: &str) -> windows_core::Result<()> {
    ToastNotificationManager::History()?.ClearWithId(&windows_core::HSTRING::from(app_id))
}

/// `ClearNotifications` fails with "element not found" on some machines and
/// then removes nothing: go app by app instead.
fn clear_all(
    l: &UserNotificationListener,
    known: &HashMap<u32, Toast>,
) -> windows_core::Result<()> {
    let Err(e) = l.ClearNotifications() else {
        return Ok(());
    };
    crate::log::line("toasts", &format!("clear: {:?}, app by app", e.code()));
    let apps: HashSet<&str> = known.values().map(|t| t.app_id.as_str()).collect();
    for app in apps.into_iter().filter(|a| !a.is_empty()) {
        if let Err(e) = clear_app(app) {
            crate::log::line("toasts", &format!("clear one app: {:?}", e.code()));
        }
    }
    // Most are gone by now: one that is missing must not save the others.
    for id in known.keys() {
        let _ = l.RemoveNotification(*id);
    }
    Ok(())
}

const LOOK_EVERY: Duration = Duration::from_secs(1);

pub fn open(notify: impl Fn() + Send + 'static) -> Reader {
    let (asks, asked) = channel::<Ask>();
    let (tell, news) = channel::<News>();
    let started = std::thread::Builder::new()
        .name("toasts".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Some(listener) = listener() else {
                let _ = tell.send(News::Denied);
                return notify();
            };
            let mut rounds = Rounds::default();
            let mut known = HashMap::new();
            loop {
                if rounds.must_list(change_counter()) {
                    match read(&listener, &mut known) {
                        Ok(list) => {
                            // Closed meanwhile: what was asked is still done below.
                            if tell.send(News::List(list)).is_ok() {
                                notify();
                            }
                        }
                        Err(_) => rounds.failed(),
                    }
                }
                let first = match asked.recv_timeout(LOOK_EVERY) {
                    Ok(ask) => ask,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // All of them before listing again, or a removed one comes back.
                for ask in std::iter::once(first).chain(asked.try_iter()) {
                    let result = match ask {
                        Ask::Remove(id) => listener.RemoveNotification(id),
                        Ask::RemoveApp(app) => {
                            for t in known.values().filter(|t| t.app_id == app) {
                                let _ = listener.RemoveNotification(t.id);
                            }
                            clear_app(&app)
                        }
                        Ask::Clear => clear_all(&listener, &known),
                    };
                    if let Err(e) = result {
                        crate::log::line("toasts", &format!("remove: {:?}", e.code()));
                    }
                }
                rounds.failed();
            }
        });
    if let Err(e) = started {
        crate::log::line("toasts", &format!("thread: {e}"));
    }
    Reader { asks, news }
}

/// `known` keeps what was already read, as asking for the app is slow.
fn read(
    l: &UserNotificationListener,
    known: &mut HashMap<u32, Toast>,
) -> windows_core::Result<Vec<Toast>> {
    let mut now = HashMap::new();
    for n in l.GetNotificationsAsync(NotificationKinds::Toast)?.join()? {
        let (Ok(id), Ok(time)) = (n.Id(), n.CreationTime()) else {
            continue;
        };
        let created = time.UniversalTime;
        let toast = match known.remove(&id) {
            Some(k) if k.created == created => k,
            _ => describe(&n, id, created),
        };
        now.insert(id, toast);
    }
    *known = now;
    if let Some(apps) = APPS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        apps.retain(|id, _| known.contains_key(id));
    }
    Ok(known.values().cloned().collect())
}

fn describe(n: &UserNotification, id: u32, created: i64) -> Toast {
    let (app_id, app) = app_of(n, id, created);
    let mut lines = lines(n).unwrap_or_default().into_iter();
    Toast {
        id,
        app_id,
        app,
        title: lines.next().unwrap_or_default(),
        body: lines.collect::<Vec<_>>().join(" "),
        created,
    }
}

fn lines(n: &UserNotification) -> windows_core::Result<Vec<String>> {
    let texts = n
        .Notification()?
        .Visual()?
        .GetBinding(&windows_core::HSTRING::from("ToastGeneric"))?
        .GetTextElements()?;
    Ok(texts
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|t| {
            t.to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|t| !t.is_empty())
        .collect())
}

//! Joins a Wi-Fi network with a typed password and says how it went.

use azr_core::wifi_join::{profile_xml, wipe, Attempt, Auth, Outcome};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::*;

const PATIENCE: Duration = Duration::from_secs(20);
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_ALREADY_EXISTS: u32 = 183;

/// The newest wish of the user; an attempt that is not the newest gives way.
static WISH: AtomicU32 = AtomicU32::new(0);
/// One attempt at a time. Holds the network an abandoned attempt left, so that
/// the next one can still go back to it.
static HOME: Mutex<Option<String>> = Mutex::new(None);

/// The user picked another network: a join still running gives way.
pub fn give_way() -> u32 {
    WISH.fetch_add(1, Ordering::SeqCst) + 1
}

fn newest(wish: u32) -> bool {
    WISH.load(Ordering::SeqCst) == wish
}

struct Event {
    profile: String,
    /// A `WLAN_REASON_CODE`.
    reason: u32,
    /// The whole attempt is over, not just one access point.
    over: bool,
}

unsafe extern "system" fn on_event(data: *mut L2_NOTIFICATION_DATA, ctx: *mut c_void) {
    if data.is_null() || ctx.is_null() {
        return;
    }
    let (data, tx) = (&*data, &*(ctx as *const Sender<Event>));
    let over = data.NotificationCode == wlan_notification_acm_connection_complete.0 as u32;
    let failed = data.NotificationCode == wlan_notification_acm_connection_attempt_fail.0 as u32;
    if data.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM
        || !(over || failed)
        || data.pData.is_null()
        || (data.dwDataSize as usize) < std::mem::size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>()
    {
        return;
    }
    let c = &*(data.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA);
    let _ = tx.send(Event {
        profile: crate::wifi::wide_to_string(&c.strProfileName),
        reason: c.wlanReasonCode,
        over,
    });
}

/// The saved network in use, to go back to when the new one fails.
unsafe fn current_profile(h: HANDLE, card: &GUID) -> Option<String> {
    let mut size = 0u32;
    let mut data: *mut c_void = std::ptr::null_mut();
    let rc = WlanQueryInterface(
        h,
        card,
        wlan_intf_opcode_current_connection,
        None,
        &mut size,
        &mut data,
        None,
    );
    if rc != 0 || data.is_null() {
        return None;
    }
    let a = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
    let name = (a.isState == wlan_interface_state_connected)
        .then(|| crate::wifi::wide_to_string(&a.strProfileName))
        .filter(|n| !n.is_empty());
    WlanFreeMemory(data);
    name
}

unsafe fn connect_profile(h: HANDLE, card: &GUID, name: &str) -> u32 {
    let name = HSTRING::from(name);
    let params = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(name.as_ptr()),
        pDot11Ssid: std::ptr::null_mut(),
        pDesiredBssidList: std::ptr::null_mut(),
        dot11BssType: dot11_BSS_type_infrastructure,
        dwFlags: 0,
    };
    WlanConnect(h, card, &params, None)
}

/// Saves a new profile and returns its name; one already there is never replaced.
unsafe fn save_profile(
    h: HANDLE,
    card: &GUID,
    ssid: &str,
    auth: Auth,
    password: &str,
) -> Result<String, u32> {
    let mut last = ERROR_ALREADY_EXISTS;
    for n in 1..=5 {
        let name = if n == 1 {
            ssid.to_string()
        } else {
            format!("{ssid} {n}")
        };
        let xml = profile_xml(&name, ssid, auth, password);
        let mut wide: Vec<u16> = Vec::with_capacity(xml.len() + 1);
        wide.extend(xml.encode_utf16().chain(std::iter::once(0)));
        wipe(xml);
        // For everyone on this computer, as Windows does; else for this user only.
        for flags in [0, WLAN_PROFILE_USER] {
            let mut why = 0u32;
            last = WlanSetProfile(
                h,
                card,
                flags,
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                false,
                None,
                &mut why,
            );
            if last != 0 {
                crate::log::line("wifi", &format!("save profile: {last} reason {why}"));
            }
            if last != ERROR_ACCESS_DENIED {
                break;
            }
        }
        wide.fill(0);
        std::hint::black_box(&wide);
        match last {
            0 => return Ok(name),
            ERROR_ALREADY_EXISTS => {}
            _ => break,
        }
    }
    Err(last)
}

unsafe fn delete_profile(h: HANDLE, card: &GUID, name: &str) -> u32 {
    WlanDeleteProfile(h, card, &HSTRING::from(name), None)
}

/// Waits for the end of an attempt; `None` when the user wants something else.
fn wait(events: &std::sync::mpsc::Receiver<Event>, name: &str, wish: u32) -> Option<Outcome> {
    let (start, mut attempt) = (Instant::now(), Attempt::default());
    while start.elapsed() < PATIENCE {
        if !newest(wish) {
            return None;
        }
        match events.recv_timeout(Duration::from_millis(200)) {
            Ok(e) if e.profile == name => {
                crate::log::line(
                    "wifi",
                    &format!("join: reason {} over {}", e.reason, e.over),
                );
                if e.over {
                    return Some(attempt.completed(e.reason));
                }
                attempt.point_failed(e.reason);
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Some(attempt.timed_out())
}

unsafe fn join_on(
    h: HANDLE,
    card: &GUID,
    ssid: &str,
    auth: Auth,
    password: &str,
    wish: u32,
) -> Outcome {
    let mut home = HOME.lock().unwrap_or_else(|e| e.into_inner());
    let before = current_profile(h, card).or_else(|| home.take());
    *home = None;
    if !newest(wish) {
        *home = before;
        return Outcome::Failed;
    }
    let (tx, rx) = channel::<Event>();
    let listening = WlanRegisterNotification(
        h,
        WLAN_NOTIFICATION_SOURCE_ACM,
        true,
        Some(on_event),
        Some(&tx as *const Sender<Event> as *const c_void),
        None,
        None,
    );
    let mut result = Outcome::Failed;
    if listening == 0 {
        if let Ok(name) = save_profile(h, card, ssid, auth, password) {
            if connect_profile(h, card, &name) == 0 {
                result = wait(&rx, &name, wish).unwrap_or(Outcome::Failed);
            }
            if result != Outcome::Joined {
                delete_profile(h, card, &name);
            }
        }
    }
    if result != Outcome::Joined {
        if !newest(wish) {
            *home = before;
        } else if let Some(old) = before.filter(|_| current_profile(h, card).is_none()) {
            connect_profile(h, card, &old);
        }
    }
    // Waits for a running callback, so `tx` outlives every one of them.
    WlanRegisterNotification(
        h,
        WLAN_NOTIFICATION_SOURCE_NONE,
        true,
        None,
        None,
        None,
        None,
    );
    result
}

/// Joins on a thread of its own; `done` runs there with the result.
pub fn join(
    ssid: String,
    auth: Auth,
    password: String,
    done: impl FnOnce(Outcome) + Send + 'static,
) {
    let wish = give_way();
    std::thread::spawn(move || {
        let mut result = Outcome::Failed;
        unsafe {
            let (mut version, mut h) = (0u32, HANDLE::default());
            if WlanOpenHandle(2, None, &mut version, &mut h) == 0 {
                if let Some(card) = crate::wifi::interfaces(h).first() {
                    result = join_on(h, card, &ssid, auth, &password, wish);
                }
                let _ = WlanCloseHandle(h, None);
            }
        }
        wipe(password);
        crate::log::line("wifi", &format!("join: {result:?}"));
        done(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves and removes made-up networks: Windows accepts what we write.
    /// Needs a Wi-Fi card, connects to nothing.
    #[test]
    #[ignore]
    fn windows_accepts_our_profiles() {
        unsafe {
            let (mut version, mut h) = (0u32, HANDLE::default());
            assert_eq!(WlanOpenHandle(2, None, &mut version, &mut h), 0);
            let cards = crate::wifi::interfaces(h);
            let card = cards.first().expect("a Wi-Fi card");
            for (auth, cipher) in [(7, 4), (9, 4), (4, 2)] {
                let azr_core::wifi_join::Lock::Password(auth) =
                    azr_core::wifi_join::lock(true, auth, cipher)
                else {
                    panic!()
                };
                let name = save_profile(h, card, "Azr <test> & 'x'", auth, "a<b>&\"'cd");
                let name = name.unwrap_or_else(|e| panic!("{auth:?}: {e}"));
                assert_eq!(delete_profile(h, card, &name), 0);
            }
            let _ = WlanCloseHandle(h, None);
        }
    }
}

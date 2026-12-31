//! Low-level keyboard hooks on their own thread so a busy UI never lets Windows drop them. Owned by task I.
//!
//! A WH_KEYBOARD_LL hook runs on the thread that installed it and must answer within
//! `LowLevelHooksTimeout`. The UI thread is often busy (animations, window enumeration),
//! so the hooks live on a dedicated high-priority thread with its own message loop.
//! Hook procs only do fast work: atomics, tap state, `SendInput`, `PostMessageW`.
use crate::launchpad::{self, KEY_MASK_TAG};
use crate::switcher;
use azr_core::hud::keys::{self, Combo, ComboCfg, KeyAction, Mods};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WIN_TAP: u32 = 1;
pub const ALT_TAB: u32 = 2;
/// Volume keys handled by Azr's own popup (only while `hud_custom` is on).
pub const VOLUME_KEYS: u32 = 4;
/// Win+A / Win+V / Ctrl+Win+V / Win+P / Win+X open Azr's panels (while `win_a_cc` / `win_v_azr` is on).
pub const WIN_A: u32 = 8;
/// Win+key shortcuts set in Settings (Win+Tab for Overview, Win+Space for Search).
pub const WIN_CHORD: u32 = 16;

const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;

const WM_SYNC: u32 = WM_APP + 190;
const CHECK_MS: u32 = 30_000;
const REINSTALL_EVERY: Duration = Duration::from_secs(120);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(5);

static WANTED: AtomicU32 = AtomicU32::new(0);
/// Settings mirrored for the hook thread (it must not take locks or copy Settings per key).
static HUD_CUSTOM: AtomicBool = AtomicBool::new(false);
static WIN_A_CC: AtomicBool = AtomicBool::new(false);
static WIN_V_AZR: AtomicBool = AtomicBool::new(false);
static WIN_P_AZR: AtomicBool = AtomicBool::new(false);
static WIN_X_AZR: AtomicBool = AtomicBool::new(false);
/// Bit per volume key (up, down, mute) whose key-down was swallowed: its key-up must be too.
static VOL_SWALLOWED: AtomicU32 = AtomicU32::new(0);
/// Set by the hook when it takes a volume key; read (and logged) by the HUD.
pub static VOL_KEY_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Bit per combo key (A, V) whose key-down was swallowed: its key-up must be too.
static COMBO_SWALLOWED: AtomicU32 = AtomicU32::new(0);
/// Last volume this hook asked for (f32 bits) and when (ms since `epoch()`): the audio thread
/// applies it asynchronously, so a held key must build on this instead of `audio::latest()`.
static LAST_LEVEL: AtomicU32 = AtomicU32::new(0);
static LAST_LEVEL_AT: AtomicU32 = AtomicU32::new(0);

/// The level the last volume key asked for, and how many ms ago.
pub fn asked_level() -> Option<(f32, u32)> {
    let at = LAST_LEVEL_AT.load(Ordering::Relaxed);
    (at != 0).then(|| {
        (
            f32::from_bits(LAST_LEVEL.load(Ordering::Relaxed)),
            epoch_ms().wrapping_sub(at),
        )
    })
}

/// Anything else changing the volume makes the asked level obsolete.
pub fn forget_asked_level() {
    LAST_LEVEL_AT.store(0, Ordering::Relaxed);
}

fn epoch_ms() -> u32 {
    static T0: OnceLock<Instant> = OnceLock::new();
    // +1 so "0" can mean "never set".
    T0.get_or_init(Instant::now).elapsed().as_millis() as u32 + 1
}

struct Worker {
    thread_id: u32,
    join: JoinHandle<()>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

/// Whether the hook should be installed again: right after a failed install
/// (after a short pause), or periodically in case Windows silently dropped it.
pub fn reinstall_due(since_install: Duration, install_failed: bool) -> bool {
    if install_failed {
        since_install >= RETRY_AFTER_FAILURE
    } else {
        since_install >= REINSTALL_EVERY
    }
}

/// The hook thread is needed exactly while someone wants a hook.
pub fn thread_needed(wanted: u32) -> bool {
    wanted & (WIN_TAP | ALT_TAB | VOLUME_KEYS | WIN_A | WIN_CHORD) != 0
}

/// Turn the volume-key and Win+A hooks on or off to match the settings.
pub fn sync_prefs(st: &azr_core::settings::Settings) {
    let (hud_custom, win_a_cc) = (st.hud_custom, st.win_a_cc);
    let (win_v_azr, win_p_azr, win_x_azr) = (st.win_v_azr, st.win_p_azr, st.win_x_azr);
    HUD_CUSTOM.store(hud_custom, Ordering::Relaxed);
    WIN_A_CC.store(win_a_cc, Ordering::Relaxed);
    WIN_V_AZR.store(win_v_azr, Ordering::Relaxed);
    WIN_P_AZR.store(win_p_azr, Ordering::Relaxed);
    WIN_X_AZR.store(win_x_azr, Ordering::Relaxed);
    for (kind, on) in [
        (VOLUME_KEYS, hud_custom),
        (WIN_A, win_a_cc || win_v_azr || win_p_azr || win_x_azr),
    ] {
        if on {
            enable(kind);
        } else if WANTED.load(Ordering::Relaxed) & kind != 0 {
            disable(kind);
        }
    }
}

pub fn enable(kind: u32) {
    WANTED.fetch_or(kind, Ordering::Relaxed);
    let mut worker = WORKER.lock().unwrap();
    if worker.is_none() {
        *worker = spawn();
    }
    notify(worker.as_ref());
}

pub fn disable(kind: u32) {
    let wanted = WANTED.fetch_and(!kind, Ordering::Relaxed) & !kind;
    let mut worker = WORKER.lock().unwrap();
    if thread_needed(wanted) {
        notify(worker.as_ref());
        return;
    }
    if let Some(w) = worker.take() {
        unsafe {
            let _ = PostThreadMessageW(w.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = w.join.join();
    }
}

fn notify(worker: Option<&Worker>) {
    if let Some(w) = worker {
        unsafe {
            let _ = PostThreadMessageW(w.thread_id, WM_SYNC, WPARAM(0), LPARAM(0));
        }
    }
}

fn spawn() -> Option<Worker> {
    let (tx, rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("azr-keyhook".into())
        .spawn(move || run(tx))
        .ok()?;
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(thread_id) => Some(Worker { thread_id, join }),
        Err(_) => {
            azr_platform::log::line("keyhook", "hook thread did not start");
            None
        }
    }
}

fn install() -> Option<HHOOK> {
    unsafe {
        let module = GetModuleHandleW(None).ok().map(Into::into);
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) {
            Ok(hook) => Some(hook),
            Err(e) => {
                azr_platform::log::line("keyhook", &format!("install failed: {e}"));
                None
            }
        }
    }
}

fn run(ready: mpsc::Sender<u32>) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg = MSG::default();
        // Touch the queue so PostThreadMessageW from the UI thread has somewhere to land.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let mut hook = install();
        let mut installed_at = Instant::now();
        SetTimer(None, 0, CHECK_MS, None);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_SYNC => {
                    if WANTED.load(Ordering::Relaxed) & WIN_TAP == 0 {
                        launchpad::reset_tap();
                    }
                }
                WM_TIMER if reinstall_due(installed_at.elapsed(), hook.is_none()) => {
                    // Install the new hook before dropping the old one so there is no gap.
                    let fresh = install();
                    if fresh.is_some() {
                        if let Some(old) = hook.take() {
                            let _ = UnhookWindowsHookEx(old);
                        }
                        azr_platform::log::line("keyhook", "hook reinstalled");
                        hook = fresh;
                    }
                    installed_at = Instant::now();
                }
                _ => {}
            }
        }
        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

fn is_up(wp: WPARAM) -> bool {
    matches!(wp.0 as u32, WM_KEYUP | WM_SYSKEYUP)
}

fn vol_bit(vk: u32) -> u32 {
    match vk {
        keys::VK_VOLUME_UP => 1,
        keys::VK_VOLUME_DOWN => 2,
        _ => 4,
    }
}

/// Runs on the hook thread. Swallows a volume key and changes the volume ourselves, so
/// Windows never sees the key and never shows its own flyout. No other process is touched.
unsafe fn on_volume_key(key: &KBDLLHOOKSTRUCT, wp: WPARAM) -> bool {
    // Only Azr's own tagged keys are skipped. Laptop hotkey tools (e.g. Lenovo
    // FnHotkeyUtility) re-inject volume keys, so injected keys must be handled too,
    // otherwise Windows still shows its own flyout.
    if key.dwExtraInfo == KEY_MASK_TAG {
        return false;
    }
    let bit = vol_bit(key.vkCode);
    if is_up(wp) {
        // Only a key-up whose key-down we swallowed (Windows never saw the down).
        return VOL_SWALLOWED.fetch_and(!bit, Ordering::Relaxed) & bit != 0;
    }
    // Games keep the volume keys and Windows' popup: release them as soon as
    // the game is no longer foreground, without waiting for fullscreen hysteresis.
    let game = crate::fullscreen::game_blocks_hud();
    let action = keys::volume_key_action(key.vkCode, HUD_CUSTOM.load(Ordering::Relaxed), game);
    if action == KeyAction::PassThrough {
        VOL_SWALLOWED.fetch_and(!bit, Ordering::Relaxed); // stale bit from a lost key-up
        return false;
    }
    if VOL_SWALLOWED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        // First press only: the HUD logs it on the UI thread (no file IO on the hook).
        VOL_KEY_SEEN.store(true, Ordering::Relaxed);
    }
    match action {
        KeyAction::Step(n) => {
            let device = azr_platform::audio::latest();
            let (base, _) = keys::shown_volume(asked_level(), device.level, device.muted);
            let next = keys::stepped_level(base, n);
            crate::services::set_volume(next);
            LAST_LEVEL.store(next.to_bits(), Ordering::Relaxed);
            LAST_LEVEL_AT.store(epoch_ms(), Ordering::Relaxed);
        }
        KeyAction::ToggleMute => crate::services::toggle_mute(),
        KeyAction::PassThrough => {}
    }
    crate::hud::poke_volume();
    true
}

fn key_down(vk: i32) -> bool {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        GetAsyncKeyState(vk) < 0
    }
}

fn win_down() -> bool {
    key_down(VK_LWIN as i32) || key_down(VK_RWIN as i32)
}

/// Runs on the hook thread. Win+A / Win+V / Ctrl+Win+V: swallow the key, ask the UI thread
/// to open Azr's panel, and mask the Win release so Start does not open.
unsafe fn on_win_combo(key: &KBDLLHOOKSTRUCT, wp: WPARAM) -> bool {
    if key.dwExtraInfo == KEY_MASK_TAG || key.flags.contains(LLKHF_INJECTED) {
        return false;
    }
    let bit = match key.vkCode {
        keys::VK_A => 1,
        keys::VK_V => 2,
        keys::VK_P => 4,
        keys::VK_X => 8,
        _ => return false,
    };
    if is_up(wp) {
        return COMBO_SWALLOWED.fetch_and(!bit, Ordering::Relaxed) & bit != 0;
    }
    let combo = keys::win_combo_action(
        key.vkCode,
        win_down(),
        Mods {
            ctrl: key_down(0x11),
            alt: key_down(0x12),
            shift: key_down(0x10),
        },
        ComboCfg {
            win_a_cc: WIN_A_CC.load(Ordering::Relaxed),
            win_v_azr: WIN_V_AZR.load(Ordering::Relaxed),
            win_p_azr: WIN_P_AZR.load(Ordering::Relaxed),
            win_x_azr: WIN_X_AZR.load(Ordering::Relaxed),
        },
        keys::left_to_windows(
            key.vkCode,
            crate::fullscreen::exclusive(),
            crate::fullscreen::active(),
        ),
    );
    if combo == Combo::None {
        COMBO_SWALLOWED.fetch_and(!bit, Ordering::Relaxed); // stale bit from a lost key-up
        return false;
    }
    if COMBO_SWALLOWED.fetch_or(bit, Ordering::Relaxed) & bit != 0 {
        return true; // auto-repeat: keep swallowing, open only once
    }
    launchpad::mask_key();
    crate::hud::post_combo(combo);
    true
}

/// Ctrl+Shift released or Alt+Z: UniKey/EVKey may have switched V/E.
fn input_switch_key(vk: u32, up: bool) -> bool {
    // Cheap for every other key: no key state is read.
    azr_core::input_poll::may_switch_input(vk, up, true, true, true)
        && azr_core::input_poll::may_switch_input(
            vk,
            up,
            key_down(0x11),
            key_down(0x12),
            key_down(0x10),
        )
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let key = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let wanted = WANTED.load(Ordering::Relaxed);
        if key.vkCode == crate::caps_trace::VK_CAPITAL && !is_up(wp) {
            crate::caps_trace::pressed();
        }
        if input_switch_key(key.vkCode, is_up(wp)) {
            crate::menubar::hint_input();
        }
        if wanted & WIN_TAP != 0 && launchpad::on_key(key, wp) {
            return LRESULT(1);
        }
        if wanted & WIN_CHORD != 0
            && crate::shortcuts::on_win_chord(
                key.vkCode as u16,
                matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
                key.dwExtraInfo,
            )
        {
            return LRESULT(1);
        }
        if wanted & ALT_TAB != 0 && switcher::on_key(key, wp) {
            return LRESULT(1);
        }
        if wanted & VOLUME_KEYS != 0 && on_volume_key(key, wp) {
            return LRESULT(1);
        }
        if wanted & WIN_A != 0 && on_win_combo(key, wp) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_hook_is_left_alone_until_the_periodic_refresh() {
        assert!(!reinstall_due(Duration::from_secs(30), false));
        assert!(!reinstall_due(Duration::from_secs(119), false));
        assert!(reinstall_due(Duration::from_secs(120), false));
    }

    #[test]
    fn failed_install_is_retried_soon_but_not_in_a_tight_loop() {
        assert!(!reinstall_due(Duration::from_secs(1), true));
        assert!(reinstall_due(Duration::from_secs(5), true));
    }

    #[test]
    fn hook_thread_lives_only_while_a_hook_is_wanted() {
        assert!(!thread_needed(0));
        assert!(thread_needed(WIN_TAP));
        assert!(thread_needed(ALT_TAB));
        assert!(thread_needed(WIN_TAP | ALT_TAB));
        assert!(thread_needed(WIN_CHORD));
    }
}

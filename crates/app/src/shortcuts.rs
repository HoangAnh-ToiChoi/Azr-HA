use crate::prefs;
use azr_core::settings::Settings;
use azr_core::shortcuts::{Chord, Command, ALT, CTRL, SHIFT, WIN};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU16, AtomicU32, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, PostMessageW, WM_APP};

const BASE: i32 = 0xAB01;
const SPARE: i32 = 16;
pub const WM_CAPTURED: u32 = WM_APP + 177;

#[derive(Clone, Copy)]
struct Binding {
    id: i32,
    chord: Chord,
}

struct Controller {
    hwnd: HWND,
    bindings: [Option<Binding>; 3],
    windows_key: bool,
    last_requested: [Option<Chord>; 3],
}

thread_local! {
    static CONTROLLER: RefCell<Option<Controller>> = const { RefCell::new(None) };
}

static CAPTURE: AtomicIsize = AtomicIsize::new(0);
/// Win chords for the hook thread, one per command: `modifiers << 16 | key`, 0 = none.
static HOOK_CHORDS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static HOOK_TARGET: AtomicIsize = AtomicIsize::new(0);
/// The key of a Win chord whose press the hook took: its repeats and release go too.
static HOOK_HELD: AtomicU16 = AtomicU16::new(0);
static CONSUMED_KEY: AtomicU16 = AtomicU16::new(0);

fn effective(settings: &Settings, command: Command) -> Chord {
    settings.shortcuts[command.index()]
        .unwrap_or_else(|| command.default_chord(settings.launchpad_key))
}

impl Controller {
    fn bind(&mut self, command: Command, chord: Chord) -> bool {
        let index = command.index();
        let old = self.bindings[index];
        if old.is_some_and(|b| b.chord == chord) {
            return true;
        }
        let primary = BASE + index as i32;
        let id = if old.is_some_and(|b| b.id == primary) {
            primary + SPARE
        } else {
            primary
        };
        if chord.uses_hook() {
            // Windows keeps Win+Tab / Win+Space; the keyboard hook takes them instead.
            if let Some(old) = old {
                unsafe {
                    let _ = UnregisterHotKey(Some(self.hwnd), old.id);
                }
            }
            HOOK_TARGET.store(self.hwnd.0 as isize, Ordering::Relaxed);
            HOOK_CHORDS[index].store(
                u32::from(chord.modifiers) << 16 | u32::from(chord.key),
                Ordering::Relaxed,
            );
            self.bindings[index] = Some(Binding { id: primary, chord });
            sync_hook();
            return true;
        }
        unsafe {
            let modifiers = HOT_KEY_MODIFIERS(u32::from(chord.modifiers)) | MOD_NOREPEAT;
            if RegisterHotKey(Some(self.hwnd), id, modifiers, u32::from(chord.key)).is_err() {
                return false;
            }
            if let Some(old) = old.filter(|b| !b.chord.uses_hook()) {
                let _ = UnregisterHotKey(Some(self.hwnd), old.id);
            }
        }
        HOOK_CHORDS[index].store(0, Ordering::Relaxed);
        sync_hook();
        self.bindings[index] = Some(Binding { id, chord });
        true
    }

    fn sync_windows(&mut self, settings: &Settings) {
        let enabled =
            settings.launchpad_key == 1 && settings.shortcuts[Command::Launchpad.index()].is_none();
        if self.windows_key != enabled {
            crate::launchpad::bind_windows_key(self.hwnd, enabled);
            self.windows_key = enabled;
        }
    }
}

fn sync_hook() {
    if HOOK_CHORDS.iter().any(|c| c.load(Ordering::Relaxed) != 0) {
        crate::keyhook::enable(crate::keyhook::WIN_CHORD);
    } else {
        crate::keyhook::disable(crate::keyhook::WIN_CHORD);
    }
}

/// Runs on the hook thread: a Win chord bound to a command (Win+Tab for
/// Overview). Swallows it so Windows' own Task View or input switcher stays
/// shut, and runs the command as if its hotkey fired. Injected presses count:
/// a touchpad gesture set to a custom shortcut arrives that way.
pub(crate) unsafe fn on_win_chord(vk: u16, down: bool, extra: usize) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    if extra == crate::launchpad::KEY_MASK_TAG {
        return false;
    }
    if !down {
        return HOOK_HELD
            .compare_exchange(vk, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok();
    }
    let held = |vk: i32| GetAsyncKeyState(vk) < 0;
    let win = held(0x5B) || held(0x5C);
    if HOOK_HELD.load(Ordering::Relaxed) == vk {
        if win {
            return true; // auto-repeat
        }
        HOOK_HELD.store(0, Ordering::Relaxed); // its release was lost
    }
    // Settings is recording a shortcut, or the key it just recorded is still held.
    if CAPTURE.load(Ordering::Relaxed) != 0 || CONSUMED_KEY.load(Ordering::Relaxed) == vk {
        return false;
    }
    if !win {
        return false;
    }
    let modifiers = WIN
        | (if held(0x12) { ALT } else { 0 })
        | (if held(0x11) { CTRL } else { 0 })
        | (if held(0x10) { SHIFT } else { 0 });
    let Some(index) = HOOK_CHORDS.iter().position(|c| {
        let c = c.load(Ordering::Relaxed);
        c != 0
            && Chord {
                modifiers: (c >> 16) as u8,
                key: c as u16,
            }
            .held(vk, modifiers)
    }) else {
        return false;
    };
    HOOK_HELD.store(vk, Ordering::Relaxed);
    crate::launchpad::mask_key(); // the Win release must not open Start
    let _ = PostMessageW(
        Some(HWND(HOOK_TARGET.load(Ordering::Relaxed) as *mut _)),
        windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY,
        WPARAM((BASE + index as i32) as usize),
        LPARAM(0),
    );
    true
}

pub fn init(hwnd: HWND) {
    CONTROLLER.with(|slot| {
        *slot.borrow_mut() = Some(Controller {
            hwnd,
            bindings: [None; 3],
            windows_key: false,
            last_requested: [None; 3],
        });
    });
    sync();
}

pub fn sync() {
    let settings = prefs::get();
    CONTROLLER.with(|slot| {
        if let Some(controller) = slot.borrow_mut().as_mut() {
            for command in Command::ALL {
                let chord = effective(&settings, command);
                let previous = &mut controller.last_requested[command.index()];
                if previous.replace(chord) != Some(chord) {
                    let _ = controller.bind(command, chord);
                }
            }
            controller.sync_windows(&settings);
        }
    });
}

pub fn shutdown() {
    CONTROLLER.with(|slot| {
        if let Some(controller) = slot.borrow_mut().take() {
            for chord in &HOOK_CHORDS {
                chord.store(0, Ordering::Relaxed);
            }
            HOOK_HELD.store(0, Ordering::Relaxed);
            sync_hook();
            for binding in controller.bindings.into_iter().flatten() {
                unsafe {
                    let _ = UnregisterHotKey(Some(controller.hwnd), binding.id);
                }
            }
        }
    });
}

fn apply(next: Settings, command: Command) -> bool {
    let chord = effective(&next, command);
    if Command::ALL
        .into_iter()
        .any(|other| other != command && effective(&next, other) == chord)
    {
        return false;
    }
    let bound = CONTROLLER.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .is_some_and(|controller| controller.bind(command, chord))
    });
    if bound {
        prefs::update(|settings| {
            settings.shortcuts = next.shortcuts;
            settings.launchpad_key = next.launchpad_key;
        });
        sync();
    }
    bound
}

pub fn set(command: Command, chord: Option<Chord>) -> bool {
    let mut next = prefs::get();
    next.shortcuts[command.index()] = chord;
    apply(next, command)
}

pub fn set_launchpad_preset(key: u8) -> bool {
    let mut next = prefs::get();
    next.launchpad_key = key;
    next.shortcuts[Command::Launchpad.index()] = None;
    if key == 1 {
        prefs::update(|settings| {
            settings.launchpad_key = key;
            settings.shortcuts[Command::Launchpad.index()] = None;
        });
        sync();
        return true;
    }
    apply(next, Command::Launchpad)
}

pub fn invoke(id: i32) {
    let command = CONTROLLER.with(|slot| {
        let slot = slot.borrow();
        let controller = slot.as_ref()?;
        Command::ALL
            .into_iter()
            .find(|c| controller.bindings[c.index()].is_some_and(|binding| binding.id == id))
    });
    match command {
        Some(Command::Search) => crate::spotlight::toggle(),
        Some(Command::Launchpad) => crate::launchpad::toggle(),
        Some(Command::Overview) => crate::mission::toggle(),
        None => {}
    }
}

pub fn configured_label(command: Command) -> String {
    let settings = prefs::get();
    if command == Command::Launchpad
        && settings.launchpad_key == 1
        && settings.shortcuts[command.index()].is_none()
    {
        return prefs::tr("Windows key").to_owned();
    }
    effective(&settings, command).label()
}

pub fn active_label(command: Command) -> Option<String> {
    let settings = prefs::get();
    let active = CONTROLLER.with(|slot| {
        slot.borrow().as_ref().is_some_and(|c| {
            (command == Command::Launchpad && c.windows_key)
                || c.bindings[command.index()]
                    .is_some_and(|binding| binding.chord == effective(&settings, command))
        })
    });
    active.then(|| configured_label(command))
}

pub fn begin_capture(hwnd: HWND) {
    CAPTURE.store(hwnd.0 as isize, Ordering::Relaxed);
}

pub fn end_capture(hwnd: HWND) {
    let _ = CAPTURE.compare_exchange(hwnd.0 as isize, 0, Ordering::Relaxed, Ordering::Relaxed);
}

pub fn capture_key(vk: u16, down: bool, alt: bool, ctrl: bool, shift: bool, win: bool) -> bool {
    if !down
        && CONSUMED_KEY
            .compare_exchange(vk, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        return true;
    }
    if down && CONSUMED_KEY.load(Ordering::Relaxed) == vk {
        return true;
    }
    let window = CAPTURE.load(Ordering::Relaxed);
    if window == 0 || window != (unsafe { GetForegroundWindow() }.0 as isize) {
        return false;
    }
    // Win is a modifier like Ctrl: Windows must see both its press and release.
    if azr_core::shortcuts::is_modifier_key(vk) || !down {
        return false;
    }
    CONSUMED_KEY.store(vk, Ordering::Relaxed);
    if win {
        unsafe {
            crate::launchpad::mask_key(); // the Win release must not open Start
        }
    }
    let modifiers = (if win { WIN } else { 0 })
        | (if alt { ALT } else { 0 })
        | (if ctrl { CTRL } else { 0 })
        | (if shift { SHIFT } else { 0 });
    unsafe {
        let _ = PostMessageW(
            Some(HWND(window as *mut _)),
            WM_CAPTURED,
            WPARAM(vk as usize),
            LPARAM(modifiers as isize),
        );
    }
    true
}

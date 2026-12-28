//! macOS-style mouse pointer: carries out `azr_core::pointer`. The swap (10 to
//! 40 ms) runs off the interface thread. Windows draws the pointer; Azr has no
//! window or timer for it.

use azr_core::pointer::{shape, side, Action, Look, Over, Pointer, Scene, Shape};
use azr_core::pointer_art::{resource, Kind};
use azr_platform::{cursors, log};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A new resolution is left alone this long before the pointer is drawn again.
const SETTLE: Duration = Duration::from_secs(1);

struct State {
    pointer: Pointer,
    changed: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// One swap at a time; only the newest asked for is done.
static SWAP: Mutex<()> = Mutex::new(());
static NEWEST: AtomicU64 = AtomicU64::new(0);
static LEAVING: AtomicBool = AtomicBool::new(false);
/// Swaps in a row that Windows did not take in full.
static FAILED: AtomicU32 = AtomicU32::new(0);
const RETRIES: u32 = 3;
/// The open and the closed hand, 0 while Windows' own pointers are in use.
static HANDS: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
/// The hands before those: one may still be on screen, so freed a swap later.
static OLD_HANDS: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];

/// The pictures now in place of Windows' own, and the closed hand; `None` while
/// Windows' own are in use.
static IN_USE: Mutex<Option<Vec<(u32, Vec<u8>)>>> = Mutex::new(None);

/// Shows `kind` where apps show the arrow or the hand (`selecting`); `None`
/// puts those two back.
pub fn everywhere(kind: Option<Kind>) {
    let _one = SWAP.lock().unwrap_or_else(|e| e.into_inner());
    if LEAVING.load(Ordering::SeqCst) {
        return;
    }
    let set = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(set) = set.as_ref() else { return };
    let picture = |k: Kind| {
        let id = k.system_id();
        set.iter().find(|(i, _)| *i == id).map(|(_, b)| b.clone())
    };
    let pointers: Vec<_> = [Kind::Arrow, Kind::Hand]
        .into_iter()
        .filter_map(|k| Some((k.system_id(), picture(kind.unwrap_or(k))?)))
        .collect();
    cursors::put(&pointers);
}

/// Whether Azr's own pointers are in place.
pub fn in_use() -> bool {
    IN_USE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn set_hands(new: [isize; 2]) {
    for ((now, old), new) in HANDS.iter().zip(&OLD_HANDS).zip(new) {
        let before = now.swap(new, Ordering::SeqCst);
        if before != 0 {
            cursors::free(old.swap(before, Ordering::SeqCst));
        }
    }
}

fn flag() -> std::path::PathBuf {
    crate::paths::config_dir().join("cursors_replaced.flag")
}

pub fn init() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        pointer: Pointer::new(cursors::flagged(&flag())),
        changed: None,
    });
    cursors::watch(may_be_reset);
    crate::selecting::init();
}

/// Windows may have put its own pointers back.
pub fn may_be_reset() {
    if let Some(s) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.pointer.may_be_reset();
        s.changed = Some(Instant::now());
    }
}

/// Called from the fullscreen poll; costs a comparison unless something changed.
pub fn tick(game: bool, busy: bool) {
    let p = crate::prefs::get();
    let action = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = state.as_mut() else {
            return;
        };
        if s.changed.is_some_and(|at| at.elapsed() >= SETTLE) {
            s.changed = None;
        }
        let now = Scene {
            game,
            unsettled: busy || s.changed.is_some(),
        };
        let look = Look {
            color: p.pointer_color,
            percent: p.pointer_size,
        };
        s.pointer.step(p.pointer_mac, look, now)
    };
    let Some(action) = action else {
        return;
    };
    let mine = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let t = Instant::now();
        // Painting is the slow part and touches nothing: do it before asking
        // whether the swap is still wanted.
        let drawn = match action {
            Action::Draw(look) => Some((look, paint(look), hands(look))),
            Action::GiveBack => None,
        };
        let painted = t.elapsed().as_millis();
        let _one = SWAP.lock().unwrap_or_else(|e| e.into_inner());
        if LEAVING.load(Ordering::SeqCst) || NEWEST.load(Ordering::SeqCst) != mine {
            return;
        }
        let t = Instant::now();
        let what = match drawn {
            None => {
                cursors::restore(&flag());
                set_hands([0, 0]);
                *IN_USE.lock().unwrap_or_else(|e| e.into_inner()) = None;
                "Windows".to_string()
            }
            Some(_) if crate::fullscreen::gamemode::active() => {
                // The game started meanwhile; drawn once it is over.
                may_be_reset();
                "left alone, a game started".to_string()
            }
            Some((look, mut set, hands)) => {
                let done = cursors::replace(&flag(), &set);
                set_hands([0, 1].map(|i: usize| cursors::make(&hands[i])));
                if done == set.len() {
                    FAILED.store(0, Ordering::Relaxed);
                } else if FAILED.fetch_add(1, Ordering::Relaxed) < RETRIES {
                    may_be_reset();
                }
                let all = set.len();
                let [_, fist] = hands;
                set.push((Kind::Fist.system_id(), fist));
                // None taken: still Windows' own, and nothing to put back.
                *IN_USE.lock().unwrap_or_else(|e| e.into_inner()) = (done > 0).then_some(set);
                format!(
                    "{} {}% {done}/{all} painted ms={painted}",
                    look.color.key(),
                    look.percent,
                )
            }
        };
        log::line(
            "pointer",
            &format!("{what} game={game} ms={}", t.elapsed().as_millis()),
        );
    });
}

fn paint(look: Look) -> Vec<(u32, Vec<u8>)> {
    let px = side(cursors::base_size(), cursors::primary_dpi(), look.percent);
    Kind::ALL
        .iter()
        .map(|k| (k.system_id(), resource(*k, look.color, px)))
        .collect()
}

fn hands(look: Look) -> [Vec<u8>; 2] {
    let px = side(cursors::base_size(), cursors::primary_dpi(), look.percent);
    Kind::OWN.map(|k| resource(k, look.color, px))
}

/// Azr is going away: Windows gets its pointers back before it does.
pub fn release() {
    LEAVING.store(true, Ordering::SeqCst);
    // Never wait for good: a panic inside a swap ends up here too.
    let mut held = None;
    for _ in 0..20 {
        held = SWAP.try_lock().ok();
        if held.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if cursors::flagged(&flag()) {
        cursors::restore(&flag());
        log::line("pointer", "Windows (Azr closes)");
    }
    drop(held);
}

/// Whether Azr's windows pick their own pointer (`over`); they then answer
/// WM_SETCURSOR themselves, or the arrow would flicker back.
pub fn hand_enabled() -> bool {
    crate::prefs::get().pointer_hand
}

/// The pointer for what the mouse is over, called on mouse moves and presses.
/// Without Azr's own set the pictures are Windows' and nothing opens or closes.
pub fn over(what: Over, held: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadCursorW, SetCursor, HCURSOR, IDC_ARROW, IDC_HAND,
    };
    if !hand_enabled() {
        return;
    }
    let own = match shape(what, held) {
        Shape::Open => HANDS[0].load(Ordering::SeqCst),
        Shape::Fist => HANDS[1].load(Ordering::SeqCst),
        _ => 0,
    };
    let plain = if what == Over::App {
        IDC_HAND
    } else {
        IDC_ARROW
    };
    unsafe {
        if own != 0 {
            SetCursor(Some(HCURSOR(own as *mut _)));
        } else if let Ok(shape) = LoadCursorW(None, plain) {
            SetCursor(Some(shape));
        }
    }
}

//! Mac-style dots over the window buttons of the app in front. The rules and
//! the picture are in `azr_core::window_dots`. Asking an app where its buttons
//! are waits for that app, so all of this lives on a thread of its own; the
//! window events only post a message to it.

use azr_core::window_buttons as drawn;
use azr_core::window_dots::{self as rule, Act, Button, FullBy, Place};
use azr_platform::log;
use azr_platform::wins::snapshot::Shot;
use azr_platform::wins::{caption, focus, full_screen, overlap, park, tracker};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_F11, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "window_dots_behind.rs"]
mod behind;

const WM_LOOK: u32 = WM_APP + 160;
const WM_MOVED: u32 = WM_APP + 161;
const WM_COMING: u32 = WM_APP + 162;
const WM_ORDER: u32 = WM_APP + 163;
const WM_BEHIND: u32 = WM_APP + 164;
const WM_MENU_FULL: u32 = WM_APP + 165;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Asks again shortly after a change; `T_CHECK` is only a comparison.
const T_AGAIN: usize = 1;
const T_CHECK: usize = 2;
const CHECK_MS: u32 = 1_000;
/// Only while a window Azr put in full screen is in front.
const T_PEEK: usize = 3;
const PEEK_MS: u32 = 120;
/// Asking an app for longer than this is noted in the log.
const SLOW_MS: u128 = 8;
/// Only right after a switch (`rule::ORDER_CHECKS`).
const T_ORDER: usize = 4;
/// An app needs a moment to fill the screen.
const FILLING: Duration = Duration::from_millis(1_500);

static COVER: AtomicIsize = AtomicIsize::new(0);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
/// A move is already waiting: a drag sends more than one per picture.
static MOVE_WAITING: AtomicBool = AtomicBool::new(false);
static ORDER_WAITING: AtomicBool = AtomicBool::new(false);
static BEHIND_WAITING: AtomicBool = AtomicBool::new(false);
/// Shared with the threads that picture windows for the queue (`dress`).
static KNOWN: Mutex<Vec<Place>> = Mutex::new(Vec::new());

/// A window Azr put in full screen.
struct Full {
    window: isize,
    since: Instant,
    /// How it was; `None` for an app with a full screen of its own.
    before: Option<full_screen::Before>,
}

/// The expected window once it has been in front.
static ARRIVED: AtomicIsize = AtomicIsize::new(0);
static LEFT: Mutex<Option<(isize, Instant)>> = Mutex::new(None);
static FULL: Mutex<Vec<Full>> = Mutex::new(Vec::new());
/// On its way to the main screen, with its place there: (window, frame, when).
type Coming = (isize, (i32, i32, i32, i32), Instant);
static COMING: Mutex<Option<Coming>> = Mutex::new(None);

fn full() -> MutexGuard<'static, Vec<Full>> {
    FULL.lock().unwrap_or_else(|e| e.into_inner())
}

fn expected() -> MutexGuard<'static, Option<Coming>> {
    COMING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Azr put this window in full screen and it still is.
fn is_full(window: isize) -> bool {
    full().iter().any(|f| {
        f.window == window
            && (f.since.elapsed() < FILLING || overlap::foreground_fullscreen(window))
    })
}

/// Azr took this window's title bar and stretched it over the screen.
pub fn stretched(window: isize) -> bool {
    full_kind(window) == FullBy::Frame && is_full(window)
}

/// How this window got its full screen.
fn full_kind(window: isize) -> FullBy {
    let own = full()
        .iter()
        .any(|f| f.window == window && f.before.is_none());
    if own {
        FullBy::Key
    } else {
        FullBy::Frame
    }
}

/// Azr took this window's title bar, but it no longer fills the screen:
/// another resolution, a screen unplugged, or something moved it.
fn is_stranded(window: isize) -> bool {
    let taken = full()
        .iter()
        .any(|f| f.window == window && f.before.is_some());
    taken && caption::on_screen(window) && !is_full(window)
}

fn full_file() -> std::path::PathBuf {
    crate::paths::config_dir().join("full_screen.txt")
}

fn save_full() {
    let before: Vec<_> = full().iter().filter_map(|f| f.before).collect();
    full_screen::save(&full_file(), &before);
}

fn known() -> MutexGuard<'static, Vec<Place>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The dots on screen. The buttons are measured from the window's top right
/// corner, which stays valid while the window moves or grows.
struct Cover {
    frame: (i32, i32, i32, i32),
    place: Place,
}

impl Cover {
    fn at(&self) -> (i32, i32) {
        (
            self.frame.2 - self.place.from_right,
            self.frame.1 + self.place.from_top,
        )
    }
}

#[derive(Default)]
struct State {
    cover: Option<Cover>,
    hover: bool,
    pressed: Option<Button>,
    /// Looks since the last change (`rule::look_again_ms`).
    looks: usize,
    /// In full screen, without buttons of its own: the dots only peek out.
    peeking: bool,
    /// Regular checks since the title bar's color was read.
    checks: u32,
    blacks: rule::Blacks,
    /// Checks of the order left (`T_ORDER`).
    orders: u32,
    /// The window that says it has no buttons, and since when.
    denied: Option<(isize, Instant)>,
    /// Windows that turned out to have none: no dots on a guess any more, only
    /// once they tell where their buttons are.
    refused: Vec<isize>,
    /// Kept only while the dots are switched on.
    order_watch: Option<tracker::OrderWatch>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn init() {
    full_screen::recover(&full_file());
    let started = std::thread::Builder::new()
        .name("azr-window-dots".into())
        .spawn(|| {
            if let Err(e) = run() {
                log::line("dots", &format!("not started: {e}"));
            }
        });
    if started.is_ok() {
        tracker::install_fx(on_window_event);
    }
}

fn on_window_event(event: u32, hwnd: isize) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let target = TARGET.load(Ordering::Relaxed);
    // Shown: it may be a new window that gets no focus.
    if event == tracker::EV_LOCATION || (event == tracker::EV_SHOW && hwnd != target) {
        if !MOVE_WAITING.swap(true, Ordering::Relaxed) {
            post(WM_MOVED);
        }
    } else if event == tracker::EV_FOREGROUND || hwnd == target {
        post(WM_LOOK);
    } else if behind::has(hwnd) {
        look_behind();
    }
}

/// Called for every window that moves without the focus, helpers included.
fn on_move_behind(hwnd: isize) {
    let matters = behind::has(hwnd) || (caption::has_all_buttons(hwnd) && caption::on_screen(hwnd));
    if matters && !crate::fullscreen::is_game_window(focus::foreground()) {
        look_behind();
    }
}

fn look_behind() {
    if !BEHIND_WAITING.swap(true, Ordering::Relaxed) {
        post(WM_BEHIND);
    }
}

fn on_reorder() {
    if !ORDER_WAITING.swap(true, Ordering::Relaxed) {
        post(WM_ORDER);
    }
}

fn post(message: u32) {
    post_about(message, 0);
}

fn post_about(message: u32, window: isize) {
    let cover = COVER.load(Ordering::Relaxed);
    if cover != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(cover as *mut _)),
                message,
                WPARAM(window as usize),
                LPARAM(0),
            );
        }
    }
}

fn run() -> windows_core::Result<()> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("AzrWindowDots");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        behind::register(hi);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Azr-window-dots"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hi),
            None,
        )?;
        COVER.store(hwnd.0 as isize, Ordering::Relaxed);
        crate::prefs::listen(hwnd);
        settings_changed(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn settings_changed(hwnd: HWND) {
    let on = crate::prefs::get().window_dots;
    if ENABLED.swap(on, Ordering::Relaxed) == on {
        return;
    }
    let watch = on.then(|| tracker::OrderWatch::new(on_reorder));
    STATE.with_borrow_mut(|s| s.order_watch = watch);
    tracker::watch_moves_behind(on.then_some(on_move_behind as fn(isize)));
    if on {
        look(hwnd, true);
    } else {
        hide(hwnd);
        behind::clear();
        release_full_screens();
        known().clear();
    }
}

fn hide(hwnd: HWND) {
    TARGET.store(0, Ordering::Relaxed);
    STATE.with_borrow_mut(|s| {
        s.cover = None;
        s.hover = false;
        s.pressed = None;
        s.peeking = false;
    });
    unsafe {
        let _ = KillTimer(Some(hwnd), T_AGAIN);
        let _ = KillTimer(Some(hwnd), T_CHECK);
        let _ = KillTimer(Some(hwnd), T_PEEK);
        let _ = KillTimer(Some(hwnd), T_ORDER);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// Full screen is read off the window itself: `fullscreen`'s state ends a
/// moment late on purpose, and Windows' buttons would show meanwhile.
fn wanted(target: isize) -> bool {
    rule::shows(
        ENABLED.load(Ordering::Relaxed),
        crate::fullscreen::is_game_window(target),
        overlap::foreground_fullscreen(target)
            && !is_full(target)
            && !rule::just_left(left_full(), target),
        caption::on_screen(target),
    ) && !rule::keeps_its_buttons(&azr_platform::wins::enumerate::class_of_window(target))
}

/// The window to dress: the one in front. One of Azr's own panels in front
/// changes nothing, the app is still there behind it.
fn front() -> isize {
    let front = focus::foreground();
    if front != 0 && crate::topmost::is_own_window(front) {
        return TARGET.load(Ordering::Relaxed);
    }
    let seen = |w| caption::on_screen(w) && !park::is_parked(w);
    let front_seen = seen(front) && !focus::is_desktop(front);
    // Azr takes the title bar off a window it makes full screen.
    let dots = |w| caption::has_all_buttons(w) || is_full(w) || rule::knows(&known(), w);
    let from_top = caption::from_top()
        .filter(|&w| seen(w) && dots(w) && !crate::topmost::is_own_window(w))
        .map(|w| (w, caption::on_top(w)));
    let front = rule::before_user(front, front_seen, caption::flying(), from_top);
    let owner = caption::owner(front);
    if owner == 0 {
        return front;
    }
    let known = known();
    let dots = caption::has_all_buttons(front) || rule::knows(&known, front);
    let owner_known = rule::knows(&known, owner) && caption::on_screen(owner);
    rule::in_front(front, dots, owner, owner_known)
}

/// Asks the app where its buttons are. `Err`: it was too busy to answer.
fn measure(target: isize) -> Result<Option<Place>, ()> {
    let start = Instant::now();
    let place = measure_now(target);
    let ms = start.elapsed().as_millis();
    if ms >= SLOW_MS {
        log::line("dots", &format!("asked for {ms} ms hwnd={target}"));
    }
    place
}

fn measure_now(target: isize) -> Result<Option<Place>, ()> {
    let Some((left, top, right, bottom)) = caption::frame(target) else {
        return Ok(None);
    };
    let (scale, zoomed) = (caption::scale(target), caption::zoomed(target));
    // One question left without an answer ends the whole measurement.
    let silent = std::cell::Cell::new(false);
    let ask = |x: i32, y: i32| {
        if silent.get() || x <= left {
            return None;
        }
        caption::button_at(target, x, y).unwrap_or_else(|()| {
            silent.set(true);
            None
        })
    };
    let middle = top + (16.0 * scale) as i32;
    let row = rule::find_row(right, scale, |x| ask(x, middle));
    let told = row.and_then(|(l, r)| {
        let (t, b) = rule::find_height(middle, top, scale, |y| ask((l + r) / 2, y))?;
        let drawn = caption::drawn_buttons(target);
        let (l, t, r, b) = rule::covered((l, t, r, b), drawn, scale);
        let t = t.max(top);
        Some((l, t, r - l, b - t))
    });
    if silent.get() {
        return Err(());
    }
    // The app does not say. A dialog's lone close button is left alone.
    let own = || {
        let known = rule::recall(&known(), target, zoomed, scale)
            .cloned()
            // Its own dots lie on the buttons: no picture to be had.
            .or_else(|| behind::place(target))
            .filter(|p| p.drawn)
            .map(|p| found_at(&p));
        let f = known
            .or_else(|| (!covers(target)).then(|| read_buttons(target, right, top, scale))?)?;
        let area = (right - f.from_right, top + f.from_top, f.from_right, f.h);
        Some((area, f.grows))
    };
    let drawn = told.is_none();
    let told = told.map(|area| (area, caption::can_grow(target)));
    let Some(((l, t, w, h), grows)) = told.or_else(own) else {
        return Ok(None);
    };
    let before = rule::recall(&known(), target, zoomed, scale).map(|p| p.strip.clone());
    let strip = read_bar(target, (l, t), h, before.as_deref()).or(before);
    Ok(strip.map(|strip| Place {
        window: target,
        zoomed,
        scale,
        from_right: right - l,
        from_top: t - top,
        w,
        h,
        strip,
        drawn,
        size: (right - left, bottom - top),
        grows,
        maker: caption::process(target),
    }))
}

/// The title bar's color beside the buttons, top to bottom. `None`: something
/// else lies there, or the color `known` is better.
fn read_bar(window: isize, (x, y): (i32, i32), h: i32, known: Option<&[u32]>) -> Option<Vec<u32>> {
    let beside = x - 2;
    if !caption::seen_at(window, beside, y + h / 2) {
        return None;
    }
    let flying = caption::flying();
    let bar = caption::screen_picture(beside, y, 1, h).map(rule::plain_bar)?;
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let black_ms = STATE.with_borrow_mut(|s| s.blacks.read(window, rule::is_blank(&bar), now));
    rule::trusts_bar(&bar, known, flying || caption::flying(), black_ms).then_some(bar)
}

/// Every few regular checks: the title bar as it is now. A color read at a bad
/// moment would stay behind the dots for good.
fn refresh_bar(hwnd: HWND) {
    let due = STATE.with_borrow_mut(|s| {
        s.checks += 1;
        if s.checks < rule::BAR_CHECKS || s.peeking || s.pressed.is_some() {
            return None;
        }
        s.checks = 0;
        let c = s.cover.as_ref()?;
        Some((c.at(), c.place.clone()))
    });
    let Some((at, place)) = due.filter(|(_, p)| !is_full(p.window)) else {
        return;
    };
    let Some(bar) = read_bar(place.window, at, place.h, Some(&place.strip)) else {
        return;
    };
    if bar == place.strip {
        return;
    }
    if rule::is_blank(&place.strip) != rule::is_blank(&bar) {
        log::line(
            "dots",
            &format!("title bar was black or is now hwnd={}", place.window),
        );
    }
    for p in known().iter_mut() {
        if (p.window, p.zoomed, p.h) == (place.window, place.zoomed, place.h) {
            p.strip.clone_from(&bar);
        }
    }
    let same = STATE.with_borrow_mut(|s| {
        let c = s.cover.as_mut().filter(|c| c.place == place);
        c.map(|c| c.place.strip = bar).is_some()
    });
    if same {
        draw(hwnd);
    }
}

fn found_at(p: &Place) -> drawn::Found {
    drawn::Found {
        from_right: p.from_right,
        from_top: p.from_top,
        h: p.h,
        grows: p.grows,
    }
}

/// Its size is the one its buttons were last found in.
fn same_size(target: isize) -> bool {
    let size = caption::frame(target).map(|(l, t, r, b)| (r - l, b - t));
    known()
        .iter()
        .any(|p| p.window == target && Some(p.size) == size)
}

/// The dots of this window are on screen now.
fn covers(target: isize) -> bool {
    STATE.with_borrow(|s| s.cover.as_ref().is_some_and(|c| c.place.window == target))
}

/// Looks for the buttons in what the screen shows of the window's corner.
fn read_buttons(target: isize, right: i32, top: i32, scale: f32) -> Option<drawn::Found> {
    let (w, h) = (
        (drawn::WIDTH * scale) as i32,
        (drawn::HEIGHT * scale) as i32,
    );
    // Something lying over the corner would be read as the app's.
    let seen = [1, w / 2, w - 1]
        .iter()
        .all(|dx| caption::seen_at(target, right - dx - 1, top + h / 2));
    let picture = seen.then(|| caption::screen_picture(right - w, top, w, h))??;
    let found = drawn::find(&picture, w, scale)?;
    log::line("dots", &format!("buttons seen: {found:?} hwnd={target}"));
    Some(found)
}

/// Covers the buttons of the window in front. `fresh`: something just changed.
/// A window seen before is covered at once where its buttons were and asked a
/// moment later; asking first would show Windows' own buttons meanwhile.
fn look(hwnd: HWND, mut fresh: bool) {
    let target = front();
    let dressed = STATE.with_borrow(|s| s.cover.as_ref().map_or(0, |c| c.place.window));
    let coming = expected().map(|(window, _, at)| (window, at.elapsed().as_millis() as u64));
    if let Some((window, waited)) = coming {
        let was_here = ARRIVED.load(Ordering::Relaxed) == window;
        if !was_here && rule::waits_for(window, target, waited) {
            // Soon: it may never come.
            return look_again(hwnd, true, true);
        }
        if dressed == window && rule::settles(window, target, waited) {
            // Left again from now on, it is not waited for once more.
            ARRIVED.store(window, Ordering::Relaxed);
            return look_again(hwnd, true, true);
        }
        *expected() = None;
        // From on top of everything to right above their window.
        fresh = true;
    }
    if dressed != 0 && dressed != target {
        let seen = caption::on_screen(dressed) && !park::is_parked(dressed);
        let flying = caption::flying();
        if rule::stays(dressed, target, seen, flying) {
            // A flight is short: look again right after it.
            return look_again(hwnd, fresh || flying, true);
        }
    }
    STATE.with_borrow_mut(|s| {
        // A "no" from before another window was in front is out of date.
        s.denied = s.denied.filter(|(window, _)| *window == target);
    });
    let shows = target != 0 && wanted(target);
    match rule::step(ENABLED.load(Ordering::Relaxed), target, shows) {
        rule::Step::Dress => {}
        // Still loading, perhaps, or one window is handing over to the next.
        rule::Step::HideAndAsk => {
            hide(hwnd);
            TARGET.store(target, Ordering::Relaxed);
            return look_again(hwnd, fresh, false);
        }
        rule::Step::Hide => return hide(hwnd),
    }
    TARGET.store(target, Ordering::Relaxed);
    if is_stranded(target) {
        leave_full_screen(target);
        if TARGET.load(Ordering::Relaxed) != target {
            return look_again(hwnd, true, true);
        }
    }
    if is_full(target) {
        return look_full(hwnd, target, fresh);
    }
    if fresh {
        let (zoomed, scale) = (caption::zoomed(target), caption::scale(target));
        let refused = STATE.with_borrow(|s| s.refused.contains(&target));
        let mut place = rule::recall(&known(), target, zoomed, scale)
            .filter(|_| !refused)
            .cloned();
        if place.is_none() && !refused && caption::has_all_buttons(target) {
            let maker = caption::process(target);
            place = rule::borrow(&known(), target, maker, zoomed, scale);
        }
        if let Some(mut place) = place {
            // The app cannot be asked: see whether its buttons moved, while
            // they are still uncovered.
            if place.drawn && !covers(target) {
                if !same_size(target) {
                    behind::uncover(target);
                }
                let seen = caption::frame(target)
                    .and_then(|(_, top, right, _)| read_buttons(target, right, top, scale));
                if seen.is_some_and(|s| s != found_at(&place)) {
                    rule::forget(&mut known(), target);
                    return look(hwnd, false);
                }
            }
            place.zoomed = zoomed;
            show(hwnd, place);
            STATE.with_borrow_mut(|s| s.orders = rule::ORDER_CHECKS);
            unsafe {
                SetTimer(Some(hwnd), T_ORDER, rule::ORDER_MS, None);
            }
            look_again(hwnd, true, true);
            return;
        }
    }
    let measured = measure(target);
    // While the app was asked, another window may have arrived (`welcome`).
    if TARGET.load(Ordering::Relaxed) != target {
        return look_again(hwnd, true, true);
    }
    match measured {
        Ok(Some(place)) => {
            rule::remember(&mut known(), place.clone());
            STATE.with_borrow_mut(|s| {
                s.denied = None;
                s.refused.retain(|w| *w != target);
            });
            show(hwnd, place);
        }
        missed => {
            let same = same_size(target);
            let guessed = !rule::knows(&known(), target);
            let ends =
                !covers(target) || rule::gives_up(denied_ms(target, missed.is_ok()), same, guessed);
            if ends {
                if covers(target) && (same || guessed) {
                    refuse(target);
                }
                STATE.with_borrow_mut(|s| s.denied = None);
                hide(hwnd);
                TARGET.store(target, Ordering::Relaxed);
            }
        }
    }
    look_again(hwnd, fresh, true);
}

/// For how long the window has said it has no buttons. A dialog in front of it
/// switches them off, which says nothing.
fn denied_ms(target: isize, answered: bool) -> Option<u64> {
    let enabled = caption::enabled(target);
    STATE.with_borrow_mut(|s| {
        if !enabled {
            s.denied = None;
        }
        if !enabled || !answered {
            return None;
        }
        let since = match s.denied {
            Some((window, since)) if window == target => since,
            _ => Instant::now(),
        };
        s.denied = Some((target, since));
        Some(since.elapsed().as_millis() as u64)
    })
}

fn refuse(target: isize) {
    // Its pictures in the queue get no dots either.
    rule::forget(&mut known(), target);
    STATE.with_borrow_mut(|s| {
        s.refused
            .retain(|w| *w != target && caption::process(*w) != 0);
        s.refused.push(target);
    });
}

fn show(hwnd: HWND, place: Place) {
    let target = place.window;
    match caption::frame(target) {
        Some(frame) => {
            let (x, y) = put_on(hwnd, place, frame);
            caption::keep_above(hwnd, target, x, y);
        }
        None => hide(hwnd),
    }
}

/// Draws the dots for a window at `frame`; returns where they belong.
fn put_on(hwnd: HWND, place: Place, frame: (i32, i32, i32, i32)) -> (i32, i32) {
    let target = place.window;
    let cover = Cover { frame, place };
    let (x, y) = cover.at();
    let changed = STATE.with_borrow_mut(|s| {
        let before = s.cover.as_ref();
        if before.is_none_or(|c| c.place.window != target) {
            s.hover = false;
            s.pressed = None;
        }
        let changed = before.is_none_or(|c| c.place != cover.place || c.at() != (x, y));
        s.cover = Some(cover);
        changed
    });
    if changed {
        draw(hwnd);
    }
    unsafe {
        SetTimer(Some(hwnd), T_CHECK, CHECK_MS, None);
    }
    (x, y)
}

/// The window in front fills the screen because of Azr. An app that still
/// draws its buttons there is dressed as usual; the others have no title bar
/// left, and the dots come out at the top edge, as on a Mac.
fn look_full(hwnd: HWND, target: isize, fresh: bool) {
    let kind = full_kind(target);
    let done = STATE.with_borrow(|s| if fresh { 0 } else { s.looks });
    let asks = rule::asks_in_full_screen(kind, done);
    let place = if asks {
        measure(target).ok().flatten()
    } else {
        None
    };
    if TARGET.load(Ordering::Relaxed) != target {
        return look_again(hwnd, true, true);
    }
    if !asks {
        unsafe {
            let _ = KillTimer(Some(hwnd), T_AGAIN);
        }
        if kind == FullBy::Frame && covers(target) {
            // Asked often enough: what was found stays.
            return;
        }
    }
    if place.is_none() && !covers(target) {
        // The dots of the window before.
        hide(hwnd);
        TARGET.store(target, Ordering::Relaxed);
    }
    STATE.with_borrow_mut(|s| s.peeking = place.is_none());
    match place {
        Some(place) => show(hwnd, place),
        None => peek(hwnd),
    }
    unsafe {
        SetTimer(Some(hwnd), T_PEEK, PEEK_MS, None);
    }
    if asks {
        look_again(hwnd, fresh, true);
    }
}

fn peek(hwnd: HWND) {
    let target = TARGET.load(Ordering::Relaxed);
    if front() != target || !is_full(target) {
        unsafe {
            let _ = KillTimer(Some(hwnd), T_PEEK);
        }
        STATE.with_borrow_mut(|s| s.peeking = false);
        return look(hwnd, true);
    }
    let (shown, peeking) = STATE.with_borrow(|s| (s.cover.is_some(), s.peeking));
    if !peeking {
        return;
    }
    let scale = caption::scale(target);
    let place = rule::recall(&known(), target, false, scale).map(rule::floating);
    let size = place.as_ref().map_or((0, 0), |p| (p.w, p.h));
    let out = caption::pointer_from_corner(target).is_some_and(|at| rule::peeks(shown, at, size));
    if out && !shown {
        if let Some(place) = place {
            show(hwnd, place);
        }
    } else if !out && shown {
        STATE.with_borrow_mut(|s| s.cover = None);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// The window is back on the main screen, still under its flying picture.
/// Waits until the dots are there. Not for the UI thread.
pub fn arrived(window: isize) {
    if let Some(frame) = caption::frame(window) {
        expect(window, frame);
        let cover = COVER.load(Ordering::Relaxed);
        if ENABLED.load(Ordering::Relaxed) && cover != 0 {
            unsafe {
                let _ = SendMessageTimeoutW(
                    HWND(cover as *mut _),
                    WM_COMING,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    80,
                    None,
                );
            }
        }
    }
}

/// The window is about to appear at `rect` (left, top, width, height).
pub fn coming(window: isize, (x, y, w, h): (i32, i32, i32, i32)) {
    expect(window, (x, y, x + w, y + h));
    if ENABLED.load(Ordering::Relaxed) {
        post(WM_COMING);
    }
}

fn expect(window: isize, frame: (i32, i32, i32, i32)) {
    if ENABLED.load(Ordering::Relaxed) {
        ARRIVED.store(0, Ordering::Relaxed);
        *expected() = Some((window, frame, Instant::now()));
    }
}

/// Dresses the expected window before it is in front.
fn welcome(hwnd: HWND) {
    let Some((window, frame, _)) = *expected() else {
        return;
    };
    let bare = is_full(window) || crate::fullscreen::is_game_window(window);
    let (zoomed, scale) = (caption::zoomed(window), caption::scale(window));
    let place = rule::recall(&known(), window, zoomed, scale).cloned();
    let bare = bare || STATE.with_borrow(|s| s.refused.contains(&window));
    let Some(mut place) = place.filter(|_| !bare && front() != window) else {
        // Never seen, or there already: the usual way.
        *expected() = None;
        return look(hwnd, true);
    };
    place.zoomed = zoomed;
    let (x, y) = put_on(hwnd, place, frame);
    TARGET.store(window, Ordering::Relaxed);
    caption::place_ahead(hwnd, x, y);
    look_again(hwnd, true, true);
}

/// The dots as pixels to lay over a live picture of the window.
pub fn patch(window: isize) -> Option<azr_ui::gfx::Patch> {
    if !ENABLED.load(Ordering::Relaxed) || crate::fullscreen::is_game_window(window) {
        return None;
    }
    let (zoomed, scale) = (caption::zoomed(window), caption::scale(window));
    let place = rule::recall(&known(), window, zoomed, scale).cloned()?;
    Some(azr_ui::gfx::Patch {
        from_right: place.from_right.max(0) as u32,
        from_top: place.from_top.max(0) as u32,
        w: place.w.max(0) as u32,
        h: place.h.max(0) as u32,
        bgra: rule::paint(&rule::Look {
            w: place.w,
            h: place.h,
            scale: place.scale,
            strip: &place.strip,
            round: !zoomed,
            active: true,
            hover: false,
            pressed: None,
            grows: place.grows,
            full: false,
        }),
    })
}

fn enter_full_screen(window: isize) {
    let exe = caption::exe(window).unwrap_or_default();
    let before = match rule::full_by(&exe) {
        FullBy::Key => {
            // The key goes to whoever has the focus, perhaps a panel of Azr.
            if focus::foreground() != window {
                focus::force_foreground(window);
            }
            azr_platform::keys::chord(&[VK_F11.0]);
            None
        }
        FullBy::Frame => match full_screen::fill(window) {
            // Not allowed to: as large as it gets.
            None => return caption::press(window, Button::Maximize),
            before => before,
        },
    };
    {
        let mut full = full();
        full.retain(|f| f.window != window && f.before.as_ref().is_none_or(full_screen::is_same));
        full.push(Full {
            window,
            since: Instant::now(),
            before,
        });
    }
    save_full();
}

/// The window Azr took out of full screen last, and how long ago in ms.
fn left_full() -> Option<(isize, u64)> {
    let left = *LEFT.lock().unwrap_or_else(|e| e.into_inner());
    left.map(|(window, at)| (window, at.elapsed().as_millis() as u64))
}

/// Into full screen or out of it. The dots move along at once: hidden until
/// the change is over, they would leave Windows' own buttons bare.
fn switch_full_screen(hwnd: HWND, target: isize) {
    STATE.with_borrow_mut(|s| {
        s.hover = false;
        s.pressed = None;
        s.peeking = false;
    });
    unsafe {
        let _ = KillTimer(Some(hwnd), T_PEEK);
    }
    if is_full(target) {
        leave_full_screen(target);
    } else {
        enter_full_screen(target);
    }
    let (zoomed, scale) = (caption::zoomed(target), caption::scale(target));
    let known = rule::recall(&known(), target, zoomed, scale).cloned();
    let place = known.or_else(|| {
        STATE
            .with_borrow(|s| s.cover.as_ref().map(|c| c.place.clone()))
            .filter(|p| p.window == target)
    });
    // Another window may have arrived meanwhile (`welcome`).
    if let Some(mut place) = place.filter(|_| TARGET.load(Ordering::Relaxed) == target) {
        place.zoomed = zoomed;
        show(hwnd, place);
        draw(hwnd);
    }
    look_again(hwnd, true, true);
}

/// Full screen from the menu bar, for any window, dots or not. Done on this
/// module's thread: an app that hangs must not hold up the bar.
pub fn menu_full_screen(window: isize) {
    post_about(WM_MENU_FULL, window);
}

fn toggle_from_menu(window: isize) {
    // Knocked out of its full screen by something else, it still waits for the
    // title bar Azr took: filled again, that would be forgotten.
    let owed = full()
        .iter()
        .any(|f| f.window == window && f.before.is_some());
    if owed || is_full(window) {
        leave_full_screen(window);
    } else {
        enter_full_screen(window);
        if stretched(window) {
            crate::mainwin::notify_full_screen_hint();
        }
    }
    if ENABLED.load(Ordering::Relaxed) {
        post(WM_LOOK);
    }
}

fn leave_full_screen(window: isize) {
    *LEFT.lock().unwrap_or_else(|e| e.into_inner()) = Some((window, Instant::now()));
    let left = {
        let mut full = full();
        let at = full.iter().position(|f| f.window == window);
        at.map(|i| full.swap_remove(i))
    };
    match left {
        Some(Full {
            before: Some(before),
            ..
        }) => full_screen::give_back(&before),
        Some(_) if focus::foreground() == window && overlap::foreground_fullscreen(window) => {
            azr_platform::keys::chord(&[VK_F11.0]);
        }
        _ => {}
    }
    save_full();
}

/// Gives every window its title bar back, when the dots are turned off or Azr
/// ends. Apps in a full screen of their own can leave it themselves.
pub fn release_full_screens() {
    let all = std::mem::take(&mut *full());
    for before in all.iter().filter_map(|f| f.before.as_ref()) {
        full_screen::give_back(before);
    }
    save_full();
}

/// Puts the dots into a picture of a window, as they are on the window itself:
/// the picture that flies to the queue would show Windows' buttons.
pub fn dress(hwnd: isize, mut shot: Shot) -> Shot {
    let bare = crate::fullscreen::is_game_window(hwnd)
        || crate::fullscreen::on_window(HWND(hwnd as *mut _));
    if !ENABLED.load(Ordering::Relaxed) || bare || crate::stage::blank(&shot.bmp) {
        return shot;
    }
    let place = rule::recall(&known(), hwnd, caption::zoomed(hwnd), caption::scale(hwnd)).cloned();
    if let Some(place) = place {
        let size = (shot.bmp.w as usize, shot.bmp.h as usize);
        rule::stamp(&mut shot.bmp.bgra, size, (shot.rect.2, shot.rect.3), &place);
    }
    shot
}

/// `wanted`: only the app is missing its answer. In full screen nothing is
/// asked for long; leaving it sends an event.
fn look_again(hwnd: HWND, fresh: bool, wanted: bool) {
    let next = STATE.with_borrow_mut(|s| {
        s.looks = if fresh { 0 } else { s.looks.saturating_add(1) };
        let target = TARGET.load(Ordering::Relaxed);
        let lost = wanted && s.cover.is_none() && rule::knows(&known(), target);
        let denied = s.denied.is_some_and(|(window, _)| window == target);
        rule::ask_sooner(rule::look_again_ms(s.looks, lost), denied)
    });
    unsafe {
        match next {
            Some(ms) => {
                SetTimer(Some(hwnd), T_AGAIN, ms, None);
            }
            None => {
                let _ = KillTimer(Some(hwnd), T_AGAIN);
            }
        }
    }
}

fn draw(hwnd: HWND) {
    STATE.with_borrow(|s| {
        let Some(c) = &s.cover else { return };
        let full = is_full(c.place.window);
        let picture = rule::paint(&rule::Look {
            w: c.place.w,
            h: c.place.h,
            scale: c.place.scale,
            strip: &c.place.strip,
            round: !c.place.zoomed && !full,
            active: true,
            hover: s.hover,
            pressed: s.pressed,
            grows: c.place.grows || full,
            full,
        });
        let (x, y) = c.at();
        caption::show_picture(hwnd, (x, y, c.place.w, c.place.h), &picture);
    });
}

/// The window moved or changed size. The buttons keep their distance to its
/// corner; only maximizing or another screen's scale moves them. `moved`: an
/// event says so, it is not the regular check.
/// A window whose buttons are known has no dots although it could.
fn is_bare(window: isize, refused: &[isize]) -> bool {
    let known = rule::knows(&known(), window);
    known && !refused.contains(&window) && !is_full(window) && wanted(window)
}

fn follow(hwnd: HWND, moved: bool) {
    enum Next {
        Nothing,
        Look,
        /// Once the window has settled: it may have left full screen.
        LookSoon,
        Move(isize, i32, i32, bool),
    }
    let next = STATE.with_borrow_mut(|s| {
        let coming = expected().is_some();
        let Some(c) = s.cover.as_mut().filter(|_| !coming) else {
            return match moved {
                // Back from a video in full screen, say: its place is known.
                true if !coming && is_bare(front(), &s.refused) => Next::Look,
                true => Next::LookSoon,
                false => Next::Nothing,
            };
        };
        if s.peeking {
            return Next::Nothing;
        }
        if front() != c.place.window || !wanted(c.place.window) {
            return Next::Look;
        }
        let Some(frame) = caption::frame(c.place.window) else {
            return Next::Look;
        };
        if caption::zoomed(c.place.window) != c.place.zoomed
            || caption::scale(c.place.window) != c.place.scale
        {
            return Next::Look;
        }
        if frame == c.frame {
            let (x, y) = c.at();
            return match rule::is_buried(c.place.window, caption::above(hwnd)) {
                true => Next::Move(c.place.window, x, y, false),
                false => Next::Nothing,
            };
        }
        let resized = rule::resized(c.frame, frame);
        c.frame = frame;
        let (x, y) = c.at();
        Next::Move(c.place.window, x, y, resized)
    });
    match next {
        Next::Nothing => {}
        Next::Look => look(hwnd, true),
        Next::LookSoon => look_again(hwnd, true, true),
        Next::Move(target, x, y, resized) => {
            caption::keep_above(hwnd, target, x, y);
            if resized {
                look_again(hwnd, true, true);
            }
        }
    }
}

/// Windows may let the window rise a little after it is in front.
fn keep_order(hwnd: HWND) {
    let at = STATE.with_borrow_mut(|s| {
        s.orders = s.orders.saturating_sub(1);
        let c = s.cover.as_ref().filter(|_| s.orders > 0)?;
        Some((c.place.window, c.at()))
    });
    match at {
        Some((window, (x, y))) if expected().is_none() && front() == window => {
            caption::keep_above(hwnd, window, x, y);
        }
        Some(_) => {}
        None => unsafe {
            let _ = KillTimer(Some(hwnd), T_ORDER);
        },
    }
}

/// Changes the look under the pointer and draws only when it is different.
fn pointer(hwnd: HWND, hover: bool, pressed: Option<Button>) {
    let changed = STATE.with_borrow_mut(|s| {
        let changed = s.hover != hover || s.pressed != pressed;
        s.hover = hover;
        s.pressed = pressed;
        changed
    });
    if changed {
        draw(hwnd);
    }
}

fn dot(lp: LPARAM) -> Option<Button> {
    let (x, y) = point(lp);
    STATE.with_borrow(|s| {
        let c = s.cover.as_ref()?;
        (0..c.place.h)
            .contains(&y)
            .then(|| rule::dot_at(x, c.place.w, c.place.scale))?
    })
}

fn pressed() -> Option<Button> {
    STATE.with_borrow(|s| s.pressed)
}

fn track_leaving(hwnd: HWND) {
    let mut leave = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut leave);
    }
}

fn point(lp: LPARAM) -> (i32, i32) {
    (lp.0 as u16 as i16 as i32, (lp.0 >> 16) as u16 as i16 as i32)
}

/// What Windows' own button does. Full screen is not one of them.
fn press(act: Option<Act>, window: isize) {
    match act {
        Some(Act::Close) => caption::press(window, Button::Close),
        Some(Act::Minimize) => caption::press(window, Button::Minimize),
        Some(Act::Zoom) => caption::press(window, Button::Maximize),
        Some(Act::FullScreen) | None => {}
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let about_windows = match msg {
        WM_LOOK | WM_MOVED | WM_ORDER | WM_COMING | WM_BEHIND => true,
        crate::fullscreen::WM_FULLSCREEN => true,
        WM_TIMER => matches!(wp.0, T_AGAIN | T_CHECK),
        _ => false,
    };
    // Before the front dots leave a window it gets its own, and only after they
    // are on the next one that loses its own: neither is ever without.
    if about_windows && front() != TARGET.load(Ordering::Relaxed) {
        behind::sync(hwnd, behind::When::Now);
    }
    let done = on_message(hwnd, msg, wp, lp);
    if about_windows {
        let often = matches!(msg, WM_MOVED | WM_ORDER | WM_BEHIND);
        behind::sync(
            hwnd,
            if often {
                behind::When::Often
            } else if msg == WM_TIMER && wp.0 == T_CHECK {
                behind::checked()
            } else {
                behind::When::Now
            },
        );
    }
    done
}

unsafe fn on_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_BEHIND => {
            BEHIND_WAITING.store(false, Ordering::Relaxed);
            // A window without the focus may have moved in as the first one seen.
            if front() != TARGET.load(Ordering::Relaxed) {
                look(hwnd, true);
            }
        }
        WM_TIMER if behind::is_timer(wp.0) => behind::on_timer(hwnd, wp.0),
        WM_LOOK => look(hwnd, true),
        WM_MENU_FULL => toggle_from_menu(wp.0 as isize),
        WM_MOVED => {
            MOVE_WAITING.store(false, Ordering::Relaxed);
            follow(hwnd, true);
        }
        WM_ORDER => {
            ORDER_WAITING.store(false, Ordering::Relaxed);
            follow(hwnd, false);
        }
        WM_COMING => welcome(hwnd),
        crate::fullscreen::WM_FULLSCREEN => look(hwnd, true),
        WM_TIMER if wp.0 == T_PEEK => peek(hwnd),
        WM_TIMER if wp.0 == T_ORDER => keep_order(hwnd),
        WM_TIMER if wp.0 == T_AGAIN => look(hwnd, false),
        WM_TIMER if wp.0 == T_CHECK => {
            follow(hwnd, false);
            refresh_bar(hwnd);
        }
        crate::prefs::WM_PREFS => settings_changed(hwnd),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            track_leaving(hwnd);
            pointer(hwnd, true, pressed());
        }
        WM_MOUSELEAVE => pointer(hwnd, false, None),
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            pointer(hwnd, true, dot(lp));
        }
        WM_LBUTTONUP => {
            let down = pressed();
            let _ = ReleaseCapture();
            pointer(hwnd, true, None);
            // As with Windows' buttons: sliding off before letting go cancels.
            // A dialog switches its window off, buttons included.
            let target = TARGET.load(Ordering::Relaxed);
            let here = front() == target && caption::enabled(target);
            if let Some(button) = down.filter(|b| here && dot(lp) == Some(*b)) {
                let target = TARGET.load(Ordering::Relaxed);
                let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                let grows = STATE.with_borrow(|s| s.cover.as_ref().is_some_and(|c| c.place.grows));
                let act = rule::act(button, alt, grows, is_full(target));
                log::line("dots", &format!("{act:?} hwnd={target}"));
                match act {
                    Some(Act::FullScreen) => switch_full_screen(hwnd, target),
                    act => press(act, target),
                }
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

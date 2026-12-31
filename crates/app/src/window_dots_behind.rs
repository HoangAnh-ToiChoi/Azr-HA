//! Dots on the windows behind the one in front: grey as on a Mac, in color
//! under the pointer. Each window has a small cover of its own, so nothing has
//! to move from window to window. All on the thread of `window_dots`.

use super::*;
use std::cell::Cell;

const T_SOON: usize = 5;
const T_FADE: usize = 6;
/// Windows send more moves than the eye sees.
const GAP: Duration = Duration::from_millis(30);
/// Windows fades a title bar when the window loses the focus: its color is
/// read again this long after a change, as many times.
const FADE_MS: [u32; 2] = [700, 200];
const ASK_MS: u32 = rule::ASK_MS;

struct Behind {
    hwnd: HWND,
    cover: Cover,
    hover: bool,
    pressed: Option<Button>,
    /// What was above the window when Windows did not put the dots there.
    refused: Option<Option<isize>>,
    /// Windows left the dots over another app: better none.
    hidden: bool,
}

#[derive(Default)]
struct Covers {
    on: Vec<Behind>,
    /// Hidden, ready for the next window.
    spare: Vec<HWND>,
    /// Windows without an answer yet, how often they were asked and when.
    silent: Vec<(isize, u32, Instant)>,
    last: Option<Instant>,
    /// Regular checks since the colors were read.
    checks: u32,
    /// Readings of the title bars' colors still to come.
    fades: usize,
    /// Since when looks are counted, and how many there were.
    looks: Option<(Instant, u32)>,
}

thread_local! {
    static COVERS: RefCell<Covers> = RefCell::new(Covers::default());
    static BUSY: Cell<bool> = const { Cell::new(false) };
}
/// The windows with a cover, for the window events on another thread.
static DRESSED: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn dressed() -> MutexGuard<'static, Vec<isize>> {
    DRESSED.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn has(window: isize) -> bool {
    dressed().contains(&window)
}

pub(super) fn register(hi: HINSTANCE) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi,
            lpszClassName: w!("AzrWindowDotsBehind"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
    }
}

fn create() -> Option<HWND> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("AzrWindowDotsBehind"),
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
        )
        .ok()
    }
}

fn arm(main: HWND, timer: usize, ms: u32) {
    unsafe {
        SetTimer(Some(main), timer, ms, None);
    }
}

pub(super) fn is_timer(id: usize) -> bool {
    matches!(id, T_SOON | T_FADE)
}

pub(super) fn on_timer(main: HWND, timer: usize) {
    unsafe {
        let _ = KillTimer(Some(main), timer);
    }
    if timer == T_FADE {
        COVERS.with_borrow_mut(|c| c.fades = c.fades.saturating_sub(1));
        sync(main, When::Faded);
    } else if STATE.with_borrow(|s| s.cover.is_none()) {
        sync(main, checked());
    } else {
        sync(main, When::Now);
    }
}

/// What a regular check of the front window means for those behind it.
pub(super) fn checked() -> When {
    COVERS.with_borrow_mut(|c| {
        c.checks = (c.checks + 1) % rule::BAR_CHECKS;
        if c.checks == 0 && !c.on.is_empty() {
            When::Faded
        } else {
            When::Now
        }
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum When {
    Now,
    /// For events that come many at a time.
    Often,
    /// Reads the colors of the title bars again.
    Faded,
}

pub(super) fn clear() {
    COVERS.with_borrow_mut(|c| {
        while let Some(b) = c.on.pop() {
            retire(b.hwnd, &mut c.spare);
        }
        c.silent.clear();
    });
    dressed().clear();
}

fn retire(cover: HWND, spare: &mut Vec<HWND>) {
    unsafe {
        let _ = ShowWindow(cover, SW_HIDE);
    }
    spare.push(cover);
}

/// Where the dots of a window behind are.
pub(super) fn place(window: isize) -> Option<Place> {
    COVERS.with_borrow(|c| {
        let mut all = c.on.iter().map(|b| &b.cover.place);
        all.find(|p| p.window == window).cloned()
    })
}

/// Takes the dots off a window, so that its own buttons can be read.
pub(super) fn uncover(window: isize) {
    if take_off(window) {
        caption::wait_for_screen();
    }
}

fn take_off(window: isize) -> bool {
    let gone = COVERS.with_borrow_mut(|c| {
        let i = c.on.iter().position(|b| b.cover.place.window == window)?;
        let gone = c.on.swap_remove(i).hwnd;
        retire(gone, &mut c.spare);
        Some(())
    });
    dressed().retain(|w| *w != window);
    gone.is_some()
}

/// Gives every window seen behind the front one its dots, and takes them off
/// the others.
pub(super) fn sync(main: HWND, when: When) {
    // Asking an app where its buttons are can let another message in.
    if BUSY.replace(true) {
        return arm(main, T_SOON, GAP.as_millis() as u32);
    }
    sync_now(main, when);
    BUSY.set(false);
}

fn sync_now(main: HWND, when: When) {
    let fade = when == When::Faded;
    let front = front();
    if !ENABLED.load(Ordering::Relaxed) || (front != 0 && crate::fullscreen::is_game_window(front))
    {
        return clear();
    }
    // Between two windows: nothing to go by yet. A window of Azr in front (its
    // Settings) can stay for long: the windows behind it are looked after.
    if front == 0 && !crate::topmost::is_own_window(azr_platform::wins::focus::foreground()) {
        return arm(main, T_SOON, FADE_MS[1]);
    }
    let early = COVERS.with_borrow_mut(|c| {
        let early = when == When::Often && c.last.is_some_and(|t| t.elapsed() < GAP);
        if !early {
            c.last = Some(Instant::now());
        }
        early
    });
    if early {
        return arm(main, T_SOON, GAP.as_millis() as u32);
    }
    count_look();
    let coming = expected().as_ref().map_or(0, |c| c.0);
    let refused = STATE.with_borrow(|s| s.refused.clone());
    let seen = caption::from_top().filter(|&w| {
        caption::on_screen(w)
            && !park::is_parked(w)
            && !crate::topmost::is_own_window(w)
            && !refused.contains(&w)
            && (caption::has_all_buttons(w) || rule::knows(&known(), w))
            && !is_full(w)
            && wanted(w)
    });
    let windows = rule::behind(seen, front, coming, covers(front), has);
    let (mut changed, mut unanswered) = (false, false);
    COVERS.with_borrow_mut(|c| {
        let mut i = 0;
        while i < c.on.len() {
            if windows.contains(&c.on[i].cover.place.window) {
                i += 1;
            } else {
                let gone = c.on.swap_remove(i);
                retire(gone.hwnd, &mut c.spare);
                changed = true;
            }
        }
        c.silent.retain(|(w, ..)| windows.contains(w));
    });
    for window in windows {
        match dress(window, fade) {
            Dressed::Same => {}
            Dressed::Changed => changed = true,
            Dressed::NoAnswer => unanswered = true,
        }
    }
    COVERS.with_borrow_mut(|c| {
        *dressed() = c.on.iter().map(|b| b.cover.place.window).collect();
        if changed && !fade {
            c.fades = FADE_MS.len();
        }
        if c.fades > 0 {
            arm(main, T_FADE, FADE_MS[c.fades - 1]);
        }
        // Without dots on the front window nothing else looks regularly.
        let alone = !c.on.is_empty() && STATE.with_borrow(|s| s.cover.is_none());
        if unanswered || alone {
            arm(main, T_SOON, ASK_MS);
        }
    });
}

/// Something that wakes the dots without end shows up in the log.
fn count_look() {
    let busy = COVERS.with_borrow_mut(|c| {
        let (since, looks) = c.looks.get_or_insert_with(|| (Instant::now(), 0));
        *looks += 1;
        let seconds = since.elapsed().as_secs();
        if seconds < 5 {
            return None;
        }
        let busy = (*looks as u64 > seconds * 10).then_some((*looks, seconds));
        c.looks = None;
        busy
    });
    if let Some((looks, seconds)) = busy {
        log::line(
            "dots",
            &format!("looked behind {looks} times in {seconds} s"),
        );
    }
}

enum Dressed {
    Same,
    Changed,
    NoAnswer,
}

fn dress(window: isize, fade: bool) -> Dressed {
    let Some(frame) = caption::frame(window) else {
        return Dressed::Same;
    };
    let (zoomed, scale) = (caption::zoomed(window), caption::scale(window));
    let has_place = COVERS.with_borrow(|c| {
        c.on.iter().any(|b| {
            let p = &b.cover.place;
            p.window == window && p.zoomed == zoomed && p.scale == scale
        })
    });
    let place = if has_place {
        None
    } else {
        match place_for(window, zoomed, scale) {
            Ok(place) => Some(place),
            Err(asked) => {
                // Where its dots were is no longer right.
                take_off(window);
                return no_answer(window, asked);
            }
        }
    };
    // Out of the list while it is worked on: looking at the screen can let a
    // message through that comes back here.
    let taken = COVERS.with_borrow_mut(|c| {
        let at = c.on.iter().position(|b| b.cover.place.window == window);
        at.map(|i| c.on.swap_remove(i))
    });
    let new = place.is_some();
    let mut b = match (taken, place) {
        (Some(mut b), place) => {
            b.cover.place = place.unwrap_or(b.cover.place);
            b
        }
        (None, Some(place)) => {
            let spare = COVERS.with_borrow_mut(|c| c.spare.pop());
            let Some(hwnd) = spare.or_else(create) else {
                return Dressed::Same;
            };
            Behind {
                hwnd,
                cover: Cover { frame, place },
                hover: false,
                pressed: None,
                refused: None,
                hidden: false,
            }
        }
        (None, None) => return Dressed::Same,
    };
    let moved = b.cover.frame != frame;
    b.cover.frame = frame;
    let faded = (fade || new) && read_strip(&mut b.cover);
    if new || faded {
        draw(&b);
    }
    let own = b.hwnd.0 as isize;
    // Hidden, they come back once nothing lies over that corner any more.
    let place = if b.hidden {
        !apps_above(&b).any(|(_, there)| there)
    } else {
        new || moved || rule::lifts_again(caption::seen_above(window), own, b.refused)
    };
    if place {
        let (x, y) = b.cover.at();
        caption::place_above(b.hwnd, window, x, y);
        let above = caption::seen_above(window);
        b.refused = (above != Some(own)).then_some(above);
        b.hidden = false;
    }
    if !b.hidden && floats(&b) {
        let (x, y) = b.cover.at();
        caption::place_above(b.hwnd, window, x, y);
        if floats(&b) {
            b.hidden = true;
            unsafe {
                let _ = ShowWindow(b.hwnd, SW_HIDE);
            }
            log::line(
                "dots",
                &format!("hidden, they lay on another app hwnd={window}"),
            );
        }
    }
    COVERS.with_borrow_mut(|c| c.on.push(b));
    match new || moved {
        true => Dressed::Changed,
        false => Dressed::Same,
    }
}

fn floats(b: &Behind) -> bool {
    rule::floats(apps_above(b), b.hwnd.0 as isize)
}

/// What is above the window, nearest first, each with whether it is an app
/// lying where the dots are.
fn apps_above(b: &Behind) -> impl Iterator<Item = (isize, bool)> {
    let (x, y) = b.cover.at();
    let (right, bottom) = (x + b.cover.place.w, y + b.cover.place.h);
    let own = b.hwnd.0 as isize;
    caption::above(HWND(b.cover.place.window as *mut _)).map(move |w| {
        let there = w != own
            && caption::on_screen(w)
            && !crate::topmost::is_own_window(w)
            && caption::frame(w)
                .is_some_and(|(l, t, r, b)| l < right && x < r && t < bottom && y < b);
        (w, there)
    })
}

fn no_answer(window: isize, asked: bool) -> Dressed {
    COVERS.with_borrow_mut(|c| {
        let at = c.silent.iter().position(|(w, ..)| *w == window);
        let i = at.unwrap_or_else(|| {
            c.silent.push((window, 0, Instant::now()));
            c.silent.len() - 1
        });
        if asked {
            c.silent[i].1 += 1;
            c.silent[i].2 = Instant::now();
        }
        match c.silent[i].1 < rule::ASKS {
            true => Dressed::NoAnswer,
            false => Dressed::Same,
        }
    })
}

/// Where the buttons of a window are: known from before, as in another window
/// of the same app, or asked. `Err`: not known, and whether it was asked now.
fn place_for(window: isize, zoomed: bool, scale: f32) -> Result<Place, bool> {
    let place = rule::recall(&known(), window, zoomed, scale).cloned();
    if let Some(place) = place {
        return Ok(Place { zoomed, ..place });
    }
    if caption::has_all_buttons(window) {
        let maker = caption::process(window);
        let place = rule::borrow(&known(), window, maker, zoomed, scale);
        if let Some(place) = place {
            return Ok(place);
        }
    }
    let before = COVERS.with_borrow(|c| {
        let mut all = c.silent.iter();
        all.find(|(w, ..)| *w == window)
            .map(|(_, asked, at)| (*asked, at.elapsed().as_millis() as u64))
    });
    if !rule::asks_behind(before) {
        return Err(false);
    }
    let place = measure(window).ok().flatten().ok_or(true)?;
    rule::remember(&mut known(), place.clone());
    Ok(place)
}

/// The title bar as it is now, if it can be seen. True when it changed.
fn read_strip(cover: &mut Cover) -> bool {
    let (x, y) = cover.at();
    let place = &cover.place;
    let Some(strip) = read_bar(place.window, (x, y), place.h, Some(&place.strip)) else {
        return false;
    };
    let changed = strip != cover.place.strip;
    cover.place.strip = strip;
    changed
}

fn draw(b: &Behind) {
    let place = &b.cover.place;
    let picture = rule::paint(&rule::Look {
        w: place.w,
        h: place.h,
        scale: place.scale,
        strip: &place.strip,
        round: !place.zoomed,
        active: false,
        hover: b.hover,
        pressed: b.pressed,
        grows: place.grows,
        full: false,
    });
    let (x, y) = b.cover.at();
    caption::show_picture(b.hwnd, (x, y, place.w, place.h), &picture);
}

fn with<T>(hwnd: HWND, f: impl FnOnce(&mut Behind) -> T) -> Option<T> {
    COVERS.with_borrow_mut(|c| c.on.iter_mut().find(|b| b.hwnd == hwnd).map(f))
}

fn pointer(hwnd: HWND, hover: bool, pressed: Option<Button>) {
    with(hwnd, |b| {
        if (b.hover, b.pressed) != (hover, pressed) {
            (b.hover, b.pressed) = (hover, pressed);
            draw(b);
        }
    });
}

fn dot(hwnd: HWND, lp: LPARAM) -> Option<Button> {
    let (x, y) = point(lp);
    with(hwnd, |b| {
        let p = &b.cover.place;
        (0..p.h)
            .contains(&y)
            .then(|| rule::dot_at(x, p.w, p.scale))?
    })?
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // As on a Mac: the dots work without bringing their window to the front.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            track_leaving(hwnd);
            let down = with(hwnd, |b| b.pressed).flatten();
            pointer(hwnd, true, down);
        }
        WM_MOUSELEAVE => pointer(hwnd, false, None),
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            pointer(hwnd, true, dot(hwnd, lp));
        }
        WM_LBUTTONUP => {
            let down = with(hwnd, |b| b.pressed).flatten();
            let _ = ReleaseCapture();
            pointer(hwnd, true, None);
            let Some((window, grows)) = with(hwnd, |b| (b.cover.place.window, b.cover.place.grows))
            else {
                return LRESULT(0);
            };
            if let Some(button) = down.filter(|b| dot(hwnd, lp) == Some(*b)) {
                if caption::enabled(window) {
                    let act = rule::act(button, false, grows, false);
                    log::line("dots", &format!("behind: {act:?} hwnd={window}"));
                    press(act, window);
                }
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

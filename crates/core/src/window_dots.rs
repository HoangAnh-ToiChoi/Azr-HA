//! Three Mac-style dots over the window buttons of the app in front: where the
//! real buttons are, which dot is under the pointer, and the picture itself.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// The dots from left to right, as on a Mac.
pub const ORDER: [Button; 3] = [Button::Close, Button::Minimize, Button::Maximize];
/// The buttons of Windows from left to right.
const WINDOWS: [Button; 3] = [Button::Minimize, Button::Maximize, Button::Close];

/// All sizes at 100 %.
const DOT: f32 = 14.0;
/// Also how wide each dot is to the pointer.
const PITCH: f32 = 26.0;
const MARGIN: f32 = 13.0;
/// Room the three dots need, for windows with fewer buttons.
pub const ROOM: f32 = 82.0;
const CORNER: f32 = 8.0;
/// Distance between two questions to the app, and how far left to ask.
const STEP: f32 = 4.0;
const REACH: f32 = 200.0;
/// The buttons start this close to the window's edge, or they are not there.
const EDGE: f32 = 16.0;

/// The app is asked again this long after a change: it paints its title bar
/// in the active color a moment after it comes to the front, and a heavy one
/// takes a while to answer at all.
/// One that is still loading its data (Navicat) answers only after many seconds.
const LOOK_AGAIN_MS: [u32; 6] = [120, 500, 2_000, 4_000, 8_000, 16_000];

/// An app that had its dots and lost them: a dialog inside its window switches
/// the buttons off, and nothing tells Windows when that dialog closes.
const LOST_MS: u32 = 1_000;

/// Delay before the next look, `done` looks after the change. `lost`: this
/// window had dots before and has none now. None: enough, an app that never
/// answered is not asked for ever.
pub fn look_again_ms(done: usize, lost: bool) -> Option<u32> {
    LOOK_AGAIN_MS.get(done).copied().or(lost.then_some(LOST_MS))
}

/// Whether a look that found no buttons ends the dots of a window that had
/// them. An app too busy to answer (Chrome loading a page) still has its
/// buttons: taking the dots off would only bare them. One that says no is
/// believed soon after its window changed size, and otherwise when it keeps
/// saying so. `guessed`: a new window that never told its place; it says no
/// while it is still loading, too. `denied_ms`: for how long it has said no;
/// `None` when it gave no answer.
pub fn gives_up(denied_ms: Option<u64>, same_size: bool, guessed: bool) -> bool {
    let enough = match (guessed, same_size) {
        (true, _) => 2_000,
        (false, true) => 5_000,
        (false, false) => 100,
    };
    denied_ms.is_some_and(|ms| ms >= enough)
}

/// An app that says it has no buttons under its dots is asked every second
/// until that is settled, however long the next look is away.
pub fn ask_sooner(next: Option<u32>, denied: bool) -> Option<u32> {
    if denied {
        Some(next.unwrap_or(LOST_MS).min(LOST_MS))
    } else {
        next
    }
}

/// Where a window has its buttons, from its top right corner, and the title
/// bar's color beside them. Remembered so that a window that is maximized or
/// comes back is covered at once: asking the app takes too long, and Windows'
/// own buttons would show meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub window: isize,
    pub zoomed: bool,
    pub scale: f32,
    pub from_right: i32,
    pub from_top: i32,
    pub w: i32,
    pub h: i32,
    /// 0xRRGGBB, one per row.
    pub strip: Vec<u32>,
    /// Found in a picture (`window_buttons`), not told by the app. Not asked
    /// for again: a new picture would show the dots.
    pub drawn: bool,
    /// Width and height of the window then.
    pub size: (i32, i32),
    /// It has a maximize button. Without one the green dot is grey, as on a Mac.
    pub grows: bool,
    /// The process the window belongs to.
    pub maker: u32,
}

/// Places remembered: a window has up to two, normal and maximized.
const KNOWN: usize = 32;

pub fn remember(known: &mut Vec<Place>, place: Place) {
    known.retain(|p| (p.window, p.zoomed) != (place.window, place.zoomed));
    known.push(place);
    if known.len() > KNOWN {
        known.remove(0);
    }
}

/// The place for a window in its present state, else the one it has in the
/// other state: a few pixels off at most, until the app has been asked.
pub fn recall(known: &[Place], window: isize, zoomed: bool, scale: f32) -> Option<&Place> {
    let mut mine = known
        .iter()
        .rev()
        .filter(|p| p.window == window && p.scale == scale);
    let newest = mine.clone().next();
    mine.find(|p| p.zoomed == zoomed).or(newest)
}

/// A place for a window never seen before, from another one of the same
/// process: a new browser window has its buttons where the others have them,
/// and is too busy with its first page to be asked. Only a guess, so it has no
/// size: the app's first "no" ends it.
pub fn borrow(
    known: &[Place],
    window: isize,
    maker: u32,
    zoomed: bool,
    scale: f32,
) -> Option<Place> {
    let mut like = known
        .iter()
        .rev()
        .filter(|p| maker != 0 && p.maker == maker && p.scale == scale && !p.drawn);
    let newest = like.clone().next();
    like.find(|p| p.zoomed == zoomed).or(newest).map(|p| Place {
        window,
        zoomed,
        size: (0, 0),
        ..p.clone()
    })
}

/// The buttons moved: whatever was remembered of this window is wrong.
pub fn forget(known: &mut Vec<Place>, window: isize) {
    known.retain(|p| p.window != window);
}

pub fn knows(known: &[Place], window: isize) -> bool {
    known.iter().any(|p| p.window == window)
}

/// Draws the dots into a picture of the window (premultiplied BGRA, `w` x `h`)
/// over the buttons in it. `frame` is the size of the window pictured.
pub fn stamp(bgra: &mut [u8], (w, h): (usize, usize), frame: (i32, i32), place: &Place) {
    if w == 0 || h == 0 || frame.0 <= 0 || frame.1 <= 0 || bgra.len() < w * h * 4 {
        return;
    }
    let (sx, sy) = (frame.0 as f32 / w as f32, frame.1 as f32 / h as f32);
    let left = frame.0 - place.from_right;
    let beside = ((left as f32 / sx) as i32 - 1).clamp(0, w as i32 - 1) as usize;
    let at = |x: usize, y: usize| (y * w + x) * 4;
    // The title bar as pictured: its color may differ from the one remembered.
    let strip: Vec<u32> = (0..place.h.max(0))
        .map(|y| {
            let row = ((place.from_top + y) as f32 / sy).clamp(0.0, h as f32 - 1.0) as usize;
            let i = at(beside, row);
            u32::from_be_bytes([0, bgra[i + 2], bgra[i + 1], bgra[i]])
        })
        .collect();
    let strip = plain_bar(strip);
    let dots = paint(&Look {
        w: place.w,
        h: place.h,
        scale: place.scale,
        strip: &strip,
        round: false,
        active: true,
        hover: false,
        pressed: None,
        grows: place.grows,
        full: false,
    });
    for y in 0..h {
        let rows = (y as f32 * sy) as i32..((y + 1) as f32 * sy).ceil() as i32;
        if rows.end <= place.from_top || rows.start >= place.from_top + place.h {
            continue;
        }
        for x in beside + 1..w {
            let columns = (x as f32 * sx) as i32..((x + 1) as f32 * sx).ceil() as i32;
            let (mut sum, mut n) = ([0u32; 3], 0);
            for py in rows.clone() {
                for px in columns.clone() {
                    let (dx, dy) = (px - left, py - place.from_top);
                    if (0..place.w).contains(&dx) && (0..place.h).contains(&dy) {
                        let p = dots[(dy * place.w + dx) as usize];
                        sum = [0, 1, 2].map(|c| sum[c] + (p >> (c * 8) & 0xFF));
                        n += 1;
                    }
                }
            }
            if n == 0 {
                continue;
            }
            let i = at(x, y);
            // The picture's round corner stays.
            let alpha = bgra[i + 3] as u32;
            for c in 0..3 {
                bgra[i + c] = (sum[c] / n * alpha / 255) as u8;
            }
        }
    }
}

/// Windows' answer to "what is at this point" (`WM_NCHITTEST`).
pub fn from_hit(code: i32) -> Option<Button> {
    match code {
        8 => Some(Button::Minimize),
        9 => Some(Button::Maximize),
        20 => Some(Button::Close),
        _ => None,
    }
}

/// Windows that keep the buttons they draw themselves. The League of Legends
/// client has settings where others have maximize: under the dots it could not
/// be reached, and green blew the client up over the whole screen.
pub fn keeps_its_buttons(class: &str) -> bool {
    class == "RCLIENT"
}

/// Dots are drawn over a normal window in front, never over a game or anything
/// that fills the screen.
pub fn shows(enabled: bool, game: bool, fullscreen: bool, on_screen: bool) -> bool {
    enabled && !game && !fullscreen && on_screen
}

/// Whether signs of a game (Windows says "busy", no title bar) count for the
/// window in front. Not in a browser, and not in a window that Azr itself
/// stretched over the screen: taken for a game it would lose its dots, the way
/// out of full screen.
pub fn may_be_game(browser: bool, stretched: bool) -> bool {
    !browser && !stretched
}

/// What a look at the window in front leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Dress,
    /// No dots now, but look again shortly.
    HideAndAsk,
    Hide,
}

/// `front`: 0 when there is none, which Windows reports for a few
/// milliseconds while one window hands over to the next.
pub fn step(enabled: bool, front: isize, shows: bool) -> Step {
    match (enabled, front) {
        (false, _) => Step::Hide,
        (true, 0) => Step::HideAndAsk,
        _ if shows => Step::Dress,
        _ => Step::HideAndAsk,
    }
}

/// Whether the dots must be put above their window again. Browsers raise
/// their window for a new tab or a new size without telling anyone, and
/// neither its place nor the front window changes then.
/// `above`: the windows over the dots, nearest first.
pub fn is_buried(window: isize, above: impl IntoIterator<Item = isize>) -> bool {
    window != 0 && above.into_iter().any(|w| w == window)
}

/// The window changed size, not only its place: full screen, snapped, grown.
pub fn resized(before: (i32, i32, i32, i32), now: (i32, i32, i32, i32)) -> bool {
    (before.2 - before.0, before.3 - before.1) != (now.2 - now.0, now.3 - now.1)
}

/// First position from `hit` towards `miss` that is no longer the button.
fn edge(mut hit: i32, mut miss: i32, at: &mut impl FnMut(i32) -> Option<Button>) -> i32 {
    while (hit - miss).abs() > 1 {
        let mid = (hit + miss) / 2;
        if at(mid).is_some() {
            hit = mid;
        } else {
            miss = mid;
        }
    }
    hit
}

/// Left and right (exclusive) of the three buttons, going left from the
/// window's `right` edge. None unless all three are there, in Windows' order:
/// an app that draws its own buttons and does not say so keeps them.
pub fn find_row(
    right: i32,
    scale: f32,
    mut at: impl FnMut(i32) -> Option<Button>,
) -> Option<(i32, i32)> {
    let step = ((STEP * scale) as i32).max(1);
    let mut x = right - 1;
    while at(x).is_none() {
        x -= step;
        if x < right - (EDGE * scale) as i32 {
            return None;
        }
    }
    let end = edge(x, (x + step).min(right), &mut at) + 1;
    let mut want = WINDOWS.iter().rev();
    let mut now = None;
    loop {
        let seen = at(x);
        if seen != now {
            match seen {
                // The end, or the thin gap some windows have between two buttons.
                None if want.len() == 0 => break,
                None => {}
                Some(b) if want.next() == Some(&b) => now = seen,
                Some(_) => return None,
            }
        }
        x -= step;
        if x < right - (REACH * scale) as i32 {
            return None;
        }
    }
    Some((edge(x + step, x, &mut at), end))
}

/// Top and bottom (exclusive) of the button at height `y`, inside the window.
pub fn find_height(
    y: i32,
    top: i32,
    scale: f32,
    mut at: impl FnMut(i32) -> Option<Button>,
) -> Option<(i32, i32)> {
    at(y)?;
    let reach = (48.0 * scale) as i32;
    if at(y + reach).is_some() {
        return None;
    }
    let bottom = edge(y, y + reach, &mut at) + 1;
    Some((edge(y, top - 1, &mut at), bottom))
}

/// Left, top, right, bottom.
pub type Area = (i32, i32, i32, i32);

/// The area to cover: what the app `told` and what Windows has `drawn`. The
/// frame of a console answers for narrower buttons than it shows. Apps with
/// buttons of their own report a `drawn` area that is empty or elsewhere.
pub fn covered(told: Area, drawn: Option<Area>, scale: f32) -> Area {
    let near = |a: i32, b: i32| (a - b).abs() as f32 <= 6.0 * scale;
    match drawn {
        Some(d)
            if near(d.2, told.2)
                && d.0 <= told.0
                && told.0 - d.0 <= (EDGE * 3.0 * scale) as i32
                && d.1 <= told.1
                && d.3 > told.1 =>
        {
            (d.0, d.1, told.2, told.3.max(d.3))
        }
        _ => told,
    }
}

/// The window that dots are put right under, from all `above` the dressed one,
/// nearest first, each with whether it is visible. Apps keep hidden helpers
/// there (the one for typing, say), and Windows ignores a place next to those.
pub fn neighbour(above: impl IntoIterator<Item = (isize, bool)>) -> Option<isize> {
    let seen = above.into_iter().find(|(_, visible)| *visible);
    seen.map(|(window, _)| window)
}

/// Where the dots go among the windows of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Right under the window that is above the dressed one.
    Under,
    /// On top of the always-on-top windows.
    TopOfTopmost,
    /// On top of the ordinary windows, and no longer always on top.
    TopOfNormal,
}

/// An always-on-top app (Claude can be one) would hide dots of the ordinary
/// layer; an ordinary app must not lift its dots over always-on-top ones.
/// `above`: whether the window above is always on top, None without one.
pub fn layer(app_topmost: bool, above: Option<bool>) -> Layer {
    match (app_topmost, above) {
        (true, None) => Layer::TopOfTopmost,
        (false, None | Some(true)) => Layer::TopOfNormal,
        _ => Layer::Under,
    }
}

fn center(button: Button, w: f32, scale: f32) -> f32 {
    let from_right = ORDER.iter().rev().position(|b| *b == button).unwrap_or(0) as f32;
    w - (MARGIN + DOT / 2.0 + from_right * PITCH) * scale
}

/// The dot meant by a click at `x`: a bit beside it still counts, and the
/// outer corner is the green one. The empty part left of the dots does nothing.
pub fn dot_at(x: i32, w: i32, scale: f32) -> Option<Button> {
    let x = x as f32 + 0.5;
    if x > w as f32 {
        return None;
    }
    let half = PITCH / 2.0 * scale;
    ORDER
        .into_iter()
        .find(|b| (x - center(*b, w as f32, scale)).abs() <= half)
        .or_else(|| (x > center(ORDER[2], w as f32, scale)).then_some(ORDER[2]))
}

/// What a click on a dot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Close,
    Minimize,
    /// Into full screen, or out of it.
    FullScreen,
    /// Fill the desktop and keep the menu bar and the Dock.
    Zoom,
}

/// `alt`: the Option key is down. Green does what the button under it does,
/// maximize or restore; full screen, its job on a Mac, is on Alt. Yellow also works in full screen, unlike on
/// a Mac: a button that does nothing there leaves people stuck.
pub fn act(button: Button, alt: bool, grows: bool, full: bool) -> Option<Act> {
    match button {
        Button::Close => Some(Act::Close),
        Button::Minimize => Some(Act::Minimize),
        Button::Maximize if full => Some(Act::FullScreen),
        Button::Maximize if !grows => None,
        Button::Maximize if alt => Some(Act::FullScreen),
        Button::Maximize => Some(Act::Zoom),
    }
}

/// How a window is made to fill the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullBy {
    /// The app has a full screen of its own, on F11.
    Key,
    /// Azr takes the title bar off and gives the window the whole screen.
    Frame,
}

/// `exe`: the program's path or name.
pub fn full_by(exe: &str) -> FullBy {
    const F11: [&str; 9] = [
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "brave.exe",
        "opera.exe",
        "vivaldi.exe",
        "code.exe",
        "explorer.exe",
        "windowsterminal.exe",
    ];
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("");
    if F11.iter().any(|f| name.eq_ignore_ascii_case(f)) {
        FullBy::Key
    } else {
        FullBy::Frame
    }
}

/// In full screen the dots lie over the page. They only come out when the
/// pointer touches the top edge right where they are, and go as soon as it
/// leaves them: a page has buttons of its own there (YouTube's bell).
/// `pointer`: from the right and the top edge of the screen.
pub fn peeks(shown: bool, pointer: (i32, i32), size: (i32, i32)) -> bool {
    let (from_right, y) = pointer;
    let reach = if shown { size.1 } else { 2 };
    (0..=size.0).contains(&from_right) && (0..=reach).contains(&y)
}

/// Whether a window in full screen is asked for its buttons, `done` looks after
/// it got there. Asking takes the app's time just while it lays itself out
/// anew: an app in a full screen of its own (F11) has none to tell about, the
/// others are asked twice and then left in peace.
pub fn asks_in_full_screen(by: FullBy, done: usize) -> bool {
    by == FullBy::Frame && done < 2
}

/// The dots for a full screen: no buttons to cover, so no larger than needed.
pub fn floating(place: &Place) -> Place {
    let w = place.w.min((ROOM * place.scale) as i32);
    let h = place.h.min((FLOAT * place.scale) as i32);
    let strip = place.strip.iter().copied().take(h.max(0) as usize);
    Place {
        w,
        h,
        from_right: w,
        from_top: 0,
        strip: strip.collect(),
        ..place.clone()
    }
}
/// Height of the dots in full screen.
const FLOAT: f32 = 28.0;

/// A window on its way to the main screen is dressed before it is in front.
/// It has this long to get there.
const ARRIVE_MS: u64 = 900;

/// Whether the dots wait for the `coming` window, whatever is in front now.
pub fn waits_for(coming: isize, front: isize, waited_ms: u64) -> bool {
    coming != 0 && coming != front && waited_ms < ARRIVE_MS
}

/// It is in front, but the order to rise may still reach it (measured: up to
/// 100 ms later) and would put it over its dots: they stay on top this long.
const SETTLE_MS: u64 = 300;

pub fn settles(coming: isize, front: isize, waited_ms: u64) -> bool {
    coming != 0 && coming == front && waited_ms < SETTLE_MS
}

/// Azr took this window out of full screen a moment ago: what still says it
/// fills the screen is late (measured: over 100 ms), and the dots stay.
pub fn just_left(left: Option<(isize, u64)>, window: isize) -> bool {
    left.is_some_and(|(w, ago_ms)| w == window && ago_ms < ARRIVE_MS)
}

/// After a switch the order of dots and window is checked this often, so many
/// times, for windows that rise late.
pub const ORDER_MS: u32 = 15;
pub const ORDER_CHECKS: u32 = 12;

/// The window the user has before them. One opened by a script or an AI tool
/// often gets no focus: Windows leaves that with a window in the queue, off the
/// screen, or with the desktop (`front_seen` is false for both). Then it is the
/// first of the windows that can have dots, given from the top with "always on
/// top": one of those was there before, so it counts only when it is alone.
/// While a picture `flies` to or from the queue the focus is on its way too.
pub fn before_user(
    front: isize,
    front_seen: bool,
    flies: bool,
    mut from_top: impl Iterator<Item = (isize, bool)>,
) -> isize {
    if front == 0 || front_seen || flies {
        return front;
    }
    let Some((first, on_top)) = from_top.next() else {
        return front;
    };
    if !on_top {
        return first;
    }
    from_top.find(|(_, on_top)| !on_top).map_or(first, |w| w.0)
}

/// The window that counts as the one in front. A bubble or a dialog without the
/// three buttons (Chrome's "Restore pages?") takes the focus from the window
/// it belongs to, whose own buttons are still there to cover.
/// `owner_known`: that window's buttons have been found before.
pub fn in_front(front: isize, front_has_dots: bool, owner: isize, owner_known: bool) -> isize {
    if owner != 0 && !front_has_dots && owner_known {
        owner
    } else {
        front
    }
}

/// Whether the dots stay on the window they are on although another one, or
/// none, is in front: it is still seen while its picture takes off.
pub fn stays(dressed: isize, front: isize, still_seen: bool, flying: bool) -> bool {
    dressed != 0 && dressed != front && still_seen && (front == 0 || flying)
}

pub struct Look<'a> {
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    /// One color (0xRRGGBB) per row: the title bar just left of the buttons.
    pub strip: &'a [u32],
    /// The window has round corners (it is not maximized).
    pub round: bool,
    /// Its window is the one in front. The others have grey dots.
    pub active: bool,
    pub hover: bool,
    pub pressed: Option<Button>,
    pub grows: bool,
    /// The window fills the screen: the green sign points inwards.
    pub full: bool,
}

fn rgb(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 0xFF) as f32)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Distance from (x, y) to the segment a-b.
fn segment((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// Distance to the green sign: two filled triangles, towards the top left and
/// bottom right corners, or towards the middle to leave full screen.
fn arrows((x, y): (f32, f32), r: f32, full: bool) -> f32 {
    // Both are alike: the lower right one, a right angle cut off diagonally.
    let (x, y) = (x.abs(), y.abs());
    let cut = |k: f32| (x + y - k * r) * std::f32::consts::FRAC_1_SQRT_2;
    if full {
        (0.1 * r - x.min(y)).max(cut(0.75))
    } else {
        (x.max(y) - 0.5 * r).max(-cut(0.6))
    }
}

fn sign(button: Button, p: (f32, f32), r: f32, full: bool) -> f32 {
    let a = r * 0.52;
    let d = r * 0.40;
    let across = segment(p, (-a, 0.0), (a, 0.0));
    match button {
        Button::Minimize => across,
        // The two triangles lie in opposite quarters of the dot.
        Button::Maximize if p.0 * p.1 <= 0.0 => r,
        Button::Maximize => arrows(p, r, full),
        Button::Close => segment(p, (-d, -d), (d, d)).min(segment(p, (-d, d), (d, -d))),
    }
}

/// Colors closer than this in every channel are the same surface.
const SAME_BAR: u32 = 24;

/// The title bar's color per row, from one column of pixels beside the
/// buttons. Something lying on the bar there (the edge of an account picture)
/// has the bar above and below it; it would become a stripe behind the dots.
pub fn plain_bar(mut column: Vec<u32>) -> Vec<u32> {
    let near = |a: u32, b: u32| {
        [16, 8, 0]
            .iter()
            .all(|s| (a >> s & 0xFF).abs_diff(b >> s & 0xFF) < SAME_BAR)
    };
    let alike = |c: u32| column.iter().filter(|&&o| near(o, c)).count();
    let Some(bar) = column.iter().copied().max_by_key(|&c| alike(c)) else {
        return column;
    };
    let (Some(first), Some(last)) = (
        column.iter().position(|&c| near(c, bar)),
        column.iter().rposition(|&c| near(c, bar)),
    ) else {
        return column;
    };
    for c in &mut column[first..last] {
        if !near(*c, bar) {
            *c = bar;
        }
    }
    column
}

/// The picture, premultiplied 0xAARRGGBB, `w` x `h`.
/// A dot of a window that is not in front: a little off its title bar.
fn grey(bar: [f32; 3]) -> [f32; 3] {
    let light = bar.iter().sum::<f32>() / 3.0 > 127.0;
    mix(bar, [if light { 0.0 } else { 255.0 }; 3], 0.2)
}

/// The title bar's color is read again after this many regular checks: an app
/// may have been read while it was still painting, or change its theme.
pub const BAR_CHECKS: u32 = 3;
/// A title bar read as pure black for this long really is black.
const BLACK_MS: u64 = 1_500;

/// Nothing painted there: what the screen shows of a window still loading.
pub fn is_blank(bar: &[u32]) -> bool {
    bar.iter().all(|c| c & 0xFF_FFFF == 0)
}

/// Do a window's dots lie on another app instead of on their own window?
/// `above`: what is above the window, nearest first, each with whether it is an
/// app seen where the dots are. Under their window the dots harm nobody.
pub fn floats(above: impl IntoIterator<Item = (isize, bool)>, dots: isize) -> bool {
    let mut covered = false;
    for (w, app_there) in above {
        if w == dots {
            return covered;
        }
        covered |= app_there;
    }
    false
}

/// How long each window's title bar has been read as black.
#[derive(Default)]
pub struct Blacks(Vec<(isize, u64, u64)>);

impl Blacks {
    /// Not looked at for longer than this, the count starts over.
    const GAP_MS: u64 = 10_000;

    /// A reading at `now` (ms); returns for how long it has been black.
    pub fn read(&mut self, window: isize, black: bool, now: u64) -> u64 {
        let gap = |last: u64| now.saturating_sub(last) > Self::GAP_MS;
        self.0
            .retain(|(w, _, last)| !gap(*last) && (black || *w != window));
        if !black {
            return 0;
        }
        if let Some((_, since, last)) = self.0.iter_mut().find(|(w, ..)| *w == window) {
            *last = now;
            return now.saturating_sub(*since);
        }
        self.0.push((window, now, now));
        0
    }
}

/// Is the color just read the title bar's, or is the one known better?
/// `flying`: a picture of a window crosses the screen and may lie over it.
/// `black_ms`: for how long it has been read as black.
pub fn trusts_bar(read: &[u32], known: Option<&[u32]>, flying: bool, black_ms: u64) -> bool {
    match known {
        None => true,
        Some(_) if flying => false,
        Some(known) => !is_blank(read) || is_blank(known) || black_ms >= BLACK_MS,
    }
}

/// An app that does not say where its buttons are is asked so many times, with
/// this long in between. Each question can hold up the dots for a moment.
pub const ASKS: u32 = 4;
pub const ASK_MS: u32 = 1_000;

/// Whether a window behind is asked for its buttons now. `before`: how often it
/// was asked without an answer, and how long ago the last time was.
pub fn asks_behind(before: Option<(u32, u64)>) -> bool {
    before.is_none_or(|(asked, ago_ms)| asked == 0 || (asked < ASKS && ago_ms >= ASK_MS as u64))
}

/// Whether the dots of a window behind are put in place again. `above`: what is
/// right above the window now. `refused`: what was there when Windows would not
/// put the dots there; asking again helps only once that has changed.
pub fn lifts_again(above: Option<isize>, dots: isize, refused: Option<Option<isize>>) -> bool {
    above != Some(dots) && refused != Some(above)
}

/// How many windows behind the front one get dots.
const BEHIND: usize = 12;

/// The windows that need dots of their own, from all those seen, the topmost
/// first. The one in `front`, or `coming` there, gets the dots that work with
/// it; until those are on (`front_dressed`) it keeps the ones it `has`.
pub fn behind(
    seen: impl IntoIterator<Item = isize>,
    front: isize,
    coming: isize,
    front_dressed: bool,
    has: impl Fn(isize) -> bool,
) -> Vec<isize> {
    seen.into_iter()
        .filter(|&w| {
            if w == front || w == coming {
                has(w) && !(w == front && front_dressed)
            } else {
                true
            }
        })
        .take(BEHIND)
        .collect()
}

pub fn paint(look: &Look) -> Vec<u32> {
    let (w, h) = (look.w.max(0), look.h.max(0));
    let mut out = Vec::with_capacity((w * h) as usize);
    let r = DOT / 2.0 * look.scale;
    let corner = if look.round { CORNER * look.scale } else { 0.0 };
    for y in 0..h {
        let behind = rgb(look
            .strip
            .get(y as usize)
            .or(look.strip.last())
            .copied()
            .unwrap_or(0));
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut c = behind;
            for b in ORDER {
                let p = (fx - center(b, w as f32, look.scale), fy - h as f32 / 2.0);
                let inside = (r - p.0.hypot(p.1) + 0.5).clamp(0.0, 1.0);
                if inside == 0.0 {
                    continue;
                }
                let mut dot = rgb(match b {
                    Button::Minimize => 0xFEBC2E,
                    Button::Maximize if !look.grows => 0x8E8E93,
                    Button::Maximize => 0x28C840,
                    Button::Close => 0xFF5F57,
                });
                if !look.active && !look.hover {
                    dot = grey(behind);
                }
                if look.pressed == Some(b) {
                    dot = mix(dot, [0.0; 3], 0.25);
                }
                if look.hover && (look.grows || b != Button::Maximize) {
                    let thick = if b == Button::Maximize { 0.0 } else { 0.6 };
                    let line =
                        (thick * look.scale - sign(b, p, r, look.full) + 0.5).clamp(0.0, 1.0);
                    dot = mix(dot, [0.0; 3], line * 0.6);
                }
                c = mix(c, dot, inside);
            }
            let (cx, cy) = (fx - (w as f32 - corner), corner - fy);
            let a = if cx > 0.0 && cy > 0.0 {
                (corner - cx.hypot(cy) + 0.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let v = c.map(|v| (v * a).round() as u32);
            // Alpha 0 would let the click through to the button underneath.
            let alpha = ((a * 255.0).round() as u32).max(1);
            out.push(alpha << 24 | v[0] << 16 | v[1] << 8 | v[2]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chrome at 175 %, measured on 29/12/2026: window right edge at 0.
    fn chrome(x: i32) -> Option<Button> {
        match x {
            -250..=-171 => Some(Button::Minimize),
            -170..=-91 => Some(Button::Maximize),
            -90..=-11 => Some(Button::Close),
            _ => None,
        }
    }

    #[test]
    fn the_league_client_keeps_its_own_buttons_settings_included() {
        assert!(keeps_its_buttons("RCLIENT"));
        // Zalo and Discord, Chrome, Explorer: dressed as before.
        for class in ["Chrome_WidgetWin_1", "CabinetWClass", ""] {
            assert!(!keeps_its_buttons(class), "{class}");
        }
    }

    #[test]
    fn a_picture_beside_the_buttons_does_not_become_a_stripe_behind_the_dots() {
        // Zed, 30/12: the column hit the edge of the account picture.
        let mut column = vec![0x141218; 67];
        column[22..36].fill(0xE4D8F6);
        column[66] = 0x3A3840;
        let mut bar = vec![0x141218; 67];
        bar[66] = 0x3A3840;
        assert_eq!(plain_bar(column), bar);
    }

    #[test]
    fn the_card_in_the_queue_gets_no_stripe_from_the_account_picture() {
        let (w, h) = (200usize, 80usize);
        let place = Place {
            window: 1,
            zoomed: false,
            scale: 1.0,
            from_right: 100,
            from_top: 0,
            w: 100,
            h: 40,
            strip: vec![0x202020; 40],
            drawn: true,
            size: (200, 80),
            grows: true,
            maker: 0,
        };
        let mut picture = [0x20, 0x20, 0x20, 0xFF].repeat(w * h);
        for y in 14..26 {
            let i = (y * w + 99) * 4;
            picture[i..i + 3].fill(0xF0);
        }
        stamp(&mut picture, (w, h), (200, 80), &place);
        let i = (20 * w + 103) * 4;
        assert_eq!(picture[i..i + 3], [0x20; 3]);
    }

    #[test]
    fn a_title_bar_keeps_its_own_lines_and_shades() {
        // A line at the top or bottom edge, two halves, a soft shade.
        let edges: Vec<u32> = [vec![0x505050], vec![0x202020; 40], vec![0x505050; 2]].concat();
        assert_eq!(plain_bar(edges.clone()), edges);
        let halves: Vec<u32> = [vec![0x202020; 20], vec![0xF0F0F0; 23]].concat();
        assert_eq!(plain_bar(halves.clone()), halves);
        let shade: Vec<u32> = (0..43).map(|y| (0x20 + y) * 0x010101).collect();
        assert_eq!(plain_bar(shade.clone()), shade);
        assert_eq!(plain_bar(Vec::new()), Vec::<u32>::new());
    }

    #[test]
    fn chromes_buttons_are_covered_exactly() {
        assert_eq!(find_row(0, 1.75, chrome), Some((-250, -10)));
        // Maximized: the buttons touch the edge of the screen.
        assert_eq!(find_row(-10, 1.75, chrome), Some((-250, -10)));
        // A second screen, left of the main one.
        assert_eq!(
            find_row(-500, 1.75, |x| chrome(x + 500)),
            Some((-750, -510))
        );
    }

    #[test]
    fn an_app_that_does_not_say_where_its_buttons_are_keeps_them() {
        assert_eq!(find_row(0, 1.75, |_| None), None);
    }

    #[test]
    fn an_app_without_known_buttons_is_asked_a_few_times_and_then_left_in_peace() {
        let waits: Vec<u32> = (0..10).map_while(|n| look_again_ms(n, false)).collect();
        assert_eq!(waits.len(), 6);
        assert_eq!(look_again_ms(usize::MAX, false), None);
    }

    #[test]
    fn navicat_loading_its_data_for_half_a_minute_still_gets_its_dots() {
        let waits = (0..10).map_while(|n| look_again_ms(n, false));
        assert!(waits.sum::<u32>() >= 30_000);
        // Its old dots do not stay that long over buttons it may not have.
    }

    #[test]
    fn a_look_between_two_windows_does_not_lose_the_dots() {
        assert_eq!(step(true, 0, false), Step::HideAndAsk);
        assert_eq!(step(true, 7, true), Step::Dress);
        assert_eq!(step(true, 7, false), Step::HideAndAsk);
        assert_eq!(step(false, 7, true), Step::Hide);
    }

    #[test]
    fn closing_a_dialog_inside_notepad_brings_the_dots_back() {
        // The dialog may stay open for minutes: it is looked at once a second.
        assert_eq!(look_again_ms(500, true), Some(1_000));
    }

    #[test]
    fn going_in_or_out_of_full_screen_looks_again_and_dragging_does_not() {
        let window = (10, 54, 2388, 1348);
        assert!(resized(window, (0, 0, 2560, 1440)));
        assert!(!resized(window, (110, 74, 2488, 1368)));
    }

    #[test]
    fn a_dialog_with_only_a_close_button_keeps_it() {
        let only_close = |x| chrome(x).filter(|b| *b == Button::Close);
        assert_eq!(find_row(0, 1.75, only_close), None);
    }

    #[test]
    fn buttons_in_another_order_or_without_end_are_left_alone() {
        let swapped = |x| {
            chrome(x).map(|b| match b {
                Button::Close => Button::Minimize,
                Button::Minimize => Button::Close,
                b => b,
            })
        };
        assert_eq!(find_row(0, 1.75, swapped), None);
        assert_eq!(find_row(0, 1.0, |_| Some(Button::Close)), None);
    }

    #[test]
    fn the_cover_is_as_tall_as_the_buttons() {
        let at = |y: i32| (8..51).contains(&y).then_some(Button::Close);
        assert_eq!(find_height(20, 0, 1.75, at), Some((8, 51)));
        assert_eq!(find_height(60, 0, 1.75, at), None);
        assert_eq!(find_height(20, 0, 1.75, |_| Some(Button::Close)), None);
    }

    #[test]
    fn a_click_a_little_beside_a_dot_still_counts() {
        let (w, s) = (240, 1.75);
        for b in ORDER {
            let c = center(b, w as f32, s) as i32;
            for off in [-15, 0, 15] {
                assert_eq!(dot_at(c + off, w, s), Some(b));
            }
        }
    }

    #[test]
    fn the_outer_corner_is_the_green_dot_and_the_empty_part_does_nothing() {
        assert_eq!(dot_at(239, 240, 1.75), Some(Button::Maximize));
        assert_eq!(dot_at(5, 240, 1.75), None);
        assert_eq!(dot_at(240, 240, 1.75), None);
    }

    #[test]
    fn games_and_full_screen_videos_never_get_dots() {
        assert!(shows(true, false, false, true));
        assert!(!shows(true, true, false, true));
        assert!(!shows(true, false, true, true));
        assert!(!shows(true, false, false, false));
        assert!(!shows(false, false, false, true));
    }

    fn look(strip: &[u32], round: bool, hover: bool) -> Vec<u32> {
        paint(&Look {
            w: 240,
            h: 43,
            scale: 1.75,
            strip,
            round,
            active: true,
            hover,
            pressed: None,
            grows: true,
            full: false,
        })
    }

    #[test]
    fn the_cover_continues_the_title_bar_and_its_line_below() {
        let mut strip = vec![0x202020; 43];
        strip[42] = 0x505050;
        let p = look(&strip, false, false);
        assert_eq!(p[5], 0xFF202020);
        assert_eq!(p[42 * 240 + 5], 0xFF505050);
    }

    #[test]
    fn red_yellow_green_from_left_to_right_as_on_a_mac() {
        let p = look(&[0x202020; 43], false, false);
        let colors = ORDER.map(|b| p[21 * 240 + center(b, 240.0, 1.75) as usize]);
        assert_eq!(colors, [0xFFFF5F57, 0xFFFEBC2E, 0xFF28C840]);
    }

    #[test]
    fn the_signs_only_show_under_the_pointer() {
        assert_ne!(
            look(&[0x202020; 43], false, true),
            look(&[0x202020; 43], false, false)
        );
    }

    #[test]
    fn the_round_corner_of_the_window_stays_round_and_takes_the_click() {
        let round = look(&[0xFFFFFF; 43], true, false);
        assert_eq!(round[239] >> 24, 1);
        assert_eq!(look(&[0xFFFFFF; 43], false, false)[239] >> 24, 255);
        for p in round {
            let a = p >> 24;
            assert!([16, 8, 0].iter().all(|s| p >> s & 0xFF <= a));
        }
    }

    #[test]
    fn nothing_read_from_the_screen_or_no_room_does_not_crash() {
        assert_eq!(look(&[], false, false).len(), 240 * 43);
        let empty = Look {
            w: 0,
            h: -3,
            scale: 1.0,
            strip: &[],
            round: true,
            active: true,
            hover: true,
            pressed: Some(Button::Close),
            grows: true,
            full: false,
        };
        assert!(paint(&empty).is_empty());
    }
    fn place(window: isize, zoomed: bool, from_right: i32) -> Place {
        Place {
            window,
            zoomed,
            scale: 1.75,
            from_right,
            from_top: 1,
            w: 180,
            h: 40,
            strip: vec![0x202020; 40],
            drawn: false,
            size: (1200, 800),
            grows: true,
            maker: 77,
        }
    }

    #[test]
    fn a_window_a_script_opened_without_the_focus_gets_the_dots() {
        // Chrome (3) opened from a console; Claude (1), in the queue off the
        // screen, still has the focus.
        let from_top = [(3, false), (4, false)];
        assert_eq!(before_user(1, false, false, from_top.into_iter()), 3);
        // Task Manager (2), always on top, does not take them away.
        let from_top = [(2, true), (3, false), (4, false)];
        assert_eq!(before_user(1, false, false, from_top.into_iter()), 3);
        assert_eq!(before_user(1, false, false, [(2, true)].into_iter()), 2);
    }

    #[test]
    fn a_window_flying_to_the_queue_gives_no_other_window_its_dots() {
        assert_eq!(before_user(1, false, true, [(3, false)].into_iter()), 1);
    }

    #[test]
    fn a_window_with_the_focus_on_screen_keeps_the_dots() {
        assert_eq!(before_user(1, true, false, [(3, false)].into_iter()), 1);
        // Between two windows, and with none on screen.
        assert_eq!(before_user(0, false, false, [(3, false)].into_iter()), 0);
        assert_eq!(before_user(1, false, false, [].into_iter()), 1);
    }

    #[test]
    fn dots_stay_on_chrome_with_its_hidden_typing_window_above_it() {
        let (typing, panel) = (460166, 7);
        assert_eq!(neighbour([(typing, false), (panel, true)]), Some(panel));
        assert_eq!(neighbour([(typing, false)]), None);
        assert_eq!(neighbour([]), None);
    }

    #[test]
    fn a_window_still_loading_is_asked_again_later_not_all_at_once() {
        assert!(asks_behind(None));
        // Something is dragged meanwhile: 30 ms later is too soon.
        assert!(!asks_behind(Some((1, 30))));
        assert!(asks_behind(Some((1, 1_000))));
        assert!(!asks_behind(Some((ASKS, 60_000))));
    }

    #[test]
    fn dots_windows_refuses_to_place_are_not_placed_over_and_over() {
        assert!(!lifts_again(Some(5), 5, None));
        assert!(lifts_again(Some(9), 5, None));
        assert!(!lifts_again(Some(9), 5, Some(Some(9))));
        assert!(!lifts_again(None, 5, Some(None)));
        // Another window is above now.
        assert!(lifts_again(Some(8), 5, Some(Some(9))));
    }

    #[test]
    fn every_window_seen_has_dots_not_only_the_one_in_front() {
        // MCClient2 (3) in front of MCClient1 (2) and MCServer (1).
        assert_eq!(behind([3, 2, 1], 3, 0, true, |_| false), [2, 1]);
    }

    #[test]
    fn a_window_coming_to_the_front_is_never_without_dots() {
        // 2 was clicked: it keeps its own until the front dots are on it.
        assert_eq!(behind([2, 3], 2, 0, false, |w| w == 2), [2, 3]);
        assert_eq!(behind([2, 3], 2, 0, true, |w| w == 2), [3]);
        // Asked for its buttons for the first time: no grey dots first.
        assert_eq!(behind([2, 3], 2, 0, false, |_| false), [3]);
        // Flying in from the queue, dressed ahead.
        assert_eq!(behind([3, 2], 3, 2, true, |_| false), [] as [isize; 0]);
    }

    #[test]
    fn dots_behind_are_grey_until_the_pointer_is_on_them() {
        let strip = [0xF0F0F0; 40];
        let dot = |active, hover| {
            let w = 100;
            let picture = paint(&Look {
                w,
                h: 40,
                scale: 1.0,
                strip: &strip,
                round: false,
                active,
                hover,
                pressed: None,
                grows: true,
                full: false,
            });
            // Near the edge of the red dot, off its sign.
            let x = center(Button::Close, w as f32, 1.0) as usize;
            picture[15 * w as usize + x] & 0xFFFFFF
        };
        assert_eq!(dot(true, false), 0xFF5F57);
        assert_eq!(dot(false, false), 0xC0C0C0);
        assert_eq!(dot(false, true), dot(true, true));
    }

    #[test]
    fn a_bubble_of_chrome_leaves_the_dots_on_the_chrome_window() {
        assert_eq!(in_front(9, false, 1, true), 1);
        // A second main window, though owned, has buttons of its own.
        assert_eq!(in_front(9, true, 1, true), 9);
        // The hidden owner some programs have was never dressed.
        assert_eq!(in_front(9, false, 1, false), 9);
        assert_eq!(in_front(9, false, 0, false), 9);
    }

    #[test]
    fn a_new_chrome_window_has_its_dots_before_chrome_can_answer() {
        let known = [place(1, false, 180), place(1, true, 176)];
        let new = borrow(&known, 2, 77, false, 1.75).unwrap();
        assert_eq!((new.window, new.from_right, new.zoomed), (2, 180, false));
        assert_eq!(borrow(&known, 2, 77, true, 1.75).unwrap().from_right, 176);
        // A guess never passes for something measured.
        assert_eq!(new.size, (0, 0));
    }

    #[test]
    fn a_window_only_borrows_from_its_own_app_on_a_like_screen() {
        let mut painted = place(3, false, 200);
        painted.drawn = true;
        painted.maker = 88;
        let known = [place(1, false, 180), painted];
        assert!(borrow(&known, 2, 99, false, 1.75).is_none(), "another app");
        assert!(borrow(&known, 2, 77, false, 1.0).is_none(), "another scale");
        assert!(
            borrow(&known, 4, 88, false, 1.75).is_none(),
            "from a picture"
        );
        assert!(borrow(&[], 2, 0, false, 1.75).is_none(), "no process");
    }

    #[test]
    fn green_maximizes_like_windows_and_alt_green_goes_full_screen() {
        use Button::*;
        let normal = |b, alt| act(b, alt, true, false);
        assert_eq!(normal(Close, false), Some(Act::Close));
        assert_eq!(normal(Minimize, false), Some(Act::Minimize));
        assert_eq!(normal(Maximize, false), Some(Act::Zoom));
        assert_eq!(normal(Maximize, true), Some(Act::FullScreen));
        // In full screen green leads out and yellow still minimizes.
        assert_eq!(act(Maximize, false, true, true), Some(Act::FullScreen));
        assert_eq!(act(Minimize, false, true, true), Some(Act::Minimize));
    }

    #[test]
    fn riot_has_no_maximize_button_so_green_is_grey_and_does_nothing() {
        assert_eq!(act(Button::Maximize, false, false, false), None);
        let look = |hover| Look {
            w: 240,
            h: 43,
            scale: 1.75,
            strip: &[0x202020],
            round: false,
            active: true,
            hover,
            pressed: None,
            grows: false,
            full: false,
        };
        let green = 21 * 240 + center(Button::Maximize, 240.0, 1.75) as usize;
        for hover in [false, true] {
            assert_eq!(paint(&look(hover))[green], 0xFF8E8E93);
        }
    }

    #[test]
    fn the_green_sign_is_two_triangles_that_turn_around_in_full_screen() {
        let s = 4.0;
        let picture = |full| {
            paint(&Look {
                w: 400,
                h: 80,
                scale: s,
                strip: &[0x202020],
                round: false,
                active: true,
                hover: true,
                pressed: None,
                grows: true,
                full,
            })
        };
        let c = center(Button::Maximize, 400.0, s) as i32;
        let inked =
            |p: &[u32], dx: i32, dy: i32| p[((40 + dy) * 400 + c + dx) as usize] != 0xFF28C840;
        let (out, back) = (picture(false), picture(true));
        // Towards the corners: top left and bottom right, nothing across.
        assert!(inked(&out, -9, -9) && inked(&out, 9, 9));
        assert!(!inked(&out, 9, -9) && !inked(&out, -9, 9) && !inked(&out, 0, 0));
        // Towards the middle: the points near it are inked, the corners not.
        assert!(inked(&back, -6, -6) && inked(&back, 6, 6));
        assert!(!inked(&back, -14, -14));
        assert_ne!(out, back);
    }

    #[test]
    fn chrome_uses_its_own_full_screen_and_claude_gets_azrs() {
        assert_eq!(
            full_by(r"C:\Program Files\Google\Chrome\chrome.exe"),
            FullBy::Key
        );
        assert_eq!(full_by("Code.exe"), FullBy::Key);
        assert_eq!(full_by(r"c:\x\claude.exe"), FullBy::Frame);
        assert_eq!(full_by(""), FullBy::Frame);
    }

    #[test]
    fn in_full_screen_the_dots_come_out_in_the_corner_at_the_top_edge() {
        let size = (143, 49);
        assert!(peeks(false, (60, 0), size) && !peeks(false, (60, 30), size));
        assert!(peeks(true, (60, 40), size));
        // A screen above this one.
        assert!(!peeks(true, (60, -5), size));
    }

    #[test]
    fn chrome_is_left_alone_while_it_goes_full_screen() {
        assert!((0..9).all(|done| !asks_in_full_screen(FullBy::Key, done)));
        // Claude keeps its own buttons there; twice is enough to see them.
        assert!(asks_in_full_screen(FullBy::Frame, 0));
        assert!(!asks_in_full_screen(FullBy::Frame, 2));
    }

    #[test]
    fn youtubes_bell_and_picture_stay_free_in_full_screen() {
        let size = (143, 49);
        // The top edge elsewhere, and going down from the dots to the bell.
        assert!(!peeks(false, (900, 0), size) && !peeks(false, (200, 0), size));
        assert!(!peeks(true, (60, 58), size) && !peeks(true, (200, 20), size));
    }

    #[test]
    fn notepad_in_full_screen_is_no_game_and_keeps_its_way_out() {
        assert!(!may_be_game(false, true));
        assert!(!may_be_game(true, false));
        assert!(may_be_game(false, false));
    }

    #[test]
    fn dots_over_a_full_screen_page_take_little_room() {
        let wide = Place {
            window: 7,
            zoomed: false,
            scale: 1.75,
            from_right: 242,
            from_top: 2,
            w: 240,
            h: 72,
            strip: vec![0x202020; 72],
            drawn: false,
            size: (1200, 800),
            grows: true,
            maker: 77,
        };
        let small = floating(&wide);
        assert_eq!((small.w, small.h), (143, 49));
        assert_eq!((small.from_right, small.from_top), (143, 0));
        assert_eq!(small.strip.len(), 49);
        assert_eq!(floating(&small), small);
    }

    #[test]
    fn a_window_coming_from_the_queue_has_its_dots_before_it_is_in_front() {
        assert!(waits_for(7, 3, 0) && waits_for(7, 0, 300));
        assert!(!waits_for(7, 7, 10), "it is there");
        assert!(!waits_for(7, 3, 5_000), "it never came");
        assert!(!waits_for(0, 3, 0));
    }

    #[test]
    fn leaving_full_screen_keeps_the_dots_on_the_window() {
        assert!(just_left(Some((7, 0)), 7) && just_left(Some((7, 640)), 7));
        assert!(!just_left(Some((7, 5_000)), 7), "a full screen of its own");
        assert!(!just_left(Some((7, 10)), 3) && !just_left(None, 7));
    }

    #[test]
    fn a_window_that_rises_late_does_not_cover_its_dots() {
        assert!(settles(7, 7, 0) && settles(7, 7, 150));
        assert!(!settles(7, 7, 400), "ordinary order from then on");
        assert!(!settles(7, 3, 10) && !settles(0, 0, 10));
        // Checked for as long as a late one was seen to take, then no more.
        assert!((100..500).contains(&(ORDER_MS * ORDER_CHECKS)));
    }

    #[test]
    fn a_window_leaving_for_the_queue_keeps_its_dots_until_it_is_gone() {
        assert!(stays(7, 0, true, false));
        assert!(stays(7, 3, true, true));
        assert!(!stays(7, 3, false, true), "parked");
        assert!(!stays(7, 3, true, false), "a plain switch");
        assert!(!stays(7, 7, true, true));
    }

    #[test]
    fn maximizing_a_window_covers_its_buttons_at_once_from_memory() {
        let mut known = Vec::new();
        remember(&mut known, place(7, false, 189));
        // Never seen maximized: the place it had before is the best guess.
        assert_eq!(recall(&known, 7, true, 1.75).unwrap().from_right, 189);
        remember(&mut known, place(7, true, 187));
        assert_eq!(recall(&known, 7, true, 1.75).unwrap().from_right, 187);
        assert_eq!(recall(&known, 7, false, 1.75).unwrap().from_right, 189);
    }

    #[test]
    fn a_window_never_seen_or_on_another_scale_is_measured_first() {
        let mut known = Vec::new();
        remember(&mut known, place(7, false, 189));
        assert!(recall(&known, 8, false, 1.75).is_none());
        assert!(recall(&known, 7, false, 1.0).is_none());
    }

    #[test]
    fn buttons_that_moved_are_looked_for_again_in_every_state() {
        let mut known = vec![
            place(7, false, 189),
            place(7, true, 187),
            place(8, false, 90),
        ];
        forget(&mut known, 7);
        assert!(!knows(&known, 7) && knows(&known, 8));
    }

    #[test]
    fn the_memory_of_windows_stays_small() {
        let mut known = Vec::new();
        for n in 0..500 {
            remember(&mut known, place(n, false, 189));
            remember(&mut known, place(n, false, 190));
        }
        assert_eq!(known.len(), KNOWN);
        assert!(knows(&known, 499) && !knows(&known, 1));
    }

    #[test]
    fn chrome_loading_a_page_keeps_its_dots_however_long_it_takes() {
        assert!(!gives_up(None, true, false) && !gives_up(None, false, true));
        // It answers "none" for a moment with its window just as it was.
        assert!(!gives_up(Some(0), true, false) && !gives_up(Some(4_000), true, false));
    }

    #[test]
    fn a_login_page_without_buttons_loses_the_dots_after_five_seconds() {
        assert!(gives_up(Some(5_000), true, false));
        assert_eq!(ask_sooner(Some(16_000), true), Some(1_000));
        assert_eq!(ask_sooner(Some(120), true), Some(120));
        assert_eq!(ask_sooner(None, true), Some(1_000));
        // Nothing to settle: the usual rests stay.
        assert_eq!(ask_sooner(Some(16_000), false), Some(16_000));
        assert_eq!(ask_sooner(None, false), None);
    }

    #[test]
    fn a_new_chrome_window_still_loading_keeps_its_borrowed_dots() {
        assert!(!gives_up(Some(620), false, true));
        assert!(gives_up(Some(2_000), false, true));
    }

    #[test]
    fn a_window_that_lost_its_title_bar_loses_the_dots_at_the_second_look() {
        assert!(!gives_up(Some(0), false, false) && gives_up(Some(120), false, false));
    }

    /// A plain Windows window at 175 %, measured on 29/12/2026: two pixels of
    /// title bar between the buttons.
    #[test]
    fn a_gap_between_the_buttons_does_not_hide_the_dots() {
        for shift in 0..7 {
            let plain = |x: i32| match x + shift {
                -189..=-129 => Some(Button::Minimize),
                -126..=-66 => Some(Button::Maximize),
                -65..=-3 => Some(Button::Close),
                _ => None,
            };
            assert_eq!(find_row(0, 1.75, plain), Some((-189 - shift, -2 - shift)));
        }
    }

    #[test]
    fn the_picture_flying_to_the_queue_has_dots_and_no_windows_buttons() {
        // A 900 x 300 window pictured at a third, dark, its buttons in white.
        let (w, h) = (300usize, 100usize);
        let mut bgra = [30u8, 30, 30, 255].repeat(w * h);
        for y in 0..14 {
            for x in 237..299 {
                bgra[(y * w + x) * 4..][..4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let last = (w - 1) * 4 + 3;
        bgra[last] = 0; // the round corner of the picture
        stamp(&mut bgra, (w, h), (900, 300), &place(7, false, 189));
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&bgra[(y * w + x) * 4..][..4]).unwrap();
        let dots = (237..297).map(|x| at(x, 7));
        assert!(!dots.clone().any(|p| p == [255, 255, 255, 255]));
        assert!(
            dots.clone().any(|p| p[2] > 200 && p[0] < 130 && p[1] < 130),
            "red"
        );
        assert!(dots.clone().any(|p| p[1] > 150 && p[2] < 100), "green");
        assert_eq!(at(240, 1), [30, 30, 30, 255]);
        assert_eq!(bgra[last], 0);
    }

    #[test]
    fn a_console_window_is_covered_as_wide_as_its_buttons_are_drawn() {
        // Measured on PowerShell at 175 %, from the window's right edge.
        let told = (-198, 12, -10, 51);
        let drawn = Some((-270, 0, -11, 51));
        assert_eq!(covered(told, drawn, 1.75), (-270, 0, -10, 51));
    }

    #[test]
    fn an_app_with_its_own_buttons_is_covered_where_it_says() {
        let told = (-250, 1, -10, 80);
        for drawn in [None, Some((-7, 0, -7, 51)), Some((-900, 0, -11, 51))] {
            assert_eq!(covered(told, drawn, 1.75), told);
        }
    }

    #[test]
    fn claude_kept_always_on_top_shows_its_dots() {
        assert_eq!(layer(true, None), Layer::TopOfTopmost);
        assert_eq!(layer(true, Some(true)), Layer::Under);
    }

    #[test]
    fn dots_of_an_ordinary_window_stay_under_always_on_top_ones() {
        assert_eq!(layer(false, Some(true)), Layer::TopOfNormal);
        assert_eq!(layer(false, None), Layer::TopOfNormal);
        assert_eq!(layer(false, Some(false)), Layer::Under);
    }

    #[test]
    fn dots_are_far_enough_apart_to_hit() {
        let at = |b| center(b, ROOM, 1.0);
        assert_eq!(at(Button::Maximize) - at(Button::Minimize), 26.0);
        // The narrowest cover still holds all three.
        assert!(at(Button::Close) - DOT / 2.0 > 0.0);
    }

    #[test]
    fn a_new_tab_that_raises_chrome_over_the_dots_brings_them_back_up() {
        assert!(is_buried(7, [3, 7, 9]));
    }

    #[test]
    fn a_menu_or_another_app_over_the_dots_leaves_them_where_they_are() {
        assert!(!is_buried(7, [3, 9]));
        assert!(!is_buried(7, []));
        assert!(!is_buried(0, [0]));
    }

    #[test]
    fn dots_do_not_turn_black_while_the_app_is_still_painting() {
        let (black, grey) = (vec![0; 30], vec![0x20_2124; 30]);
        assert!(!trusts_bar(&black, Some(&grey), false, 0));
        assert!(!trusts_bar(&black, Some(&grey), false, 700));
        // Painted by now, or an app that is black for good.
        assert!(trusts_bar(&grey, Some(&black), false, 0));
        assert!(trusts_bar(&black, Some(&grey), false, 1_500));
        // Never seen before: better than Windows' own buttons.
        assert!(trusts_bar(&black, None, true, 0));
    }

    #[test]
    fn dots_of_a_window_behind_do_not_lie_on_the_app_in_front() {
        const DOTS: isize = 9;
        // Right above their window, a hidden helper in between or not.
        assert!(!floats([(DOTS, false), (1, true)], DOTS));
        assert!(!floats([(5, false), (DOTS, false), (1, true)], DOTS));
        // Notepad came in between: a dark patch with three dots on Notepad.
        assert!(floats([(1, true), (DOTS, false)], DOTS));
        // Buried under their own window, or nothing above at all.
        assert!(!floats([(1, true)], DOTS));
        assert!(!floats([], DOTS));
    }

    #[test]
    fn two_black_windows_side_by_side_are_both_believed() {
        let mut blacks = Blacks::default();
        for now in [0, 3_000] {
            for window in [7, 8] {
                assert_eq!(blacks.read(window, true, now), now);
            }
        }
        // Painted again, or not seen for long: counted from the start.
        assert_eq!(blacks.read(7, false, 3_100), 0);
        assert_eq!(blacks.read(7, true, 3_200), 0);
        assert_eq!(blacks.read(8, true, 60_000), 0);
    }

    #[test]
    fn a_window_flying_past_does_not_lend_the_dots_its_color() {
        let (bar, flight) = (vec![0xF0_F0F0; 30], vec![0x88_2200; 30]);
        assert!(!trusts_bar(&flight, Some(&bar), true, 0));
        assert!(trusts_bar(&flight, Some(&bar), false, 0));
    }
}

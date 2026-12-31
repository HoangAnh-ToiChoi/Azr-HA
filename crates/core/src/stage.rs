pub const MAX_STRIP: usize = 6;

/// Minimizes of different windows closer together than this are one
/// "show desktop" (Win+M) and park nothing.
pub const BURST_MS: u64 = 150;

/// Who started a minimize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinimizeSource {
    /// Azr's Dock (click on the icon of the foreground app).
    Dock,
    /// Title bar button, keyboard, anything else.
    Other,
}

/// Where a minimized window ends up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinimizeRoute {
    /// The right Stage queue.
    Queue,
    /// A normal minimize into the Dock.
    Dock,
}

/// What a click on a running app's Dock icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockClick {
    /// The app waits in the Stage queue: slide it back onto the screen.
    BringFromQueue,
    /// The app is in front: minimize it into the Dock.
    MinimizeToDock,
    /// Restore or focus it.
    Open,
    /// The app is still sliding in, or this is the 2nd click of a double-click.
    Ignore,
}

/// A queued app always comes back; Windows may still report it as in front.
/// `settling`: the app is still sliding in or this is the 2nd click of a
/// double-click; based on state, not a guessed delay, so it holds under lag.
pub fn dock_click(in_queue: bool, in_front: bool, minimized: bool, settling: bool) -> DockClick {
    if settling {
        DockClick::Ignore
    } else if in_queue {
        DockClick::BringFromQueue
    } else if in_front && !minimized {
        DockClick::MinimizeToDock
    } else {
        DockClick::Open
    }
}

/// The Dock sent this app down a moment ago (its minimize animation may still
/// run, and Windows can still call the window "in front"): the next click means
/// "bring it back", never "send it down again".
pub fn dock_click_after_dock_minimize(
    action: DockClick,
    minimized_by_dock_just_now: bool,
) -> DockClick {
    if minimized_by_dock_just_now && action == DockClick::MinimizeToDock {
        DockClick::Open
    } else {
        action
    }
}

/// Only the click that minimizes may let the activation minimize the window;
/// every other Dock click only brings the app up.
pub fn dock_activation_may_minimize(action: DockClick) -> bool {
    action == DockClick::MinimizeToDock
}

/// How long before a flight lands a maximized app is put back on screen.
pub const EARLY_RESTORE_LEAD_MS: u32 = 160;

/// When (ms after the flight starts) a maximized app's window goes back on
/// screen so it repaints behind the flying picture, which still covers the
/// screen then. `None`: not maximized (or no flight), keep the normal timing
/// (back after the landing).
pub fn early_restore_delay_ms(maximized: bool, flight_total_ms: u32) -> Option<u32> {
    if !maximized || flight_total_ms == 0 {
        return None;
    }
    Some(
        flight_total_ms
            .saturating_sub(EARLY_RESTORE_LEAD_MS)
            .max(flight_total_ms / 2),
    )
}

/// How far (degrees) a queue card turns around its vertical axis, so its
/// inner edge recedes into the screen. Off: today's 22°. On: a deeper 38°.
pub fn card_turn(tilt: bool) -> f32 {
    if tilt {
        45.0
    } else {
        22.0
    }
}

/// Perspective distance (dp) of the queue: shorter = stronger depth.
pub fn card_depth(tilt: bool) -> f32 {
    if tilt {
        420.0
    } else {
        600.0
    }
}

/// Same icon clicked again within Windows' double-click time (`GetDoubleClickTime`).
/// Times are message tick counts (ms), which wrap around.
pub fn is_double_click(prev: Option<(usize, u32)>, cur: (usize, u32), limit_ms: u32) -> bool {
    prev.is_some_and(|(icon, t)| icon == cur.0 && cur.1.wrapping_sub(t) <= limit_ms)
}

/// Only a non-Dock minimize with "minimize sends to queue" on goes to the queue.
pub fn minimize_route(source: MinimizeSource, minimize_to_queue: bool) -> MinimizeRoute {
    match (source, minimize_to_queue) {
        (MinimizeSource::Other, true) => MinimizeRoute::Queue,
        _ => MinimizeRoute::Dock,
    }
}

/// Whether window snapshots must be kept for minimize animations: effects are
/// on (`min_effect` < 2), or Stage routes title-bar minimizes to the queue so
/// Dock-click minimizes still need their own animation.
pub fn needs_dock_snapshot(
    anim: bool,
    min_effect: u8,
    minimize_to_queue: bool,
    stage_on: bool,
) -> bool {
    (anim && min_effect < 2) || (stage_on && minimize_to_queue)
}

/// A hidden strip keeps its live-preview sessions this long before giving the
/// capture pools and GPU device back; it hides and shows again many times a
/// minute, and every restart costs CPU, memory and a UI stall.
pub const LIVE_RELEASE_GRACE_MS: u32 = 30_000;

/// Pause between two steps of [`queue_release`].
pub const QUEUE_RELEASE_STEP_MS: u32 = 40;

/// One step of giving back what the live cards of a hidden queue hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueRelease {
    /// Close one live picture, then come back.
    OnePicture,
    /// No picture left: the GPU device and the textures.
    Rest,
}

/// The next step for a queue that no longer shows, with `live` pictures still
/// open. All of it in one go froze Azr for 15-30 ms as the last card left.
pub fn queue_release(live: usize) -> QueueRelease {
    if live > 0 {
        QueueRelease::OnePicture
    } else {
        QueueRelease::Rest
    }
}

/// A window is growing out of its Dock icon: whether the app on screen leaves
/// for the queue at once, instead of when the window is finally there (up to
/// two seconds later for an app that has to wake up first).
pub fn makes_room(managed: bool, queued: bool, on_screen: bool) -> bool {
    managed && !queued && !on_screen
}

/// The app others made room for never showed up: which of them comes back, so
/// the user is not left with an empty screen. None: something is on screen.
pub fn room_unused<'a>(model: &Stage, left: &'a [String]) -> Option<&'a String> {
    let queued = |a: &&String| model.strip.iter().flatten().any(|c| c == *a);
    if !model.current.is_empty() {
        return None;
    }
    left.iter().rev().find(queued)
}

/// The queue card holding exactly this window, for a click on its picture in
/// the Dock: that card flies out like a click on the icon. None: the window is
/// not waiting in the queue.
pub fn card_of_window<'a>(
    strip: &[Vec<String>],
    parked: impl IntoIterator<Item = (isize, &'a str)>,
    window: isize,
) -> Option<&'a str> {
    parked
        .into_iter()
        .find(|(hwnd, card)| *hwnd == window && strip.iter().flatten().any(|c| c == card))
        .map(|(_, card)| card)
}

/// An emptied queue keeps its window for the next card, unless the screen
/// scale changed meanwhile: the window was measured for the old one.
pub fn keeps_queue_window(kept_dpi: f32, now_dpi: f32) -> bool {
    (kept_dpi - now_dpi).abs() < 0.01
}

/// An app Stage could not park is left alone this long, then tried again: one
/// failed park (a window that moved back at that instant) must not send every
/// later minimize of that app to the Dock for the rest of the session.
pub const REFUSAL_TTL_MS: u64 = 20_000;

pub fn refusal_active(age_ms: u64) -> bool {
    age_ms < REFUSAL_TTL_MS
}

/// A park that returned nothing: is Stage to stop managing the window? Not when
/// the window already lies in the parking spot and Stage has it in its book (it
/// was minimized twice): dropping its card would leave it off screen with no
/// way back.
pub fn park_refused(in_parking_spot: bool, in_book: bool) -> bool {
    !(in_parking_spot && in_book)
}

/// Polls without any new frame before the queue cards count as still.
pub const LIVE_QUIET_POLLS: u32 = 10;

/// Delay until the next live-preview poll. Cards showing still windows are
/// polled slowly; a new frame or the pointer over the strip restores the rate.
pub fn live_poll_ms(hover: bool, quiet_polls: u32) -> u32 {
    if hover {
        50
    } else if quiet_polls < LIVE_QUIET_POLLS {
        100
    } else {
        250
    }
}

/// The next strip app to start a live capture for: in strip order, not live
/// yet, and not a window Windows already refused to capture (System
/// Information does). Retrying a refused one every tick froze Azr ~50 ms each
/// time, over and over.
pub fn next_live_capture(
    wanted: &[(String, isize)],
    live: &[String],
    refused: &[isize],
) -> Option<(String, isize)> {
    wanted
        .iter()
        .find(|(app, hwnd)| !live.contains(app) && !refused.contains(hwnd))
        .cloned()
}

/// A card that just left the strip needs this long to land before any live
/// capture may start: opening WGC sessions while it flies fights the fly
/// animation for the GPU.
pub const LIVE_AFTER_FLY_MS: u64 = 150;

/// Whether a new live capture may start now. Not while a card is flying, and
/// not in the moment right after it landed.
pub fn live_may_start(flying: bool, ms_since_landed: Option<u64>) -> bool {
    !flying && ms_since_landed.is_none_or(|ms| ms >= LIVE_AFTER_FLY_MS)
}

/// Adaptive number of live Stage previews. Pressure lowers the limit quickly;
/// recovery is deliberately slower so brief CPU/RAM dips do not churn capture
/// sessions and their GPU surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveCaptureBudget {
    tier: u8, // 0 = all visible cards, 1 = 3, 2 = 1, 3 = still pictures
    below_since_ms: Option<u64>,
}

impl LiveCaptureBudget {
    pub fn limit(self) -> usize {
        match self.tier {
            1 => 3,
            2 => 1,
            3.. => 0,
            _ => usize::MAX,
        }
    }

    pub fn from_tier(tier: u8) -> Self {
        Self {
            tier: tier.min(3),
            below_since_ms: None,
        }
    }

    pub fn tier(self) -> u8 {
        self.tier
    }

    /// Latches a lower preview tier when the estimated WGC surfaces exceed
    /// the owner's per-tier MiB budgets. It never raises the tier again during
    /// this Windows boot; startup loads the saved tier for the same boot only.
    pub fn update_capture_mib(&mut self, all: u32, three: u32, one: u32) -> bool {
        let before = self.tier;
        if self.tier == 0 && all > 340 {
            self.tier = 1;
        }
        if self.tier == 1 && three > 170 {
            self.tier = 2;
        }
        if self.tier == 2 && one > 64 {
            self.tier = 3;
        }
        self.tier != before
    }

    /// CPU and memory are percentages. High pressure demotes immediately;
    /// raising the budget needs 10/15 seconds of sustained headroom.
    pub fn update(&mut self, cpu: u8, memory: u8, now_ms: u64) -> usize {
        let cpu = cpu.min(100);
        let memory = memory.min(100);
        if cpu >= 88 || memory >= 92 {
            self.tier = 2;
            self.below_since_ms = None;
            return self.limit();
        }
        if cpu >= 72 || memory >= 82 {
            self.tier = self.tier.max(1);
            self.below_since_ms = None;
            return self.limit();
        }

        let (cpu_clear, memory_clear, wait_ms) = match self.tier {
            2 => (cpu < 70, memory < 84, 10_000),
            1 => (cpu < 58, memory < 74, 15_000),
            _ => return self.limit(),
        };
        if !cpu_clear || !memory_clear {
            self.below_since_ms = None;
            return self.limit();
        }
        let since = *self.below_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= wait_ms {
            self.tier -= 1;
            self.below_since_ms = None;
        }
        self.limit()
    }
}

/// Card pictures taken per app switch, before the windows are parked (each
/// PrintWindow holds the window-ops worker ~15 ms).
pub const SHOTS_PER_SWITCH: usize = 2;

/// Whether to picture a window as it leaves the screen for the queue. Always
/// retaken, not only when the card has none: a kept picture went stale
/// (Chromium cards have no live preview) or showed a window that had since
/// become its own card. A window that came out blank once is not retried.
pub fn shoot_before_park(painted_blank_before: bool, taken_this_switch: usize) -> bool {
    !painted_blank_before && taken_this_switch < SHOTS_PER_SWITCH
}

/// Whether a card without a picture is photographed now. `failed`: how often it
/// came out blank or not at all, and how long ago the last time was. A window
/// that never paints would otherwise be photographed without end.
pub fn shoot_again(failed: Option<(u32, u64)>) -> bool {
    failed.is_none_or(|(times, ago_ms)| {
        let wait = 3_000u64 << times.saturating_sub(1).min(5);
        ago_ms >= wait.min(60_000)
    })
}

/// A window picture that shows nothing: at least 90 % of the sampled pixels
/// share one colour (a white Chrome page that was not painting, with only its
/// tab strip different). Such a card shows the dark placeholder instead.
pub fn shot_looks_blank(samples: &[[u8; 3]]) -> bool {
    let Some(&first) = samples.first() else {
        return true;
    };
    let close = |a: [u8; 3], b: [u8; 3]| (0..3).all(|c| a[c].abs_diff(b[c]) <= 6);
    // The most common colour among the samples (few distinct values, so a scan is cheap).
    let main = samples
        .iter()
        .copied()
        .max_by_key(|c| samples.iter().filter(|o| close(*c, **o)).count())
        .unwrap_or(first);
    let same = samples.iter().filter(|c| close(main, **c)).count();
    same * 10 >= samples.len() * 9
}

/// How long a window Azr just handled ignores further minimize events.
pub const MINIMIZE_ECHO_MS: u64 = 3000;

/// A minimize event of a window Azr handled `handled_ms_ago` is Windows
/// repeating itself (or a refused park), unless the user brought the window
/// back since: then it is a new minimize and must go to the queue.
pub fn minimize_is_echo(handled_ms_ago: Option<u64>, brought_back: bool) -> bool {
    !brought_back && handled_ms_ago.is_some_and(|ms| ms < MINIMIZE_ECHO_MS)
}

/// Did the user bring the window back after Azr last handled its minimize?
/// `asked`: the minimize was held before it happened, so the window is still
/// up; a late report of the earlier minimize never is.
pub fn brought_back_since(
    asked: bool,
    raised_ms_ago: Option<u64>,
    handled_ms_ago: Option<u64>,
) -> bool {
    asked
        && raised_ms_ago
            .zip(handled_ms_ago)
            .is_some_and(|(raised, handled)| raised < handled)
}

/// Which minimized windows go into the queue, given `(hwnd, time_ms)` events.
/// A window minimized within [`BURST_MS`] of another window is part of a
/// Win+M / show-desktop burst and stays minimized.
pub fn minimizes_to_park(events: &[(isize, u64)]) -> Vec<isize> {
    let mut out: Vec<isize> = Vec::new();
    for &(w, t) in events {
        let burst = events
            .iter()
            .any(|&(o, u)| o != w && u.abs_diff(t) < BURST_MS);
        if !burst && !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

/// Safety net only: an intent older than this was never followed by its
/// foreground change and is forgotten. Not a guard against anything.
pub const INTENT_TTL_MS: u64 = 3000;

/// "The user (or Azr on their behalf) is about to activate this window":
/// queue card, Dock, Alt+Tab, mission, spotlight. `app` is the app of `hwnd`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent {
    pub hwnd: isize,
    pub app: Option<String>,
    pub age_ms: u64,
}

/// Does the foreground change to `fg` (of `fg_app`) fulfil a fresh intent?
/// The same window or any other window of the intended app counts.
pub fn intent_matches(intent: Option<&Intent>, fg: isize, fg_app: Option<&str>) -> bool {
    let Some(i) = intent else { return false };
    if i.age_ms > INTENT_TTL_MS {
        return false;
    }
    i.hwnd == fg || matches!((&i.app, fg_app), (Some(a), Some(b)) if a == b)
}

/// Facts about the window that just became the foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fg {
    /// A normal app window Stage manages (not own, not excluded, not refused).
    pub managed: bool,
    /// Sitting off-screen in the queue.
    pub parked: bool,
    /// Its app is already on the main screen.
    pub in_current: bool,
    /// Visible and not minimized.
    pub on_screen: bool,
    /// The user clicked or typed just before this change, after the last
    /// minimize/close Stage saw (see [`input_is_intent`]).
    pub recent_input: bool,
}

/// What Stage does about a foreground change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    /// Just record it.
    Ignore,
    /// A queued window got focus by accident (Windows picked the next window
    /// after a minimize or close): hand focus back, change no model.
    GiveFocusBack,
    /// An explicit switch: run the Stage switch for this app.
    Process,
    /// Right after a game: a window that came forward on its own joins the
    /// screen, nothing moves (see [`quiet_observe`]).
    Adopt,
}

/// Stage just came back after a game (`quiet`): until the user switches
/// through Azr (Dock, card, Alt+Tab, Launchpad: `explicit`), a window that comes
/// forward on its own (the LoL client restoring itself, Windows picking the
/// next window when the game closes) is adopted instead of switched to, so
/// nothing flies into the queue.
pub fn quiet_observe(decision: Observed, quiet: bool, explicit: bool) -> Observed {
    if quiet && !explicit && decision == Observed::Process {
        Observed::Adopt
    } else {
        decision
    }
}

/// Where each window lives, for putting it back after a game squeezes it.
/// `seen` is what the latest look found; a window missing from it (queued,
/// minimized or maximized just then) keeps its earlier home, or nothing would
/// bring it back after the match. Closed windows (not in `alive`) are dropped.
pub fn remember_places(
    earlier: &[(isize, crate::winrect::Rect)],
    seen: &[(isize, crate::winrect::Rect)],
    alive: &[isize],
) -> Vec<(isize, crate::winrect::Rect)> {
    let mut out = seen.to_vec();
    for (h, r) in earlier {
        if alive.contains(h) && !seen.iter().any(|(s, _)| s == h) {
            out.push((*h, *r));
        }
    }
    out
}

/// A window the user asked for sits off screen (`off_screen`) but Stage has
/// no record to put it back (`recorded`): bring it back anyway, or it stays
/// unreachable (bring from the Dock did nothing after a match).
pub fn rescue_needed(off_screen: bool, recorded: bool) -> bool {
    off_screen && !recorded
}

/// Intent-only rule: a queued window never comes back on its own.
/// Only a matching intent, or a window the user can really see and that is not
/// on the main screen yet (a new launch, a restore from the Dock), switches.
pub fn observe_decision(fg: &Fg, intent_matched: bool) -> Observed {
    if !fg.managed {
        Observed::Ignore
    } else if intent_matched {
        Observed::Process
    } else if fg.parked {
        // A queued window that took focus without an explicit Azr action (queue card,
        // Dock, Alt+Tab, Launchpad/Spotlight, tray) never comes on screen: guessing
        // from recent clicks brought apps in when the user closed another one.
        Observed::GiveFocusBack
    } else if fg.in_current || !fg.on_screen {
        Observed::Ignore
    } else {
        Observed::Process
    }
}

/// Recent user input counts when there is no minimize/close transition to
/// compare against. After a transition, any input newer than that event counts;
/// Windows may delay Stage timers in battery saver mode, so a fixed short input
/// window can expire before the foreground event is handled. The minimize
/// button click itself comes before its event, so it never counts.
pub const INPUT_WINDOW_MS: u64 = 400;

pub fn input_is_intent(input_age_ms: u64, disturbance_age_ms: Option<u64>) -> bool {
    match disturbance_age_ms {
        Some(disturbance_age) => disturbance_age > input_age_ms,
        None => input_age_ms <= INPUT_WINDOW_MS,
    }
}

/// After the Dock minimizes the foreground app, Windows hands focus to the
/// neighbour app within this time.
pub const DOCK_MINIMIZE_QUIET_MS: u64 = 800;

/// A foreground change this soon after a Dock minimize (and with no Azr
/// action behind it) is Windows picking the neighbour, not the user's choice.
/// Any keyboard/mouse input after the Dock minimize (`input_age_ms` younger than
/// the minimize) means the user chose: a click or native Alt+Tab is honoured.
pub fn dock_minimize_echo(
    ms_since_dock_minimize: Option<u64>,
    intent_matched: bool,
    input_age_ms: u64,
) -> bool {
    !intent_matched
        && ms_since_dock_minimize
            .is_some_and(|ms| ms < DOCK_MINIMIZE_QUIET_MS && input_age_ms >= ms)
}

/// Is this window still in the queue? One that a game or a display change
/// pulled on screen is, until it was put back once (`put_back`). If it is on
/// screen again after that, it is there to stay: the user sees and clicks it,
/// whatever the record says. One minimized while queued stays.
pub fn still_queued(recorded: bool, off_screen: bool, minimized: bool, put_back: bool) -> bool {
    off_screen || (recorded && (minimized || !put_back))
}

/// The window enters the queue anew: it may be put back once more.
pub fn queued_anew(tried: &mut Vec<isize>, hwnd: isize) {
    tried.retain(|h| *h != hwnd);
}

/// Parked windows (`(hwnd, alive, still_parked)`) that something (a game's
/// display mode, a work-area change) pulled on screen: they must be re-parked.
pub fn reconcile_targets(parked: &[(isize, bool, bool)]) -> Vec<isize> {
    parked
        .iter()
        .filter(|&&(_, alive, still)| alive && !still)
        .map(|&(h, _, _)| h)
        .collect()
}

/// Re-park targets minus windows already tried once: a refused re-park is
/// never retried (it would only spam and burn CPU while a game is up).
pub fn reconcile_targets_once(parked: &[(isize, bool, bool)], tried: &[isize]) -> Vec<isize> {
    reconcile_targets(parked)
        .into_iter()
        .filter(|h| !tried.contains(h))
        .collect()
}

/// Min gap between two reconcile passes.
pub const RECONCILE_GAP_MS: u64 = 500;

/// True when a reconcile pass may run (`last_ms` = previous pass, if any).
pub fn reconcile_due(last_ms: Option<u64>, now_ms: u64) -> bool {
    last_ms.is_none_or(|l| now_ms.saturating_sub(l) >= RECONCILE_GAP_MS)
}

/// Keeps only the windows Stage may manage: the fullscreen game's windows are
/// never observed, brought, parked or reconciled.
pub fn without_game_windows<T>(items: Vec<T>, is_game: impl Fn(&T) -> bool) -> Vec<T> {
    items.into_iter().filter(|i| !is_game(i)).collect()
}

/// Windows saved by the previous run (`(app, alive, still_parked)`) that go
/// back into the queue at startup: alive, still off-screen and named. Every
/// window stays parked; [`Stage::adopt`] ignores repeated apps.
pub fn adoptable(saved: &[(String, bool, bool)]) -> Vec<usize> {
    saved
        .iter()
        .enumerate()
        .filter(|(_, (app, alive, parked))| *alive && *parked && !app.is_empty())
        .map(|(i, _)| i)
        .collect()
}

/// Card key of one window split off from its app (the setting "minimize
/// windows separately"): `<app>#<hwnd>`. An app key is the app's path.
pub fn window_key(app: &str, hwnd: isize) -> String {
    format!("{app}#{hwnd}")
}

/// The app and, for a window card, its window. Only a trailing `#<number>`
/// counts, so a path that holds a `#` stays an app key.
pub fn split_key(key: &str) -> (&str, Option<isize>) {
    if let Some((app, n)) = key.rsplit_once('#') {
        if !app.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(h) = n.parse() {
                return (app, Some(h));
            }
        }
    }
    (key, None)
}

/// Two card keys of the same app (the app itself or its split-off windows).
pub fn same_app(a: &str, b: &str) -> bool {
    split_key(a).0 == split_key(b).0
}

/// The card a window belongs to: its own card once split off, else its app's.
pub fn card_key(app: &str, hwnd: isize, split: &[isize]) -> String {
    if split.contains(&hwnd) {
        window_key(app, hwnd)
    } else {
        app.to_string()
    }
}

/// Whether the card `key` holds the window `hwnd` of `app`: a window card
/// only its own window, an app card every window of the app not split off.
pub fn card_owns(key: &str, app: &str, hwnd: isize, split: &[isize]) -> bool {
    match split_key(key) {
        (k, Some(h)) => k == app && h == hwnd,
        (k, None) => k == app && !split.contains(&hwnd),
    }
}

/// The card a minimize button press sends to the queue: with the setting on
/// and another window of the app still on screen, only this window (its own
/// card); otherwise the whole app, as before.
pub fn minimize_key(app: &str, hwnd: isize, others_on_screen: bool, per_window: bool) -> String {
    if per_window && others_on_screen {
        window_key(app, hwnd)
    } else {
        app.to_string()
    }
}

pub type Group = Vec<String>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stage {
    /// Apps on the main screen. Oldest use first when `screen_apps > 1`.
    pub current: Group,
    pub strip: Vec<Group>,
    pub max: usize,
    /// How many windowed apps share the main screen (0 and 1: one app).
    pub screen_apps: usize,
    /// A full queue minimizes its oldest group to the Dock instead of
    /// returning it to the screen.
    pub overflow_to_dock: bool,
    /// Apps the queue sent to the Dock; they are not queued again until used.
    pub docked: Vec<String>,
    /// Apps seen maximized on the main screen (only tracked when apps are shared).
    pub maximized: Vec<String>,
    /// Apps that came onto the screen on their own (after a game), not by a
    /// switch or "add to Stage": they leave as single cards, never as a stack.
    pub loose: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub park: Vec<String>,
    pub show: Vec<String>,
    /// Apps to minimize to the Dock (queue overflow with `overflow_to_dock`).
    pub minimize: Vec<String>,
}

impl Stage {
    /// Sets the number of apps sharing the main screen. When sharing is on,
    /// old single-screen groups become separate queue cards instead of a fan
    /// of overlapping previews.
    pub fn set_screen_apps(&mut self, count: usize) {
        self.screen_apps = count.clamp(1, 3);
        if self.screen_apps > 1 {
            self.strip = std::mem::take(&mut self.strip)
                .into_iter()
                .flatten()
                .map(|app| vec![app])
                .collect();
        }
    }

    fn cap(&self) -> usize {
        if self.max == 0 {
            MAX_STRIP
        } else {
            self.max
        }
    }

    fn push_front_group(&mut self, g: Group) -> Vec<String> {
        if g.is_empty() {
            return Vec::new();
        }
        self.strip.insert(0, g);
        let cap = self.cap();
        if self.strip.len() > cap {
            self.strip.split_off(cap).into_iter().flatten().collect()
        } else {
            Vec::new()
        }
    }

    /// Queues `g` at the front. Groups pushed out of a full queue go back to
    /// the screen, or to the Dock when `overflow_to_dock` is set.
    fn queue_front(&mut self, g: Group, ch: &mut Change) {
        let dropped = self.push_front_group(g);
        ch.park.retain(|p| !dropped.contains(p));
        if self.overflow_to_dock {
            self.docked.extend(dropped.iter().cloned());
            ch.minimize.extend(dropped);
        } else {
            ch.show.extend(dropped);
        }
    }

    /// `prev` leaves the screen. With one app per screen a leftover crowd
    /// (several apps left on screen after a game) becomes one card per app,
    /// the last-used on top; with shared screens the group stays together.
    fn queue_leaving(&mut self, prev: Group, ch: &mut Change) {
        let crowd = prev.len() > 1 && prev.iter().any(|a| self.loose.contains(a));
        self.loose.retain(|a| !prev.contains(a));
        if self.screen_apps <= 1 && crowd {
            for a in prev {
                self.queue_front(vec![a], ch);
            }
        } else {
            self.queue_front(prev, ch);
        }
    }

    fn take_from_strip(&mut self, app: &str) -> Option<Group> {
        let i = self.strip.iter().position(|g| g.iter().any(|a| a == app))?;
        Some(self.strip.remove(i))
    }

    /// Windows that have their own card (on screen or queued).
    pub fn split_windows(&self) -> Vec<isize> {
        self.current
            .iter()
            .chain(self.strip.iter().flatten())
            .filter_map(|k| split_key(k).1)
            .collect()
    }

    /// Another card of `key`'s app is on screen (a split window and its app).
    pub(crate) fn sibling_on_screen(&self, key: &str) -> bool {
        self.current.iter().any(|a| a != key && same_app(a, key))
    }

    /// Whether the card `key`'s windows are on screen: the card itself, or
    /// for a window card that rejoined its app, the app.
    pub fn on_screen(&self, key: &str) -> bool {
        self.current.iter().any(|a| a == key)
            || matches!(split_key(key), (app, Some(_)) if self.current.iter().any(|a| a == app))
    }

    pub fn contains(&self, app: &str) -> bool {
        self.current.iter().any(|a| a == app)
            || self.strip.iter().any(|g| g.iter().any(|a| a == app))
    }

    /// Replaces the set of apps known to be maximized with what the windows
    /// really are now (the model cannot see a restore done in place).
    pub fn set_maximized(&mut self, apps: &[String]) {
        self.maximized = apps.to_vec();
    }

    /// The user switched to `app` (Alt+Tab, click, Dock, new window).
    pub fn focus(&mut self, app: &str, running: &[String]) -> Change {
        self.focus_ex(app, running, false)
    }

    /// Like [`Stage::focus`]; `maximized` says the app's window is maximized
    /// or fullscreen, which makes it stand alone when apps are shared.
    pub fn focus_ex(&mut self, app: &str, running: &[String], maximized: bool) -> Change {
        let mut ch = Change::default();
        self.docked.retain(|a| a != app);
        if self.screen_apps <= 1 {
            self.maximized.clear();
        }
        if !self.current.iter().any(|a| a == app) && self.sibling_on_screen(app) {
            // A window of an app already on screen joins it, sending nothing
            // away. Back beside its app it is one of the app's windows again
            // (its card is gone: no extra screen slot, no split left behind).
            let incoming = self
                .take_from_strip(app)
                .unwrap_or_else(|| vec![app.to_string()]);
            for a in incoming {
                let (owner, window) = split_key(&a);
                if window.is_none() {
                    // The app's own windows on screen rejoin it.
                    self.current
                        .retain(|c| !matches!(split_key(c), (o, Some(_)) if o == owner));
                }
                if window.is_some() && self.current.iter().any(|c| c == owner) {
                    ch.show.push(a.clone());
                } else if !self.current.contains(&a) {
                    ch.show.push(a.clone());
                    self.current.push(a);
                }
            }
        } else if self.screen_apps > 1 {
            self.focus_shared(app, maximized, &mut ch);
        } else if !self.current.iter().any(|a| a == app) {
            let incoming = self
                .take_from_strip(app)
                .unwrap_or_else(|| vec![app.to_string()]);
            let prev = std::mem::replace(&mut self.current, incoming.clone());
            ch.park.extend(prev.iter().cloned());
            ch.show.extend(incoming);
            self.queue_leaving(prev, &mut ch);
        }
        if self.screen_apps <= 1 && self.current.len() > 1 {
            // Current is kept in order of use: the app used last is last.
            if let Some(i) = self.current.iter().position(|a| a == app) {
                let a = self.current.remove(i);
                self.current.push(a);
            }
        }
        for a in running {
            if !self.contains(a)
                && !self.on_screen(a)
                && !self.docked.contains(a)
                && self.strip.len() < self.cap()
            {
                self.strip.push(vec![a.clone()]);
                if !ch.park.contains(a) {
                    ch.park.push(a.clone());
                }
            }
        }
        ch
    }

    /// Several windowed apps share the main screen: the least recently used
    /// ones make room, and a maximized app takes the screen alone.
    fn focus_shared(&mut self, app: &str, maximized: bool, ch: &mut Change) {
        let mut leaving: Vec<String> = Vec::new();
        self.maximized.retain(|a| a != app);
        if maximized {
            self.maximized.push(app.to_string());
        } else {
            // A windowed app does not share the screen with a maximized one.
            let (big, rest): (Vec<String>, Vec<String>) = std::mem::take(&mut self.current)
                .into_iter()
                .partition(|a| self.maximized.contains(a));
            self.current = rest;
            leaving = big;
        }
        if let Some(i) = self.current.iter().position(|a| a == app) {
            let a = self.current.remove(i);
            self.current.push(a);
            if maximized {
                leaving = self.current.drain(..self.current.len() - 1).collect();
            }
        } else {
            let incoming = self
                .take_from_strip(app)
                .unwrap_or_else(|| vec![app.to_string()]);
            if maximized {
                leaving = std::mem::take(&mut self.current);
            } else {
                while !self.current.is_empty()
                    && self.current.len() + incoming.len() > self.screen_apps
                {
                    leaving.push(self.current.remove(0));
                }
            }
            ch.show.extend(incoming.iter().cloned());
            self.current.extend(incoming);
        }
        for a in leaving {
            ch.park.push(a.clone());
            self.queue_front(vec![a], ch);
        }
    }

    /// The user pressed minimize on a window of `app`: it goes to the front of
    /// the queue (with several apps shared, only that app; otherwise its whole
    /// group). Already in the queue: nothing happens.
    pub fn minimize(&mut self, app: &str) -> Change {
        if self.strip.iter().any(|g| g.iter().any(|a| a == app)) {
            return Change::default();
        }
        let on_screen = self.current.iter().position(|a| a == app);
        let group = match on_screen {
            // Apps left on screen after a game (`loose`) are not a group the
            // user built: one minimizing itself leaves the others in place.
            Some(i)
                if self.screen_apps > 1
                    || self.sibling_on_screen(app)
                    || self.loose.iter().any(|a| a == app) =>
            {
                self.loose.retain(|a| a != app);
                vec![self.current.remove(i)]
            }
            Some(_) => std::mem::take(&mut self.current),
            None => vec![app.to_string()],
        };
        let mut ch = Change {
            park: group.clone(),
            ..Default::default()
        };
        self.queue_leaving(group, &mut ch);
        ch
    }

    /// Stage comes back after a game: what is on screen stays on screen as it
    /// is (queued windows stay queued). Moves nothing.
    pub fn resume_quiet(&mut self, on_screen: &[String]) -> Change {
        // Their windows are on screen, so leftover queue cards (Stage was off
        // while a game ran and the windows came back) must go.
        for a in on_screen {
            for g in &mut self.strip {
                g.retain(|x| x != a);
            }
        }
        self.strip.retain(|g| !g.is_empty());
        for a in on_screen {
            self.adopt_on_screen(a);
        }
        Change::default()
    }

    /// `app` is on screen now without a switch: it joins the main screen,
    /// nothing leaves.
    pub fn adopt_on_screen(&mut self, app: &str) {
        // The queue card stays: a parked window may only flicker on screen.
        if !self.current.iter().any(|a| a == app) {
            self.docked.retain(|a| a != app);
            self.current.push(app.to_string());
            if !self.loose.iter().any(|a| a == app) {
                self.loose.push(app.to_string());
            }
        }
    }

    pub fn add_to_stage(&mut self, app: &str) -> Change {
        let mut ch = Change::default();
        if self.current.iter().any(|a| a == app) {
            return ch;
        }
        let grp = self
            .take_from_strip(app)
            .unwrap_or_else(|| vec![app.to_string()]);
        self.loose.retain(|l| *l != app);
        for a in &grp {
            self.loose.retain(|l| l != a);
        }
        for a in grp {
            if !self.current.contains(&a) {
                ch.show.push(a.clone());
                self.current.push(a);
            }
        }
        ch
    }

    pub fn remove_from_stage(&mut self, app: &str) -> Change {
        let mut ch = Change::default();
        if self.current.len() > 1 {
            if let Some(i) = self.current.iter().position(|a| a == app) {
                let a = self.current.remove(i);
                ch.park.push(a.clone());
                self.queue_front(vec![a], &mut ch);
            }
        }
        ch
    }

    pub fn desktop(&mut self) -> Change {
        let g = std::mem::take(&mut self.current);
        let mut ch = Change {
            park: g.clone(),
            ..Default::default()
        };
        self.queue_leaving(g, &mut ch);
        ch
    }

    /// Startup: apps whose windows are still parked from the previous run go
    /// straight back into the queue, nothing comes on screen. Returns the apps
    /// that do not fit the queue (the caller puts them back on screen).
    pub fn adopt(&mut self, apps: &[String]) -> Vec<String> {
        let mut rejected = Vec::new();
        for a in apps {
            if self.contains(a) {
                continue;
            }
            if self.strip.len() < self.cap() {
                self.strip.push(vec![a.clone()]);
            } else {
                rejected.push(a.clone());
            }
        }
        rejected
    }

    pub fn prune(&mut self, running: &[String]) {
        self.current.retain(|a| running.contains(a));
        self.loose.retain(|a| running.contains(a));
        for g in &mut self.strip {
            g.retain(|a| running.contains(a));
        }
        self.strip.retain(|g| !g.is_empty());
        self.docked.retain(|a| running.contains(a));
        self.maximized.retain(|a| running.contains(a));
    }
}

/// How long a full-screen animation overlay may stay up: the animation plus a
/// safety margin, after which it is hidden no matter what.
pub fn overlay_deadline(anim_ms: u32) -> u32 {
    anim_ms.saturating_add(500)
}

/// Whether the right-hand window strip should be on screen.
/// `blocked` = fullscreen app, game mode, busy display change or Stage paused: always hides.
/// Pinned strips hide only under a maximized app; auto-hide strips hide under any
/// window. `peek` (the mouse at the screen edge) brings either one back.
pub fn strip_wanted(
    pinned: bool,
    overlapped: bool,
    maximized: bool,
    peek: bool,
    blocked: bool,
) -> bool {
    if blocked {
        return false;
    }
    let covered = if pinned { maximized } else { overlapped };
    peek || !covered
}

#[cfg(test)]
mod tests {
    #[test]
    fn minimizing_a_window_already_in_the_queue_keeps_its_card() {
        assert!(!park_refused(true, true));
        // Moved back on screen, or never put away by Stage: really refused.
        assert!(park_refused(false, true));
        assert!(park_refused(true, false));
        assert!(park_refused(false, false));
    }

    #[test]
    fn minimizing_three_apps_at_once_does_not_flicker_forever() {
        use super::{minimize_is_echo, minimizes_to_park};
        // Claude, VS Code, Chrome minimized together (Win+M, a screen takeover).
        let burst = [(1, 0), (2, 5), (3, 9)];
        // A multi-app burst is not queued: Stage minimizes them again itself.
        assert!(minimizes_to_park(&burst).is_empty());
        // That re-minimize comes back as minimize events a few ms later. Stage
        // recorded it as its own, so it is an echo: no restore, no new round.
        for _ in [1, 2, 3] {
            assert!(minimize_is_echo(Some(4), false));
        }
        // A window Stage never touched is a real minimize.
        assert!(!minimize_is_echo(None, false));
    }

    #[test]
    fn a_window_windows_refuses_to_capture_is_not_retried_forever() {
        let wanted = vec![("msinfo".to_string(), 7), ("notepad".to_string(), 8)];
        // msinfo32 was refused once: go on to the next app, never back to it.
        assert_eq!(
            next_live_capture(&wanted, &[], &[7]),
            Some(("notepad".to_string(), 8))
        );
        assert_eq!(
            next_live_capture(&wanted, &["notepad".to_string()], &[7]),
            None
        );
    }

    #[test]
    fn live_captures_start_in_strip_order() {
        let wanted = vec![("a".to_string(), 1), ("b".to_string(), 2)];
        assert_eq!(
            next_live_capture(&wanted, &[], &[]),
            Some(("a".to_string(), 1))
        );
        assert_eq!(next_live_capture(&[], &[], &[]), None);
    }

    #[test]
    fn live_capture_budget_drops_fast_and_recovers_only_after_headroom() {
        let mut budget = LiveCaptureBudget::default();
        assert_eq!(budget.limit(), usize::MAX);
        assert_eq!(budget.update(73, 50, 1_000), 3);
        assert_eq!(budget.update(90, 50, 2_000), 1);
        assert_eq!(budget.update(40, 60, 3_000), 1);
        assert_eq!(budget.update(40, 60, 12_999), 1);
        assert_eq!(budget.update(40, 60, 13_000), 3);
        assert_eq!(budget.update(50, 60, 14_000), 3);
        assert_eq!(budget.update(50, 60, 28_999), 3);
        assert_eq!(budget.update(50, 60, 29_000), usize::MAX);
    }

    #[test]
    fn live_capture_budget_requires_both_cpu_and_ram_headroom() {
        let mut budget = LiveCaptureBudget::default();
        assert_eq!(budget.update(40, 83, 0), 3);
        assert_eq!(budget.update(40, 60, 1_000), 3);
        assert_eq!(budget.update(59, 60, 2_000), 3);
        assert_eq!(budget.update(57, 60, 3_000), 3);
    }

    #[test]
    fn four_full_size_queue_cards_stay_live() {
        // Measured on the 2560x1440 screen: four cards estimate 248 MiB all,
        // 108 MiB for three, 42 MiB for one. That must not drop a card.
        let mut budget = LiveCaptureBudget::default();
        assert!(!budget.update_capture_mib(248, 108, 42));
        assert_eq!(budget.tier(), 0);
        // Really heavy surfaces still step down.
        assert!(budget.update_capture_mib(420, 108, 42));
        assert_eq!(budget.tier(), 1);
    }

    #[test]
    fn chrome_that_would_not_park_is_managed_again_after_a_while() {
        assert!(refusal_active(1_000));
        assert!(!refusal_active(REFUSAL_TTL_MS));
    }

    #[test]
    fn closing_the_last_app_of_the_queue_gives_back_one_thing_at_a_time() {
        let mut live = 3;
        let mut steps = 0;
        while queue_release(live) == QueueRelease::OnePicture {
            live -= 1;
            steps += 1;
        }
        assert_eq!((live, steps), (0, 3));
        assert_eq!(queue_release(0), QueueRelease::Rest);
        // Given back long before the user could notice the memory.
        assert!(QUEUE_RELEASE_STEP_MS * 10 < 1_000);
    }

    #[test]
    fn discord_leaves_as_soon_as_zalo_is_clicked_in_the_dock() {
        assert!(makes_room(true, false, false));
        // An app Stage leaves alone, a card (it flies by itself), already there.
        assert!(!makes_room(false, false, false));
        assert!(!makes_room(true, true, false));
        assert!(!makes_room(true, false, true));

        // Zalo has no window yet at the click: Discord goes all the same.
        let mut st = Stage {
            current: vec!["discord".into()],
            ..Stage::default()
        };
        let awake = ["discord".to_string()];
        assert_eq!(st.focus("zalo", &awake).park, ["discord"]);
        // Looked at again before Zalo is up: Discord does not come back.
        st.prune(&awake);
        assert_eq!(st.strip, [["discord".to_string()]]);
        // Zalo never wakes up: Discord may come back. Closed meanwhile: not.
        let left = ["discord".to_string()];
        assert_eq!(room_unused(&st, &left), Some(&left[0]));
        assert_eq!(room_unused(&st, &["gone".to_string()]), None);
        // Zalo is up: it is the one on screen, nothing else moves.
        let up = ["discord".to_string(), "zalo".to_string()];
        assert!(st.focus("zalo", &up).park.is_empty());
        assert_eq!(room_unused(&st, &left), None);
        assert_eq!(st.current, ["zalo"]);
    }

    #[test]
    fn clicking_zalos_picture_in_the_dock_flies_its_card_out() {
        let strip = vec![vec!["zalo.exe".to_string()], vec!["chrome.exe#9".into()]];
        let parked = [(5, "zalo.exe"), (9, "chrome.exe#9"), (7, "gone.exe")];
        assert_eq!(card_of_window(&strip, parked, 5), Some("zalo.exe"));
        // Two Chrome windows: the picture clicked is the one that comes.
        assert_eq!(card_of_window(&strip, parked, 9), Some("chrome.exe#9"));
        // Parked with no card, on screen, closed: the plain way.
        assert_eq!(card_of_window(&strip, parked, 7), None);
        assert_eq!(card_of_window(&strip, parked, 1), None);
        assert_eq!(card_of_window(&[], [], 5), None);
    }

    #[test]
    fn the_next_card_reuses_the_queue_window_unless_the_scale_changed() {
        assert!(keeps_queue_window(1.75, 1.75));
        assert!(!keeps_queue_window(1.75, 1.25));
    }

    #[test]
    fn hiding_the_strip_briefly_does_not_close_the_live_previews() {
        // The strip hides and shows many times a minute as windows come and go.
        assert!(LIVE_RELEASE_GRACE_MS >= 15_000);
        // ...but a strip left hidden still gives its GPU memory back.
        assert!(LIVE_RELEASE_GRACE_MS <= 60_000);
    }

    #[test]
    fn a_playing_video_card_keeps_its_frame_rate() {
        assert_eq!(live_poll_ms(false, 0), 100);
        assert_eq!(live_poll_ms(false, LIVE_QUIET_POLLS - 1), 100);
    }

    #[test]
    fn still_cards_are_polled_slowly_until_something_moves_or_is_hovered() {
        assert_eq!(live_poll_ms(false, LIVE_QUIET_POLLS), 250);
        assert_eq!(live_poll_ms(false, u32::MAX), 250);
        assert_eq!(live_poll_ms(true, u32::MAX), 50);
    }

    #[test]
    fn two_windows_of_one_app_get_independent_minimize_cards() {
        let app = r"c:\program files\google\chrome\application\chrome.exe";
        let first = minimize_key(app, 101, true, true);
        let second = minimize_key(app, 202, true, true);
        assert_ne!(first, second);
        let split = [101, 202];
        assert!(card_owns(&first, app, 101, &split));
        assert!(card_owns(&second, app, 202, &split));
        assert!(!card_owns(&first, app, 202, &split));
    }

    use super::*;

    #[test]
    fn refused_repark_is_not_retried() {
        let parked = [(1, true, false), (2, true, false)];
        assert_eq!(reconcile_targets_once(&parked, &[]), vec![1, 2]);
        assert_eq!(reconcile_targets_once(&parked, &[1]), vec![2]);
        assert!(reconcile_due(None, 0));
        assert!(!reconcile_due(Some(1000), 1300));
        assert!(reconcile_due(Some(1000), 1500));
    }

    #[test]
    fn game_window_is_never_managed_by_stage() {
        let wins = vec![(1isize, 2308u32), (2, 11936), (3, 500)];
        let kept = without_game_windows(wins, |(_, pid)| *pid == 11936);
        assert_eq!(kept, vec![(1, 2308), (3, 500)]);
    }

    #[test]
    fn overlay_always_has_a_hide_deadline_after_the_animation() {
        assert_eq!(overlay_deadline(280), 780);
        assert_eq!(overlay_deadline(0), 500);
        assert_eq!(overlay_deadline(u32::MAX), u32::MAX);
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn switching_moves_previous_group_to_strip_front_and_parks_it() {
        let mut st = Stage::default();
        let running = s(&["a", "b", "c"]);
        st.focus("a", &running);
        let ch = st.focus("b", &running);
        assert_eq!(st.current, s(&["b"]));
        assert_eq!(st.strip[0], s(&["a"]));
        assert!(ch.park.contains(&"a".to_string()));
        assert!(ch.show.contains(&"b".to_string()));
    }

    #[test]
    fn focusing_a_strip_app_removes_it_from_strip() {
        let mut st = Stage::default();
        let running = s(&["a", "b"]);
        st.focus("a", &running);
        st.focus("b", &running);
        st.focus("a", &running);
        assert_eq!(st.current, s(&["a"]));
        assert_eq!(st.strip, vec![s(&["b"])]);
    }

    #[test]
    fn strip_is_capped_and_pruned() {
        let mut st = Stage::default();
        let running: Vec<String> = (0..10).map(|i| format!("app{i}")).collect();
        for r in &running {
            st.focus(r, &running);
        }
        assert!(st.strip.len() <= MAX_STRIP);
        st.prune(&s(&["app9"]));
        assert!(st.strip.is_empty());
        assert_eq!(st.current, s(&["app9"]));
    }

    #[test]
    fn same_app_focus_is_idempotent() {
        let mut st = Stage::default();
        let running = s(&["a", "b"]);
        st.focus("a", &running);
        let before = st.clone();
        let ch = st.focus("a", &running);
        assert_eq!(st, before);
        assert!(ch.show.is_empty());
    }

    #[test]
    fn add_and_remove_group_members() {
        let mut st = Stage::default();
        let running = s(&["a", "b", "c"]);
        st.focus("a", &running);
        let ch = st.add_to_stage("b");
        assert_eq!(st.current, s(&["a", "b"]));
        assert_eq!(ch.show, s(&["b"]));
        assert!(!st.strip.iter().any(|g| g.contains(&"b".to_string())));
        let ch = st.focus("c", &running);
        assert_eq!(ch.park, s(&["a", "b"]));
        assert_eq!(st.strip[0], s(&["a", "b"]));
        let ch = st.focus("b", &running);
        assert_eq!(st.current, s(&["a", "b"]));
        assert_eq!(ch.show, s(&["a", "b"]));
        let ch = st.remove_from_stage("b");
        assert_eq!(st.current, s(&["a"]));
        assert_eq!(ch.park, s(&["b"]));
        assert_eq!(st.strip[0], s(&["b"]));
    }

    #[test]
    fn desktop_parks_everything() {
        let mut st = Stage::default();
        let running = s(&["a", "b"]);
        st.focus("a", &running);
        st.add_to_stage("b");
        let ch = st.desktop();
        assert!(st.current.is_empty());
        assert_eq!(ch.park, s(&["a", "b"]));
        assert_eq!(st.strip[0], s(&["a", "b"]));
    }

    #[test]
    fn cannot_remove_last_app_from_stage() {
        let mut st = Stage::default();
        st.focus("a", &s(&["a"]));
        let ch = st.remove_from_stage("a");
        assert!(ch.park.is_empty());
        assert_eq!(st.current, s(&["a"]));
    }

    #[test]
    fn custom_cap_drops_oldest_group_back_to_screen() {
        let mut st = Stage {
            max: 2,
            ..Default::default()
        };
        let running: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        st.focus("a", &running);
        st.focus("b", &running);
        let ch = st.focus("c", &running);
        assert!(st.strip.len() <= 2);
        for g in st.strip.iter() {
            for a in g {
                assert!(!ch.show.contains(a));
            }
        }
    }
}

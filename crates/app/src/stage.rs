use crate::popup::Popup;
use crate::{motion, paths, prefs};
use azr_core::stage::{self as rules, Change, Fg, Intent, Observed, Stage};
use azr_platform::icons::{self, Bitmap};
use azr_platform::log;
use azr_platform::wins::park::{self, Parked};
use azr_platform::wins::{enumerate, focus, snapshot, tracker};
use azr_ui::capture::{self, Capture};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{
    CompositionBrush, CompositionStretch, CompositionSurfaceBrush, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows_numerics::{Matrix4x4, Vector2, Vector3};

#[path = "stage_after_game.rs"]
mod after_game;
#[path = "stage_fx.rs"]
mod fx_flight;
#[path = "stage_minimize.rs"]
mod minimize;
#[path = "stage_screens.rs"]
mod screens;
#[path = "stage_cbt_hook.rs"]
mod stage_cbt_hook;
#[path = "stage_window_cards.rs"]
mod window_cards;
#[path = "stage_winops.rs"]
mod winops;

const WM_FG: u32 = WM_APP + 110;
const WM_LOC: u32 = WM_APP + 111;
const WM_EDGE_IN: u32 = WM_APP + 112;
const WM_EDGE_OUT: u32 = WM_APP + 113;
const WM_SHOT_READY: u32 = WM_APP + 114;
const WM_MIN: u32 = WM_APP + 115;
const WM_PARKED: u32 = WM_APP + 116;
const WM_FRONT: u32 = WM_APP + 117;
/// Take the focus back from a queued window ([`St::give_focus_back`]).
const WM_GIVE_BACK: u32 = WM_APP + 119;
/// Start the flight laid out by [`St::queue_fly`].
const WM_FLY: u32 = WM_APP + 120;
/// A window is growing out of its Dock icon (hwnd in wparam).
const WM_MAKE_ROOM: u32 = WM_APP + 121;
const WM_CBT_MINIMIZE: u32 = WM_APP + 118;
const WM_MOUSELEAVE: u32 = 0x02A3;
const T_FG: usize = 1;
const T_FLY: usize = 2;
const T_SHOT: usize = 3;
const T_OVERLAP: usize = 4;
const T_HIDE: usize = 5;
const T_PEEK: usize = 6;
const T_FLYEND: usize = 7;
const T_LIVE: usize = 8;
// Poll often enough for moving video to stay visibly live in the queue cards.
const T_MIN: usize = 9;
/// Starts live captures one window per tick, after the strip is drawn.
const T_LIVE_SYNC: usize = 10;
const T_LIVE_GRACE: usize = 11;
/// A maximized app is put back under the flying picture (`early_restore_delay_ms`).
const T_FLYPRE: usize = 12;

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}

fn windows_boot_stamp() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let uptime = unsafe { GetTickCount64() } / 1_000;
    now.saturating_sub(uptime)
}

fn live_budget_path() -> std::path::PathBuf {
    paths::config_dir().join("stage-live-budget")
}

fn load_live_budget() -> rules::LiveCaptureBudget {
    let Ok(text) = std::fs::read_to_string(live_budget_path()) else {
        return rules::LiveCaptureBudget::default();
    };
    let mut fields = text.split_whitespace();
    let Some(boot) = fields.next().and_then(|v| v.parse::<u64>().ok()) else {
        return rules::LiveCaptureBudget::default();
    };
    let Some(tier) = fields.next().and_then(|v| v.parse::<u8>().ok()) else {
        return rules::LiveCaptureBudget::default();
    };
    // Wall clock and uptime are sampled separately at whole-second
    // precision, so the derived boot stamp can differ by a second or two
    // between save and load during the same Windows session.
    if boot.abs_diff(windows_boot_stamp()) <= 3 {
        rules::LiveCaptureBudget::from_tier(tier)
    } else {
        rules::LiveCaptureBudget::default()
    }
}

fn save_live_budget(budget: rules::LiveCaptureBudget) {
    let path = live_budget_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        path,
        format!("{} {}\n", windows_boot_stamp(), budget.tier()),
    );
}

fn strip_interaction_locked(flying: bool, foreground_handoff: bool, reflowing: bool) -> bool {
    flying || foreground_handoff || reflowing
}

const TILT_HOVER: f32 = 8.0;

type Rect = (f32, f32, f32, f32);

struct Slot {
    apps: Vec<String>,
    rect: Rect,
    card: Rect,
    cont: ContainerVisual,
    cards: Vec<SpriteVisual>,
    brushes: Vec<(String, CompositionSurfaceBrush)>,
    label: Option<SpriteVisual>,
}

struct StripUi {
    popup: Popup,
    dpi: f32,
    w: f32,
    slots: Vec<Slot>,
    hover: Option<usize>,
    tracking: bool,
    shown: bool,
    right: bool,
    /// While rows are moving, their final rectangles are not their visible hit
    /// targets yet. Ignore clicks until the queue settles rather than replaying
    /// stale coordinates against a different app.
    reflow_until: Option<std::time::Instant>,
}

/// A flight laid out but not started: laying the queue out and starting the
/// flight in one message froze Azr for 27-29 ms.
struct FlyNext {
    items: Vec<(Bitmap, Rect, Rect)>,
    show: Vec<String>,
    activate: isize,
    spare: Option<Popup>,
    /// Only making room for a window from the Dock (`quick_leave_ms`).
    quick: bool,
}

struct Fly {
    popup: Popup,
    show: Vec<String>,
    activate: isize,
    started: std::time::Instant,
}

fn incoming_flight(show: Option<&[String]>, app: &str) -> bool {
    show.is_some_and(|apps| apps.iter().any(|shown| shown == app))
}

type ShotRequest = (String, isize);
type ShotResult = (String, isize, Option<Bitmap>);
type DisplayLayout = (i32, i32, i32, i32, u32);

fn display_layout() -> DisplayLayout {
    let display = crate::display::selected();
    let (width, height) = display.size();
    let (left, top) = display.origin();
    let dpi = display.dpi() * prefs::ui_scale();
    (width, height, left, top, dpi.to_bits())
}

struct ShotWorker {
    requests: SyncSender<ShotRequest>,
    results: Receiver<ShotResult>,
}

impl ShotWorker {
    fn start(ctl: isize) -> Option<Self> {
        let (requests, work) = mpsc::sync_channel::<ShotRequest>(4);
        let (done, results) = mpsc::sync_channel(4);
        std::thread::Builder::new()
            .name("stage-previews".into())
            .spawn(move || {
                while let Ok((app, hwnd)) = work.recv() {
                    let bitmap = snapshot::capture(hwnd, 3)
                        .map(|shot| crate::window_dots::dress(hwnd, shot).bmp);
                    if done.send((app, hwnd, bitmap)).is_err() {
                        break;
                    }
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(ctl as *mut _)),
                            WM_SHOT_READY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

struct St {
    ctl: HWND,
    comp: Compositor,
    gfx: Option<Gfx>,
    live_gfx: Option<Gfx>,
    live: HashMap<String, Capture>,
    live_budget: rules::LiveCaptureBudget,
    live_health_log_ms: u64,
    /// Live polls in a row without a new frame (`rules::live_poll_ms`).
    live_quiet: u32,
    /// The strip is hidden and its live sessions wait for `T_LIVE_GRACE`.
    live_grace: bool,
    /// When the last card landed: live captures wait `LIVE_AFTER_FLY_MS`.
    fly_landed: Option<std::time::Instant>,
    live_gfx_opening: Option<Receiver<windows_core::Result<azr_ui::gfx::HardwareDevice>>>,
    /// Windows that refused a live capture: not tried again while parked.
    live_refused: Vec<isize>,
    /// The capture being opened off the UI thread: (app, window, answer).
    live_opening: Option<(
        String,
        isize,
        std::sync::mpsc::Receiver<windows_core::Result<capture::Opened>>,
    )>,
    cbt_hook: Option<stage_cbt_hook::MinimizeHook>,
    active: bool,
    model: Stage,
    parked: Vec<(Parked, String)>,
    shots: HashMap<String, Bitmap>,
    /// GPU copies of `shots`, so a rebuild does not upload every card again.
    shot_surf: HashMap<String, (u64, windows::UI::Composition::CompositionDrawingSurface)>,
    placeholder_surf: Option<windows::UI::Composition::CompositionDrawingSurface>,
    /// Rendered title textures survive queue reflows; text rasterization and
    /// upload are slow enough to make a minimize visibly pause on first use.
    title_surf: HashMap<
        (String, i32, i32),
        (
            windows::UI::Composition::CompositionDrawingSurface,
            i32,
            i32,
        ),
    >,
    shot_worker: Option<ShotWorker>,
    /// Cards that came out blank: how often, and when last.
    shot_failed: HashMap<String, (u32, std::time::Instant)>,
    shot_pending: HashMap<String, isize>,
    /// Windows whose pre-park capture came back blank: not retried.
    no_shot: std::collections::HashSet<isize>,
    /// Windows whose re-park was already tried once (never retried).
    repark_tried: Vec<isize>,
    last_reconcile_ms: Option<u64>,
    shot_rebuild_pending: bool,
    icons: HashMap<String, Option<Bitmap>>,
    /// Icons asked from the window-ops worker, not back yet.
    icon_pending: std::collections::HashSet<String>,
    strip: Option<StripUi>,
    edge: Option<crate::strip::Strip>,
    /// The window (and screen edge) of an emptied queue, hidden, for the next
    /// card: making and destroying them froze Azr as cards came and went.
    spare_strip: Option<(StripUi, Option<crate::strip::Strip>)>,
    fly: Option<Fly>,
    fly_next: Option<FlyNext>,
    /// The apps that last made room for a window from the Dock.
    room_left: Vec<String>,
    /// The next flight only makes room for a window from the Dock.
    quick_leave: bool,
    dying: Option<Popup>,
    /// The emptied, hidden window of the last flight, for the next one.
    spare_fly: Option<Popup>,
    /// The departing fly image stays visible until the restored HWND is
    /// foregrounded, so Stage does not expose the desktop during the handoff.
    front_pending: Option<isize>,
    hold: Vec<String>,
    peek: bool,
    /// Our own "give focus back" went to the desktop: that echo is not a click.
    release_echo: Option<std::time::Instant>,
    /// Last external foreground window (a destroy of it must be observed).
    last_fg: isize,
    refused: Vec<String>,
    /// When each `refused` app was refused; entries lapse (`rules::refusal_active`).
    refused_at: Vec<(String, std::time::Instant)>,
    /// Back after a game: windows that come forward on their own join the
    /// screen until the user's own switch (`rules::quiet_observe`).
    quiet: bool,
    cfg: (bool, u8, u8, u8, u8, u8),
    /// Stage's popup and slots are screen-sized; rebuild them after game mode
    /// changes the selected display resolution or DPI.
    layout: Option<DisplayLayout>,
    min: minimize::MinState,
}

static PAUSED: std::sync::Mutex<Vec<(String, Vec<String>)>> = std::sync::Mutex::new(Vec::new());

fn take_paused(app: Option<&str>) -> Vec<Vec<String>> {
    let Ok(mut g) = PAUSED.lock() else {
        return vec![];
    };
    let mut out = Vec::new();
    g.retain(|(a, ids)| {
        if app.map(|x| x == a).unwrap_or(true) {
            out.push(ids.clone());
            false
        } else {
            true
        }
    });
    out
}

fn excluded(app: &str) -> bool {
    let app = app_of(app);
    if app
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("taskmgr.exe"))
    {
        return true;
    }
    let Ok(t) = std::fs::read_to_string(paths::config_dir().join("stage_exclude.txt")) else {
        return false;
    };
    t.lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .any(|l| !l.is_empty() && !l.starts_with('#') && app.contains(&l))
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    ST.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

/// The window an explicit switch (Dock, Alt+Tab, mission, preview click) is
/// about to activate. Consumed by the foreground change that fulfils it.
static INTENT: std::sync::Mutex<Option<(isize, std::time::Instant)>> = std::sync::Mutex::new(None);

/// Call right before activating `hwnd` on the user's behalf, so Stage treats
/// the resulting foreground change as a switch instead of ignoring it.
pub fn note_intent(hwnd: isize) {
    if hwnd != 0 {
        let now = std::time::Instant::now();
        *INTENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((hwnd, now));
        let mut raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
        raised.retain(|(h, t)| {
            *h != hwnd && t.elapsed().as_millis() < rules::MINIMIZE_ECHO_MS as u128
        });
        raised.push((hwnd, now));
    }
}

/// Windows the user lately asked to have in front; unlike [`INTENT`] not
/// consumed by the foreground change.
static RAISED: std::sync::Mutex<Vec<(isize, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

fn raised_ms_ago(hwnd: isize) -> Option<u64> {
    let raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    let (_, at) = raised.iter().find(|(h, _)| *h == hwnd)?;
    Some(at.elapsed().as_millis() as u64)
}

fn clear_intent() {
    *INTENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The fresh intent (hwnd, age in ms), if any. Old ones are dropped.
fn peek_intent() -> Option<(isize, u64)> {
    let mut g = INTENT.lock().unwrap_or_else(|e| e.into_inner());
    let (h, at) = (*g)?;
    let age = at.elapsed().as_millis() as u64;
    if age > rules::INTENT_TTL_MS {
        *g = None;
        return None;
    }
    Some((h, age))
}

fn hook(ev: u32, hwnd: isize) {
    let target = ST.with(|c| {
        c.try_borrow().ok().and_then(|b| {
            b.as_ref().map(|s| {
                let known = hwnd == s.last_fg || s.parked.iter().any(|(p, _)| p.hwnd == hwnd);
                (s.ctl, s.active, known)
            })
        })
    });
    let Some((ctl, true, known)) = target else {
        return;
    };
    unsafe {
        if ev == tracker::EV_FOREGROUND {
            let _ = PostMessageW(Some(ctl), WM_FG, WPARAM(0), LPARAM(0));
        } else if ev == tracker::EV_DESTROY || ev == tracker::EV_HIDE {
            // Only the windows Stage cares about: destroy/hide events are everywhere.
            // Hide counts like a close: X on Zalo/Discord hides to the tray, and that
            // click must not be read as "the user picked the next queued app".
            if known {
                DISTURBED_AT.store(tick_ms(), std::sync::atomic::Ordering::Relaxed);
                let _ = PostMessageW(Some(ctl), WM_FG, WPARAM(0), LPARAM(0));
            }
        } else if ev == tracker::EV_MINIMIZE_START {
            DISTURBED_AT.store(tick_ms(), std::sync::atomic::Ordering::Relaxed);
            let _ = PostMessageW(Some(ctl), WM_MIN, WPARAM(hwnd as usize), LPARAM(0));
        } else if ev == tracker::EV_LOCATION || ev == tracker::EV_MOVESIZE_END {
            let _ = PostMessageW(Some(ctl), WM_LOC, WPARAM(hwnd as usize), LPARAM(0));
        }
    }
}

pub fn init(comp: &Compositor) -> windows_core::Result<()> {
    let adopted = previous_session();
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("AzrStageCtl");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(ctl_proc),
            hInstance: hi,
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Azr-stage"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hi),
            None,
        )?;
        winops::init(hwnd.0 as isize);
        ST.with(|c| {
            *c.borrow_mut() = Some(St {
                ctl: hwnd,
                comp: comp.clone(),
                gfx: None,
                live_gfx: None,
                live: HashMap::new(),
                live_budget: load_live_budget(),
                live_health_log_ms: 0,
                live_quiet: 0,
                live_grace: false,
                fly_landed: None,
                live_gfx_opening: None,
                live_refused: Vec::new(),
                live_opening: None,
                cbt_hook: None,
                active: false,
                model: Stage::default(),
                parked: adopted,
                shots: HashMap::new(),
                shot_surf: HashMap::new(),
                placeholder_surf: None,
                title_surf: HashMap::new(),
                shot_worker: None,
                shot_failed: HashMap::new(),
                shot_pending: HashMap::new(),
                no_shot: Default::default(),
                shot_rebuild_pending: false,
                icons: HashMap::new(),
                icon_pending: std::collections::HashSet::new(),
                strip: None,
                spare_strip: None,
                spare_fly: None,
                fly_next: None,
                quick_leave: false,
                room_left: Vec::new(),
                edge: None,
                fly: None,
                repark_tried: Vec::new(),
                last_reconcile_ms: None,
                dying: None,
                front_pending: None,
                hold: Vec::new(),
                peek: false,
                release_echo: None,
                last_fg: 0,
                refused: Vec::new(),
                refused_at: Vec::new(),
                quiet: false,
                cfg: (false, 0, 0, 0, 0, 0),
                layout: None,
                min: Default::default(),
            })
        });
        prefs::listen(hwnd);
        tracker::install(noop);
        tracker::install_fx(hook);
    }
    sync();
    // Stage is off: nothing may stay parked from the previous session.
    with(|s| {
        if !s.active {
            s.deactivate();
        }
        s.apply_icons();
    });
    Ok(())
}

/// Windows the previous run left parked stay parked: they go back into the
/// queue instead of jumping onto the screen. Anything that cannot be put
/// back (no app known, window gone or moved) is unparked or forgotten.
fn previous_session() -> Vec<(Parked, String)> {
    let saved = park::load_apps(&parked_file());
    let facts: Vec<(String, bool, bool)> = saved
        .iter()
        .map(|(p, app)| {
            (
                app.clone(),
                focus::is_alive(p.hwnd),
                park::is_parked(p.hwnd),
            )
        })
        .collect();
    let keep = rules::adoptable(&facts);
    let mut adopted = Vec::new();
    for (i, (p, app)) in saved.into_iter().enumerate() {
        if keep.contains(&i) {
            adopted.push((p, app));
        } else if facts[i].1 && facts[i].2 {
            park::unpark(&p);
        }
    }
    if !adopted.is_empty() {
        log::line(
            "stage",
            &format!(
                "{} jendela terparkir dari sesi lalu kembali ke antrean",
                adopted.len()
            ),
        );
    }
    adopted
}

fn noop() {}

/// Open windows Stage may manage: never the fullscreen game's.
pub(crate) fn stage_windows() -> Vec<azr_core::dock::items::Win> {
    rules::without_game_windows(enumerate::list(std::process::id()), |w| {
        crate::fullscreen::is_game_window(w.hwnd)
    })
}

/// Every card with a live window: apps, plus split-off windows (`split`).
fn running_apps(
    wins: &[azr_core::dock::items::Win],
    refused: &[String],
    split: &[isize],
) -> Vec<String> {
    let mut running: Vec<String> = Vec::new();
    for w in wins {
        let k = azr_core::stage::card_key(&key_of(&w.path), w.hwnd, split);
        if !k.is_empty()
            && !running.contains(&k)
            && !excluded(&k)
            && !refused.iter().any(|r| r == app_of(&k))
        {
            running.push(k);
        }
    }
    running
}

pub(crate) fn blank(b: &Bitmap) -> bool {
    if b.w < 4 || b.h < 4 {
        return true;
    }
    let mut samples = Vec::with_capacity(144);
    for sy in 0..12u32 {
        for sx in 0..12u32 {
            let (x, y) = ((sx * (b.w - 1)) / 11, (sy * (b.h - 1)) / 11);
            let i = ((y * b.w + x) * 4) as usize;
            samples.push([b.bgra[i], b.bgra[i + 1], b.bgra[i + 2]]);
        }
    }
    rules::shot_looks_blank(&samples)
}

fn icons_visible(stage_active: bool, stage_empty: bool) -> bool {
    let p = prefs::get();
    if p.hide_desktop_icons {
        return false;
    }
    if !stage_active {
        return true;
    }
    match p.stage_icons {
        0 => false,
        1 => stage_empty,
        _ => true,
    }
}

fn parked_file() -> std::path::PathBuf {
    paths::config_dir().join("parked.txt")
}

/// Gives every window its Windows animations back (for Ctrl-C / console close).
pub fn release_transitions() {
    fx_flight::release_all();
}

pub fn shutdown() {
    with(|s| s.deactivate());
    azr_platform::desktopicons::restore();
}

pub fn is_active() -> bool {
    with(|s| s.active).unwrap_or(false)
}

/// True while Stage is sliding `path`'s app onto the screen. Only that app's
/// own slide counts, so clicks on other apps are never held back.
pub fn is_sliding(path: &str) -> bool {
    let app = key_of(path);
    with(|s| {
        s.fly_show()
            .is_some_and(|show| show.iter().any(|k| app_of(k) == app))
    })
    .unwrap_or(false)
}

/// Queue card turn (degrees) from core, honouring the 3D depth setting.
fn tilt() -> f32 {
    azr_core::stage::card_turn(prefs::get().stage_tilt)
}

/// Game mode with the user's setting on: Stage does nothing at all.
pub(super) fn paused() -> bool {
    crate::fullscreen::gamemode::paused()
}

/// Display mode / work area / fullscreen changed: re-park queued windows that
/// ended up on screen. Safe to call any time.
#[allow(dead_code)]
pub fn reconcile() {
    with(|s| s.reconcile());
}

/// Stage has this window put away: its place is Stage's business. Also true
/// while Stage is busy and cannot say: nobody else may move it then.
pub fn holds_window(hwnd: isize) -> bool {
    ST.with(|c| match c.try_borrow() {
        Ok(s) => s
            .as_ref()
            .is_some_and(|s| s.parked.iter().any(|(p, _)| p.hwnd == hwnd)),
        Err(_) => true,
    })
}

/// Launchpad/Spotlight/tray open: a queued app slides in. False: not queued,
/// the caller launches or activates it normally.
pub fn bring_if_queued(path: &str) -> bool {
    let key = key_of(path);
    let queued = with(|s| s.active && s.model.strip.iter().flatten().any(|a| *a == key));
    if queued == Some(true) {
        bring_app(path);
        return true;
    }
    false
}

/// A window was minimized or closed at this tick (ms): the focus change that
/// follows is Windows' choice, not the user's.
static DISTURBED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Windows can heavily coalesce UI timers in battery saver mode. Keep the
/// automatic-focus filter active long enough for the delayed foreground event;
/// a real click/key after minimizing still passes via `input_is_intent`.
const AUTO_FOCUS_GUARD_MS: u64 = 10_000;

fn tick_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// When the Dock last minimized an app (ms since epoch, 0 = never).
static DOCK_MINIMIZED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn dock_minimize_age_ms() -> Option<u64> {
    let at = DOCK_MINIMIZED_AT.load(std::sync::atomic::Ordering::Relaxed);
    (at != 0).then(|| tick_ms().saturating_sub(at))
}

fn disturbance_age_ms() -> Option<u64> {
    let at = DISTURBED_AT.load(std::sync::atomic::Ordering::Relaxed);
    (at != 0).then(|| tick_ms().saturating_sub(at))
}

/// A window is growing out of its Dock icon: the app on screen leaves for the
/// queue now, not once that window is there. Posted, so the click stays short.
/// Returns how long the window waits before it grows: 0 = nobody leaves.
pub fn make_room(hwnd: isize) -> u32 {
    note_intent(hwnd);
    with(|s| {
        if s.room_card(hwnd).is_none() {
            return 0;
        }
        let (ctl, window) = (s.ctl, WPARAM(hwnd as usize));
        let sent = unsafe { PostMessageW(Some(ctl), WM_MAKE_ROOM, window, LPARAM(0)) };
        if sent.is_ok() && s.model.current.len() >= s.model.screen_apps.max(1) {
            fx_flight::room_lead()
        } else {
            0
        }
    })
    .unwrap_or(0)
}

/// The window others made room for never showed up.
pub fn room_unused() {
    with(|s| {
        let left = std::mem::take(&mut s.room_left);
        if let Some(app) = rules::room_unused(&s.model, &left).filter(|_| s.active) {
            log::line("stage", &format!("nobody came, back to {app}"));
            s.focus_app(app, 0);
        }
    });
}

/// Click on one window's picture in the Dock: when it waits in the queue its
/// card flies out. False: not in the queue, bring it up the plain way.
pub fn bring_window(hwnd: isize) -> bool {
    with(|s| {
        if !s.active {
            return false;
        }
        let parked = s.parked.iter().map(|(p, card)| (p.hwnd, card.as_str()));
        let Some(card) = rules::card_of_window(&s.model.strip, parked, hwnd).map(str::to_owned)
        else {
            return false;
        };
        log::line("stage", &format!("bring window {hwnd} of {card}"));
        s.focus_app(&card, hwnd)
    })
    .unwrap_or(false)
}

pub fn bring_app(path: &str) {
    log::line("stage", &format!("bring {path}"));
    with(|s| {
        // The app itself when queued, else a window card of it (the Dock's
        // target is then that queued window), else the app on screen.
        let app = key_of(path);
        let queued = s.model.strip.iter().flatten();
        let key = if queued.clone().any(|k| *k == app) {
            app
        } else {
            queued
                .clone()
                .find(|k| app_of(k) == app)
                .cloned()
                .unwrap_or(app)
        };
        s.focus_app(&key, 0)
    });
}

/// Game mode changed: switch Stage fully off (every window back on screen, as if
/// the user turned it off) or back on, like the Settings toggle does.
/// Game mode changed. Coming back from a game, Stage turns on without
/// switching to whatever is in front (often a closing game or crash window,
/// which would send every other app to the queue and leave the desktop empty).
pub fn resync() {
    QUIET_RESUME.store(true, std::sync::atomic::Ordering::Relaxed);
    sync();
    QUIET_RESUME.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Lets a deliberate Dock minimize pass through the CBT guard as a normal
/// Windows minimize. Otherwise the synchronous activation call sees the hook
/// cancel it and incorrectly reports failure before Stage can handle the echo.
pub fn allow_next_minimize(hwnd: isize) -> bool {
    DOCK_MINIMIZED_AT.store(tick_ms(), std::sync::atomic::Ordering::Relaxed);
    with(|s| {
        s.cbt_hook
            .as_ref()
            .is_none_or(|hook| hook.allow_next_minimize(hwnd))
    })
    .unwrap_or(false)
}

pub fn cancel_minimize_bypass(hwnd: isize) {
    let _ = with(|s| {
        if let Some(hook) = &s.cbt_hook {
            hook.cancel_minimize_bypass(hwnd);
        }
    });
}

static QUIET_RESUME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn sync() {
    let p = prefs::get();
    let want = p.stage && !paused();
    with(|s| {
        if want && !s.active {
            s.activate();
        } else if !want && s.active {
            s.deactivate();
        } else if want && s.active {
            s.sync_cbt_hook(p.stage_minimize_to_queue);
            let cfg = (
                p.stage_right,
                p.stage_size,
                p.stage_gap,
                p.stage_count,
                // Titles and 3D tilt both redraw the strip.
                p.stage_titles as u8 | (p.stage_tilt as u8) << 1,
                p.stage_screen_apps,
            );
            let layout = display_layout();
            if cfg != s.cfg || s.layout != Some(layout) {
                // A display mode can still be switching in a game. Leave the
                // old composition windows hidden and rebuild once the new
                // desktop mode has settled.
                if crate::fullscreen::display_guard::hold() {
                    return;
                }
                s.cfg = cfg;
                s.model.max = p.stage_count as usize;
                s.model.set_screen_apps(p.stage_screen_apps as usize);
                s.edge = None;
                s.destroy_strip();
                s.rebuild();
                s.layout = Some(layout);
                s.check_overlap();
            }
        }
        s.apply_icons();
        s.reconcile();
    });
}

fn key_of(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// The app path of a card key (a window card is `<app>#<hwnd>`).
fn app_of(key: &str) -> &str {
    azr_core::stage::split_key(key).0
}

fn is_desktop(hwnd: isize) -> bool {
    unsafe {
        let mut cls = [0u16; 64];
        let n = GetClassNameW(HWND(hwnd as *mut _), &mut cls);
        let c = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
        c == "Progman" || c == "WorkerW"
    }
}

fn is_own(hwnd: isize) -> bool {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
        pid == std::process::id()
    }
}

fn perspective(cx: f32, cy: f32, d: f32) -> Matrix4x4 {
    Matrix4x4 {
        M11: 1.0,
        M12: 0.0,
        M13: 0.0,
        M14: 0.0,
        M21: 0.0,
        M22: 1.0,
        M23: 0.0,
        M24: 0.0,
        M31: -cx / d,
        M32: -cy / d,
        M33: 1.0,
        M34: -1.0 / d,
        M41: 0.0,
        M42: 0.0,
        M43: 0.0,
        M44: 1.0,
    }
}

impl St {
    fn activate(&mut self) {
        self.active = true;
        let p = prefs::get();
        self.model = Stage {
            max: p.stage_count as usize,
            ..Default::default()
        };
        self.model.set_screen_apps(p.stage_screen_apps as usize);
        self.cfg = (
            p.stage_right,
            p.stage_size,
            p.stage_gap,
            p.stage_count,
            p.stage_titles as u8 | (p.stage_tilt as u8) << 1,
            p.stage_screen_apps,
        );
        log::line("stage", "aktif");
        self.warm_queue();
        self.sync_cbt_hook(p.stage_minimize_to_queue);
        // Windows parked by the previous run are queue cards again.
        let apps: Vec<String> = self.parked.iter().map(|(_, a)| a.clone()).collect();
        for app in self.model.adopt(&apps) {
            self.parked.retain(|(p, a)| {
                if *a == app {
                    park::unpark(p);
                    false
                } else {
                    true
                }
            });
        }
        self.rebuild();
        self.layout = Some(display_layout());
        // Turning Stage on is an explicit switch to whatever is in front now,
        // except after a game: what is on screen stays, nothing moves, and the
        // user's next switch decides (see `resync`).
        self.quiet = QUIET_RESUME.load(std::sync::atomic::Ordering::Relaxed);
        if self.quiet {
            let on_screen = self.on_screen_cards();
            log::line(
                "stage",
                &format!("after a game: {} apps stay on screen", on_screen.len()),
            );
            self.model.resume_quiet(&on_screen);
        } else {
            let fg = focus::foreground();
            if fg != 0 && !park::is_parked(fg) {
                note_intent(fg);
            }
            self.observe();
        }
        self.apply_icons();
        unsafe {
            SetTimer(Some(self.ctl), T_SHOT, 3000, None);
            // Live previews on: make their GPU device now (~90 ms, once) while
            // nothing animates, not on the first minimize.
            if prefs::get().stage_preview_mode == azr_core::settings::StagePreviewMode::HoverLive {
                SetTimer(Some(self.ctl), T_LIVE_SYNC, 1500, None);
            }
        }
    }

    /// The first card of a session had to build everything at once, freezing
    /// Azr as the window flew. Do it once while Azr starts, when nothing moves.
    fn warm_queue(&mut self) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        let mut first = false;
        ONCE.call_once(|| first = true);
        if !first {
            return;
        }
        if self.gfx.is_none() {
            self.gfx = Gfx::shared(&self.comp).ok();
        }
        // The `rebuild` that follows keeps it hidden when no card waits.
        self.ensure_strip();
        let px = (TITLE_PX * self.dpi()) as i32;
        winops::send(self.ctl.0 as isize, winops::Op::Warm(px));
        // Apps already open are the ones whose cards come first.
        let apps = stage_windows().iter().map(|w| key_of(&w.path)).collect();
        self.load_icons_ahead(apps);
    }

    fn sync_cbt_hook(&mut self, enabled: bool) {
        if enabled {
            if self.cbt_hook.is_none() {
                match stage_cbt_hook::MinimizeHook::install(self.ctl) {
                    Ok(hook) => {
                        self.cbt_hook = Some(hook);
                        log::line("stage", "CBT minimize hook enabled");
                    }
                    Err(e) => log::line("stage", &format!("CBT minimize hook unavailable: {e}")),
                }
            }
        } else if self.cbt_hook.is_some() {
            for hwnd in std::mem::take(&mut self.min.blocked) {
                self.min.pending.retain(|(pending, _)| *pending != hwnd);
                self.min.capture_pending.remove(&hwnd);
                self.min.pre_shots.remove(&hwnd);
                self.complete_minimize(hwnd);
            }
            self.cbt_hook.take();
        }
    }

    fn deactivate(&mut self) {
        self.refused.clear();
        if !self.active && self.parked.is_empty() {
            fx_flight::release_all();
            return;
        }
        // CBT may have canceled a minimize but its queue decision has not run
        // yet. Finish those user commands before removing the global hook.
        for hwnd in std::mem::take(&mut self.min.blocked) {
            self.complete_minimize(hwnd);
        }
        self.active = false;
        self.cbt_hook.take();
        // Let queued parks finish and keep their windows, so all of them are
        // unparked below.
        winops::flush();
        let _ = winops::take_shots();
        for (_, app, p) in winops::take_parked() {
            if let Some(p) = p {
                self.parked.push((p, app));
            }
        }
        for hwnd in std::mem::take(&mut self.min.restored_early) {
            self.minimize_again(hwnd);
        }
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_SHOT);
            let _ = KillTimer(Some(self.ctl), T_LIVE);
        }
        self.live.clear();
        self.live_gfx_opening = None;
        self.live_opening = None;
        self.live_gfx = None;
        self.finish_fly();
        self.hold.clear();
        self.kill_dying();
        for (p, app) in self.parked.drain(..) {
            if crate::fullscreen::gamemode::active() && !p.maximized {
                crate::window_home::home_is(p.hwnd, p.rect);
            }
            if crate::game_windows::fold_parked(&p, &app) {
                continue;
            }
            park::unpark(&p);
        }
        if crate::fullscreen::gamemode::active() {
            // Windows Stage just brought back are at home right now; the game
            // is about to squeeze them (see `window_home`).
            crate::window_home::remember();
        }
        fx_flight::release_all();
        for ids in take_paused(None) {
            azr_platform::media::resume_ids(ids);
        }
        // Through the same queue as `save`, so a pending write cannot bring the file back.
        winops::send(self.ctl.0 as isize, winops::Op::Save(Vec::new()));
        winops::flush();
        self.destroy_strip();
        self.shots.clear();
        self.title_surf.clear();
        self.min.pending.clear();
        self.min.to_park.clear();
        self.min.capture_pending.clear();
        self.min.pre_shots.clear();
        self.min.outs.clear();
        self.model = Stage::default();
        log::line("stage", "nonaktif");
    }

    fn apply_icons(&self) {
        azr_platform::desktopicons::set_visible(icons_visible(
            self.active,
            self.model.current.is_empty(),
        ));
    }

    /// No card waits any more: the queue leaves the screen now, its window is
    /// kept for the next card, and what it held goes one step at a time
    /// (`rules::queue_release`).
    fn empty_strip(&mut self) {
        let Some(mut strip) = self.strip.take() else {
            return;
        };
        strip.popup.hide();
        if let Ok(k) = strip.popup.content.Children() {
            let _ = k.RemoveAll();
        }
        strip.slots.clear();
        let edge = self.edge.take();
        if let Some(edge) = &edge {
            edge.set_visible(false);
        }
        self.spare_strip = Some((strip, edge));
        // No edge left to report the mouse leaving.
        self.peek = false;
        self.live_gfx_opening = None;
        self.live_opening = None;
        self.live_grace = true;
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_HIDE);
            let _ = KillTimer(Some(self.ctl), T_LIVE);
            SetTimer(
                Some(self.ctl),
                T_LIVE_GRACE,
                rules::QUEUE_RELEASE_STEP_MS,
                None,
            );
        }
    }

    /// The window kept by [`Self::empty_strip`], as good as new.
    fn reuse_strip(&mut self) -> bool {
        let Some((mut strip, edge)) = self.spare_strip.take() else {
            return false;
        };
        let now = unsafe { GetDpiForWindow(strip.popup.hwnd) }.max(96) as f32 / 96.0;
        if !rules::keeps_queue_window(strip.dpi, now) {
            let h = strip.popup.hwnd;
            drop(strip);
            unsafe {
                let _ = DestroyWindow(h);
            }
            return false;
        }
        // It may have slid out of view before it emptied.
        let content = &strip.popup.content;
        if let Ok(o) =
            windows_core::Interface::cast::<windows::UI::Composition::CompositionObject>(content)
        {
            let _ = o.StopAnimation(&windows_core::HSTRING::from("Offset"));
        }
        let _ = content.SetOffset(Vector3::default());
        strip.shown = true;
        strip.hover = None;
        strip.tracking = false;
        strip.reflow_until = None;
        // On top again, as a new window would be.
        strip.popup.raise();
        self.strip = Some(strip);
        self.edge = edge;
        if !self.live.is_empty() {
            // Live pictures not given back yet carry on.
            self.live_quiet = 0;
            unsafe {
                SetTimer(Some(self.ctl), T_LIVE, rules::live_poll_ms(false, 0), None);
            }
        }
        true
    }

    /// Hides and empties the window of a finished flight and keeps it.
    fn shelve_fly(&mut self, old: Popup) {
        let _ = old.root().SetOpacity(0.0);
        old.hide();
        if let Ok(k) = old.content.Children() {
            let _ = k.RemoveAll();
        }
        if self.spare_fly.is_none() {
            self.spare_fly = Some(old);
            return;
        }
        let h = old.hwnd;
        drop(old);
        unsafe {
            let _ = DestroyWindow(h);
        }
    }

    fn destroy_strip(&mut self) {
        if let Some((old, _edge)) = self.spare_strip.take() {
            let h = old.popup.hwnd;
            drop(old);
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        if let Some(old) = self.spare_fly.take() {
            let h = old.hwnd;
            drop(old);
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        // Remove the no-longer-needed desktop surface before releasing capture
        // sessions and GPU objects; their final COM releases can take a frame.
        if let Some(strip) = &self.strip {
            strip.popup.hide();
        }
        // There is no strip to restore a still image onto, so skip rebinding
        // every live brush before dropping its capture session.
        self.live.clear();
        self.live_gfx_opening = None;
        self.live_opening = None;
        self.live_gfx = None;
        self.shot_surf.clear();
        self.title_surf.clear();
        self.edge = None;
        // No edge window left to report the mouse leaving.
        self.peek = false;
        if let Some(s) = self.strip.take() {
            let h = s.popup.hwnd;
            drop(s);
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }

    /// Written on the window-ops worker: a disk write took ~6 ms on the UI thread.
    fn save(&self) {
        winops::send(self.ctl.0 as isize, winops::Op::Save(self.parked.clone()));
    }

    /// A foreground change happened. Stage only records it: nothing moves unless
    /// it is an explicit switch ([`rules::observe_decision`]).
    fn observe(&mut self) {
        {
            let _s = crate::stall::Span::new("observe_now");
            self.observe_now();
        }
        // After deciding for the foreground window: a window about to be
        // processed as a switch must not be re-parked first.
        let _s = crate::stall::Span::new("reconcile");
        self.reconcile();
    }

    fn observe_now(&mut self) {
        if paused() {
            return;
        }
        if crate::fullscreen::on_selected() || crate::fullscreen::display_guard::busy() {
            // Game up or display mode still settling: its foreground/work-area
            // churn must not bring, park or unpark anything.
            return;
        }
        let fg = focus::foreground();
        let wins = {
            let _s = crate::stall::Span::new("observe.windows");
            stage_windows()
        };
        fx_flight::manage(wins.iter().map(|w| (w.hwnd, !excluded(&key_of(&w.path)))));
        let running = running_apps(&wins, &self.refused, &self.model.split_windows());
        {
            let _s = crate::stall::Span::new("prune_closed");
            self.prune_closed(&running);
        }
        if fg == 0 || is_own(fg) || crate::fullscreen::is_game_window(fg) {
            return;
        }
        self.last_fg = fg;
        if is_desktop(fg) {
            // Our own focus hand-back lands here once; a real click switches.
            let echo = self
                .release_echo
                .take()
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1));
            if echo || !prefs::get().stage_desktop_click {
                return;
            }
            let away = self.elsewhere_of_desktop(&wins);
            let ch = self.model.desktop_beside(&away);
            self.apply(ch, &wins, 0);
            return;
        }
        let Some(w) = wins.iter().find(|w| w.hwnd == fg) else {
            return;
        };
        let split = self.model.split_windows();
        let app = self.card_of(w, &split);
        let recorded = self.parked.iter().any(|(p, _)| p.hwnd == fg);
        let parked = rules::still_queued(
            recorded,
            park::is_parked(fg),
            focus::is_minimized(fg),
            self.repark_tried.contains(&fg),
        );
        let intent = peek_intent().map(|(hwnd, age_ms)| Intent {
            hwnd,
            app: wins
                .iter()
                .find(|x| x.hwnd == hwnd)
                .map(|x| self.card_of(x, &split)),
            age_ms,
        });
        let matched = rules::intent_matches(intent.as_ref(), fg, Some(&app));
        if rules::dock_minimize_echo(dock_minimize_age_ms(), matched, focus::last_input_age_ms()) {
            log::line(
                "stage",
                &format!("foreground đổi ngay sau Dock thu nhỏ, bỏ qua app={app}"),
            );
            return;
        }
        let disturbance = disturbance_age_ms();
        let input_after_disturbance =
            rules::input_is_intent(focus::last_input_age_ms(), disturbance);
        let facts = Fg {
            managed: !app.is_empty()
                && !excluded(&app)
                && !self.refused.iter().any(|r| r == app_of(&app)),
            parked,
            in_current: self.model.current.contains(&app),
            on_screen: !parked && !focus::is_minimized(fg),
            recent_input: parked && input_after_disturbance,
        };
        // Windows may select another visible app automatically when the user
        // minimizes or closes the foreground app. Do not treat that fallback
        // focus as a Stage switch; a later click/key or an Azr intent still is.
        if !matched
            && facts.managed
            && !facts.parked
            && !facts.in_current
            && facts.on_screen
            && disturbance.is_some_and(|age| age <= AUTO_FOCUS_GUARD_MS)
            && !input_after_disturbance
        {
            log::line(
                "stage",
                &format!("foreground tự đổi sau minimize/close, bỏ qua app={app}"),
            );
            return;
        }
        // Only an Azr action (Dock, card, Alt+Tab, Launchpad) counts: mouse moves
        // and the click that closed the game must not tidy the screen.
        let explicit = matched;
        let decision = rules::quiet_observe(
            rules::observe_decision(&facts, matched),
            self.quiet,
            explicit,
        );
        if recorded && !parked && decision == Observed::Process {
            log::line(
                "stage",
                &format!("{fg} is back on screen, not queued any more"),
            );
            self.parked.retain(|(p, _)| p.hwnd != fg);
        }
        match decision {
            Observed::Ignore => {}
            Observed::GiveFocusBack => self.give_focus_back(fg, &wins),
            Observed::Adopt => self.model.adopt_on_screen(&app),
            Observed::Process => {
                self.quiet = false;
                if matched {
                    clear_intent();
                    self.rescue_if_stuck(fg);
                }
                let ch = {
                    let _s = crate::stall::Span::new("focus_model");
                    self.focus_model(&app, &running, fg)
                };
                self.apply(ch, &wins, if parked { fg } else { 0 });
            }
        }
    }

    /// Forgets what is gone: closed apps leave the model, closed windows leave
    /// the parked list and the caches. Never switches anything.
    fn prune_closed(&mut self, running: &[String]) {
        let before = (self.model.clone(), self.parked.len());
        self.model.prune(running);
        self.parked
            .retain(|(parked, _)| focus::is_alive(parked.hwnd));
        self.no_shot.retain(|hwnd| focus::is_alive(*hwnd));
        self.shot_pending.retain(|_, hwnd| focus::is_alive(*hwnd));
        self.min.pending.retain(|(hwnd, _)| focus::is_alive(*hwnd));
        self.min
            .capture_pending
            .retain(|hwnd, _| focus::is_alive(*hwnd));
        self.min.pre_shots.retain(|hwnd, _| focus::is_alive(*hwnd));
        if before.0 == self.model && before.1 == self.parked.len() {
            return;
        }
        self.shots.retain(|app, _| running.contains(app));
        // Screenshots are only drawn for apps in the strip or on screen; drop the rest.
        let wanted: std::collections::HashSet<String> = (self.model.current.iter())
            .chain(self.model.strip.iter().flatten())
            .cloned()
            .collect();
        for app in azr_core::cache::stale_keys(self.shots.keys().cloned(), &wanted) {
            self.shots.remove(&app);
        }
        self.save();
        if self.flying() {
            // Keep the current cards stable through the active handoff. The
            // rebuilt strip is applied as soon as the flight finishes.
            self.shot_rebuild_pending = true;
            return;
        }
        self.rebuild();
        self.apply_icons();
        self.check_overlap();
    }

    /// Something (a game's display mode, a work-area change) pulled queued
    /// windows onto the screen: put them back, silently. Never touches the model.
    fn reconcile(&mut self) {
        if paused() {
            return;
        }
        let now = tick_ms();
        if !rules::reconcile_due(self.last_reconcile_ms, now) {
            return;
        }
        self.last_reconcile_ms = Some(now);
        self.repark_tried.retain(|h| focus::is_alive(*h));
        if !self.active
            || self.parked.is_empty()
            || crate::fullscreen::on_selected()
            || crate::fullscreen::display_guard::busy()
        {
            return;
        }
        // An app may be minimized by Windows while it is queued. Keep its
        // Stage record until the minimize event can route it; treating an
        // iconic HWND as a failed re-park would silently drop its queue card.
        let facts: Vec<(isize, bool, bool)> = self
            .parked
            .iter()
            .map(|(p, _)| {
                (
                    p.hwnd,
                    focus::is_alive(p.hwnd),
                    park::is_parked(p.hwnd) || focus::is_minimized(p.hwnd),
                )
            })
            .collect();
        for hwnd in rules::reconcile_targets_once(&facts, &self.repark_tried) {
            self.repark_tried.push(hwnd);
            let ok = park::repark(hwnd);
            if !ok {
                // refused: stop managing it, log once
                self.parked.retain(|(p, _)| p.hwnd != hwnd);
                log::line("stage", &format!("re-park {hwnd} refused, dropped"));
            }
        }
    }

    /// `window`: the one of its windows to put in front, 0 = the first.
    fn focus_app(&mut self, app: &str, window: isize) -> bool {
        let _span = crate::stall::Span::new("focus_app");
        if paused() {
            return false;
        }
        let wins = {
            let _s = crate::stall::Span::new("focus_app.windows");
            stage_windows()
        };
        let running = running_apps(&wins, &self.refused, &self.model.split_windows());
        let target = self
            .parked
            .iter()
            .filter(|(_, a)| a == app)
            .map(|(p, _)| p.hwnd)
            .rev()
            .max_by_key(|&h| h == window)
            .or_else(|| {
                let split = self.model.split_windows();
                wins.iter()
                    .find(|w| Self::owns(app, w, &split))
                    .map(|w| w.hwnd)
            })
            .unwrap_or(0);
        if target == 0 && crate::fullscreen::active() {
            // only the fullscreen game's windows (filtered out) would match
            return false;
        }
        self.quiet = false;
        self.rescue_if_stuck(target);
        let ch = self.focus_model(app, &running, target);
        self.apply(ch, &wins, target);
        true
    }

    fn slot_rect_of(&self, app: &str) -> Option<Rect> {
        let s = self.strip.as_ref()?;
        let base = s.popup.rect;
        let (i, sl) = s
            .slots
            .iter()
            .enumerate()
            .find(|(_, sl)| sl.apps.iter().any(|a| a == app))?;
        let k = if s.hover == Some(i) { 1.06 } else { 1.0 };
        let (cx, cy) = (sl.rect.0 + sl.rect.2 / 2.0, sl.rect.1 + sl.rect.3 / 2.0);
        let (x, y, w, h) = sl.card;
        Some((
            base.0 as f32 + cx + (x - cx) * k,
            base.1 as f32 + cy + (y - cy) * k,
            w * k,
            h * k,
        ))
    }

    fn reveal_hold(&mut self) {
        let hold = std::mem::take(&mut self.hold);
        let Some(s) = self.strip.as_ref() else { return };
        for sl in s
            .slots
            .iter()
            .filter(|sl| sl.apps.iter().any(|a| hold.contains(a)))
        {
            // The flying picture lands exactly on the card and is hidden in the
            // same frame: show the card at once, a fade would leave a blank gap.
            let _ = sl.cont.SetOpacity(1.0);
        }
    }

    fn apply(&mut self, ch: Change, wins: &[azr_core::dock::items::Win], activate: isize) {
        let _span = crate::stall::Span::new("apply");
        if paused() {
            return;
        }
        self.finish_fly();
        let mut items: Vec<(Bitmap, Rect, Rect)> = Vec::new();
        let mut captured = 0;

        let head = crate::stall::Span::new("apply.head");
        let show_from: Option<(String, Rect)> = ch
            .show
            .iter()
            .find_map(|a| self.slot_rect_of(a).map(|r| (a.clone(), r)));

        drop(head);
        let _loop = crate::stall::Span::new("apply.loop");
        let mut outs: Vec<(String, Rect)> = std::mem::take(&mut self.min.outs);
        let media_on = prefs::get().stage_media;
        let split = self.model.split_windows();
        let resume_span = crate::stall::Span::new("apply.loop.resume");
        for app in &ch.show {
            for ids in take_paused(Some(app)) {
                azr_platform::media::resume_ids(ids);
            }
        }
        drop(resume_span);
        let park_span = crate::stall::Span::new("apply.loop.park");
        for app in &ch.park {
            let _app_span = crate::stall::Span::new("apply.loop.app");
            if excluded(app) {
                continue;
            }
            // A window card leaves the app's other windows playing.
            if media_on && azr_core::stage::split_key(app).1.is_none() {
                let stem = std::path::Path::new(app)
                    .file_stem()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default();
                if !stem.is_empty() {
                    let key = app.clone();
                    azr_platform::media::pause_app(stem, move |ids| {
                        if !ids.is_empty() {
                            if let Ok(mut g) = PAUSED.lock() {
                                g.push((key, ids));
                            }
                        }
                    });
                }
            }
            // One picture per card: its first window still on screen.
            let mut card_shot = false;
            for w in wins.iter().filter(|w| Self::owns(app, w, &split)) {
                let _window_span = crate::stall::Span::new("apply.loop.window");
                if self.min.restored_early.contains(&w.hwnd)
                    || self.min.blocked.contains(&w.hwnd)
                    || focus::is_minimized(w.hwnd)
                    || unsafe { IsHungAppWindow(HWND(w.hwnd as *mut _)).as_bool() }
                    || park::is_parked(w.hwnd)
                    || self.parked.iter().any(|(p, _)| p.hwnd == w.hwnd)
                {
                    continue;
                }
                // Chromium/Electron apps (Claude, Discord...) stop painting once off
                // screen, so a later capture is black: the card image is taken
                // before the park, on the same window-ops queue (in order), so the
                // UI thread never waits for PrintWindow (~15 ms for a new app).
                // Retaken on every park so the card never keeps a stale picture
                // (`azr_core::stage::shoot_before_park`).
                if prefs::get().stage_preview_mode != azr_core::settings::StagePreviewMode::None
                    && !card_shot
                    && azr_core::stage::shoot_before_park(self.no_shot.contains(&w.hwnd), captured)
                {
                    card_shot = true;
                    captured += 1;
                    winops::send(self.ctl.0 as isize, winops::Op::Shot(w.hwnd, app.clone()));
                }
                if self.shots.contains_key(app)
                    && outs.len() < 4
                    && !outs.iter().any(|(key, _)| key == app)
                {
                    if let Some((x, y, width, height)) = snapshot::frame_rect(w.hwnd) {
                        outs.push((
                            app.clone(),
                            (x as f32, y as f32, width as f32, height as f32),
                        ));
                    }
                }
                // Moved on the window-ops worker; the result comes back as WM_PARKED.
                winops::send(self.ctl.0 as isize, winops::Op::Park(w.hwnd, app.clone()));
            }
        }
        drop(park_span);
        self.prefetch_icons();
        let tail = crate::stall::Span::new("apply.tail");
        self.dock_apps(&ch.minimize, wins);
        {
            let _s = crate::stall::Span::new("apply.save");
            self.save();
        }
        drop(tail);
        self.hold = outs.iter().map(|(a, _)| a.clone()).collect();
        self.rebuild();
        // Start previews as apps enter the queue, so clicking a card does not
        // race the periodic preview timer and skip its flight.
        {
            let _s = crate::stall::Span::new("apply.refresh_shots");
            self.refresh_shots(true);
        }

        for (app, from) in outs {
            if let (Some(bmp), Some(to)) = (self.shots.get(&app).cloned(), self.slot_rect_of(&app))
            {
                items.push((bmp, from, to));
            }
        }

        let mut fly_in = false;
        if let Some((app, from)) = show_from {
            if let (Some(bmp), Some((from, to))) =
                (self.shots.get(&app).cloned(), self.slide_rects(&app, from))
            {
                items.push((bmp, from, to));
                fly_in = true;
            }
        }
        if items.is_empty() {
            self.reveal_hold();
        } else {
            self.queue_fly(
                items,
                if fly_in { ch.show.clone() } else { vec![] },
                activate,
            );
        }
        if !fly_in {
            self.unpark_apps(&ch.show);
            if activate != 0 {
                self.front_pending = Some(activate);
                winops::send(self.ctl.0 as isize, winops::Op::Front(activate));
            }
        }
        // A window card that rejoined its app is gone: drop its old images so
        // its next minimize takes a fresh one.
        for k in &ch.show {
            if azr_core::stage::split_key(k).1.is_some() && !self.model.contains(k) {
                self.shots.remove(k);
                self.live.remove(k);
            }
        }
        self.apply_icons();
        self.check_overlap();
        if !ch.park.is_empty() && prefs::get().stage_hint {
            crate::mainwin::notify_stage_hint();
        }
    }

    fn unpark_apps(&mut self, apps: &[String]) {
        if paused() {
            return;
        }
        let mut keep = Vec::new();
        for (p, a) in std::mem::take(&mut self.parked) {
            if apps.contains(&a) {
                winops::send(self.ctl.0 as isize, winops::Op::Unpark(self.landing(&p)));
                // Back on screen: its next minimize is a real one, not an echo
                // (`core::stage::minimize_is_echo`).
                self.min.own.retain(|(w, _)| *w != p.hwnd);
            } else {
                keep.push((p, a));
            }
        }
        self.parked = keep;
        self.save();
    }

    /// A card is flying, or takes off with the next message.
    fn flying(&self) -> bool {
        self.fly.is_some() || self.fly_next.is_some()
    }

    /// The apps the current (or next) flight brings on screen.
    fn fly_show(&self) -> Option<&[String]> {
        let next = self.fly_next.as_ref().map(|f| f.show.as_slice());
        self.fly.as_ref().map(|f| f.show.as_slice()).or(next)
    }

    fn queue_fly(&mut self, items: Vec<(Bitmap, Rect, Rect)>, show: Vec<String>, activate: isize) {
        // A new flight supersedes any incomplete foreground handoff. Reuse the
        // old popup only after hiding and clearing it, or two full-screen
        // composition windows can overlap and leave a dark surface behind.
        self.front_pending = None;
        if self.gfx.is_none() {
            self.gfx = Gfx::shared(&self.comp).ok();
        }
        // Taken before `kill_dying` shelves the previous one: that window may
        // still show its last picture for a frame.
        let mut spare = match self.gfx {
            Some(_) => self.spare_fly.take(),
            None => None,
        };
        self.kill_dying();
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_FLYPRE);
        }
        self.fly_next = Some(FlyNext {
            items,
            show,
            activate,
            spare: spare.take(),
            quick: std::mem::take(&mut self.quick_leave),
        });
        unsafe {
            // Should the message get lost, the cards must not stay hidden.
            SetTimer(Some(self.ctl), T_FLY, 600, None);
        }
        if unsafe { PostMessageW(Some(self.ctl), WM_FLY, WPARAM(0), LPARAM(0)) }.is_err() {
            self.skip_next_fly();
        }
    }

    /// The flight laid out never takes off: straight to where it would land.
    fn skip_next_fly(&mut self) {
        let Some(next) = self.fly_next.take() else {
            return;
        };
        if let Some(spare) = next.spare {
            self.shelve_fly(spare);
        }
        self.reveal_hold();
        self.unpark_apps(&next.show);
        if next.activate != 0 {
            self.front_pending = Some(next.activate);
            winops::send(self.ctl.0 as isize, winops::Op::Front(next.activate));
        }
        self.after_no_fly(next.activate);
    }

    /// A flight that never took off: what waited for its end (minimizes, a
    /// queue to lay out again) goes on all the same.
    fn after_no_fly(&self, activate: isize) {
        let after = if activate == 0 { 180 } else { 1500 };
        unsafe {
            SetTimer(Some(self.ctl), T_FLY, 30, None);
            SetTimer(Some(self.ctl), T_FLYEND, after, None);
        }
    }

    fn start_fly(&mut self, next: FlyNext) {
        let _span = crate::stall::Span::new("start_fly");
        if self.gfx.is_none() {
            self.fly_next = Some(next);
            return self.skip_next_fly();
        }
        let FlyNext {
            items,
            show,
            activate,
            mut spare,
            quick,
        } = next;
        let comp = self.comp.clone();
        let Some(gfx) = self.gfx.as_ref() else { return };
        let (sw, sh) = azr_platform::sys::screen_size();
        let flights = fx_flight::flights(items.len(), !show.is_empty(), quick);
        let total = fx_flight::total_ms(items.len(), !show.is_empty(), quick);
        // The queue already holds these pictures on the GPU: reuse them.
        let cached: Vec<Option<windows::UI::Composition::CompositionDrawingSurface>> = items
            .iter()
            .map(|(bmp, _, _)| {
                let k = bitmap_key(bmp);
                self.shot_surf
                    .values()
                    .find(|(key, _)| *key == k)
                    .map(|(_, s)| s.clone())
            })
            .collect();
        let mut go = || -> windows_core::Result<Popup> {
            let window = crate::stall::Span::new("fly.window");
            let mut popup = match spare.take() {
                Some(kept) => {
                    kept.root().SetOpacity(1.0)?;
                    // On top again, as a new window would be.
                    kept.raise();
                    kept
                }
                None => Popup::new(
                    &comp,
                    w!("AzrStageFly"),
                    Some(fly_proc),
                    WS_EX_TRANSPARENT,
                    azr_ui::glass::GlassParams::dark((10.0, 10.0), 0.0),
                )?,
            };
            popup.set_rect(0, 0, sw, sh)?;
            popup.panel.set_rect(0.0, 0.0, 0.0, 0.0)?;
            popup.content.SetTransformMatrix(perspective(
                sw as f32 / 2.0,
                sh as f32 / 2.0,
                1400.0,
            ))?;
            drop(window);
            for (((bmp, from, to), fl), hit) in items.iter().zip(&flights).zip(&cached) {
                let surf = match hit {
                    Some(s) => s.clone(),
                    None => {
                        let _s = crate::stall::Span::new("fly.upload");
                        gfx.surface_from_bgra(bmp.w, bmp.h, &bmp.bgra)?
                    }
                };
                let brush = comp.CreateSurfaceBrushWithSurface(&surf)?;
                brush.SetStretch(CompositionStretch::Fill)?;
                let v = comp.CreateSpriteVisual()?;
                v.SetBrush(&brush)?;
                v.SetSize(Vector2 { X: to.2, Y: to.3 })?;
                let g = comp.CreateRoundedRectangleGeometry()?;
                g.SetSize(Vector2 { X: to.2, Y: to.3 })?;
                g.SetCornerRadius(Vector2 { X: 10.0, Y: 10.0 })?;
                let clip = comp.CreateGeometricClip()?;
                clip.SetGeometry(&g)?;
                v.SetClip(&clip)?;
                let (cx, cy) = (to.2 / 2.0, to.3 / 2.0);
                v.SetCenterPoint(Vector3 {
                    X: cx,
                    Y: cy,
                    Z: 0.0,
                })?;
                let (sx, sy) = (from.2 / to.2.max(1.0), from.3 / to.3.max(1.0));
                popup.content.Children()?.InsertAtTop(&v)?;
                let off0 = Vector3 {
                    X: from.0 - cx * (1.0 - sx),
                    Y: from.1 - cy * (1.0 - sy),
                    Z: 0.0,
                };
                let sign = if prefs::get().stage_right {
                    -1.0f32
                } else {
                    1.0
                };
                v.SetRotationAxis(Vector3 {
                    X: 0.0,
                    Y: 1.0,
                    Z: 0.0,
                })?;
                let tilt = if from.2 > to.2 {
                    (0.0, sign * tilt())
                } else {
                    (sign * tilt(), 0.0)
                };
                let v3 = |x, y| Vector3 { X: x, Y: y, Z: 1.0 };
                fx_flight::animate(
                    &comp,
                    &v,
                    *fl,
                    (
                        off0,
                        Vector3 {
                            X: to.0,
                            Y: to.1,
                            Z: 0.0,
                        },
                    ),
                    tilt,
                    (v3(sx, sy), v3(1.0, 1.0)),
                )?;
            }
            let _s = crate::stall::Span::new("fly.show");
            popup.show();
            Ok(popup)
        };
        let popup_t0 = std::time::Instant::now();
        let built = go();
        let popup_ms = popup_t0.elapsed().as_millis();
        match built {
            Ok(popup) => {
                log::line(
                    "fly",
                    &format!("start n={} total={total}ms popup={popup_ms}ms", items.len()),
                );
                let maximized = show
                    .iter()
                    .any(|a| self.parked.iter().any(|(p, k)| k == a && p.maximized));
                self.fly = Some(Fly {
                    popup,
                    show,
                    activate,
                    started: std::time::Instant::now(),
                });
                unsafe {
                    SetTimer(Some(self.ctl), T_FLY, total + 30, None);
                    if let Some(at) = rules::early_restore_delay_ms(maximized, total) {
                        SetTimer(Some(self.ctl), T_FLYPRE, at, None);
                    }
                }
            }
            Err(e) => {
                log::line("stage", &format!("animasi gagal: {e}"));
                self.reveal_hold();
                self.unpark_apps(&show);
                if activate != 0 {
                    winops::send(self.ctl.0 as isize, winops::Op::Front(activate));
                }
                self.after_no_fly(activate);
            }
        }
    }

    fn finish_fly(&mut self) {
        let _span = crate::stall::Span::new("finish_fly");
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_FLY);
            let _ = KillTimer(Some(self.ctl), T_FLYPRE);
        }
        self.skip_next_fly();
        if let Some(f) = self.fly.take() {
            log::line("fly", &format!("end {}ms", f.started.elapsed().as_millis()));
            self.fly_landed = Some(std::time::Instant::now());
            // With an activation the overlap is judged after the new window is
            // in front (finish_front_handoff); before that it twitches the strip.
            if f.activate == 0 {
                self.check_overlap();
            }
            self.reveal_hold();
            self.unpark_apps(&f.show);
            if f.activate != 0 {
                self.front_pending = Some(f.activate);
                winops::send(self.ctl.0 as isize, winops::Op::Front(f.activate));
            }
            if let Some(old) = self.dying.take() {
                self.shelve_fly(old);
            }
            // Keep the final fly frame over the desktop until the real window
            // has been restored and foregrounded. The worker may need a few
            // message turns to unpark it and return WM_FRONT.
            if f.activate == 0 {
                let _ = f.popup.root().SetOpacity(0.0);
                f.popup.hide();
            }
            self.dying = Some(f.popup);
            unsafe {
                SetTimer(
                    Some(self.ctl),
                    T_FLYEND,
                    if f.activate == 0 { 180 } else { 1500 },
                    None,
                );
            }
        }
    }

    fn finish_front_handoff(&mut self, target: Option<isize>) {
        if self.front_pending.is_none() || target.is_some_and(|h| self.front_pending != Some(h)) {
            return;
        }
        self.front_pending = None;
        self.check_overlap();
        // WM_FRONT means the real HWND has completed its foreground handoff.
        // Hide the full-screen Composition popup now so its final frame cannot
        // remain as a dark ghost over the desktop, but destroy it on the next
        // timer turn: DestroyWindow inside this message held the UI 45-51 ms
        // right when a maximized app was repainting (a visible jerk).
        if let Some(popup) = self.dying.as_ref() {
            let _ = popup.root().SetOpacity(0.0);
            popup.hide();
            unsafe {
                SetTimer(Some(self.ctl), T_FLYEND, 60, None);
            }
        }
    }

    fn kill_dying(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_FLYEND);
        }
        if let Some(old) = self.dying.take() {
            self.shelve_fly(old);
        }
        self.front_pending = None;
    }

    /// Size of the small app icon on a queue card.
    fn icon_px(&self) -> i32 {
        (prefs::get().stage_size as f32 * 0.22 * self.dpi()) as i32
    }

    /// Scale of the queue, also while it is closed: icons loaded ahead at
    /// another size were thrown away and loaded again as the card flew.
    fn dpi(&self) -> f32 {
        self.strip.as_ref().map_or_else(
            || azr_platform::cursors::primary_dpi() as f32 / 96.0,
            |s| s.dpi,
        )
    }

    /// Loads the card icons of the apps on screen in the background, before
    /// they ever go to the queue.
    fn prefetch_icons(&mut self) {
        let apps = self
            .model
            .current
            .iter()
            .map(|k| app_of(k).to_string())
            .collect();
        self.load_icons_ahead(apps);
    }

    fn load_icons_ahead(&mut self, apps: Vec<String>) {
        let px = self.icon_px();
        let title_px = (TITLE_PX * self.dpi()) as i32;
        for app in apps {
            if !app.is_empty()
                && !self.icons.contains_key(&app)
                && self.icon_pending.insert(app.clone())
            {
                if let Some(name) = card_name(&app) {
                    winops::send(self.ctl.0 as isize, winops::Op::Title(name, title_px));
                }
                winops::send(self.ctl.0 as isize, winops::Op::Icon(app, px));
            }
        }
    }

    fn icon(&mut self, app: &str, px: i32) -> Option<Bitmap> {
        let app = app_of(app);
        if !self.icons.contains_key(app) {
            let b = icons::load(app, px);
            self.icons.insert(app.to_string(), b);
        }
        self.icons.get(app).cloned().flatten()
    }

    fn ensure_strip(&mut self) -> bool {
        let _span = crate::stall::Span::new("ensure_strip");
        if self.strip.is_some() || self.reuse_strip() {
            return true;
        }
        let mut look = prefs::look(prefs::Role::Dark);
        look.blur_sigma = 0.0;
        let base = azr_ui::glass::GlassParams::dark((10.0, 10.0), 0.0);
        let Ok(popup) = Popup::new(
            &self.comp,
            w!("AzrStageStrip"),
            Some(strip_proc),
            WINDOW_EX_STYLE(0),
            prefs::apply(base, &look),
        ) else {
            return false;
        };
        let dpi = unsafe { GetDpiForWindow(popup.hwnd) }.max(96) as f32 / 96.0;
        let _ = popup.panel.set_rect(0.0, 0.0, 0.0, 0.0);
        self.strip = Some(StripUi {
            popup,
            dpi,
            w: 150.0 * dpi,
            slots: vec![],
            hover: None,
            tracking: false,
            shown: true,
            right: false,
            reflow_until: None,
        });
        self.edge = crate::strip::Strip::new(self.ctl, WM_EDGE_IN, WM_EDGE_OUT).ok();
        true
    }

    fn rebuild(&mut self) {
        let _span = crate::stall::Span::new("rebuild");
        // Apply this here as well as on preference notifications. Rebuilds can
        // be triggered by focus and capture events, and a stale multi-app
        // group must never be rendered as overlapping cards in modes 2 or 3.
        let prep = crate::stall::Span::new("rebuild.prep");
        let screen_apps = prefs::get().stage_screen_apps.clamp(1, 3) as usize;
        self.model.set_screen_apps(screen_apps);
        let groups = self.model.strip.clone();
        if groups.is_empty() {
            self.empty_strip();
            return;
        }
        drop(prep);
        let ensure_span = crate::stall::Span::new("rebuild.ensure");
        if !self.ensure_strip() {
            return;
        }
        drop(ensure_span);
        if self.gfx.is_none() {
            self.gfx = Gfx::shared(&self.comp).ok();
        }
        let dpi = self.strip.as_ref().map(|s| s.dpi).unwrap_or(1.0);
        let icon_px = self.icon_px();
        let icons_span = crate::stall::Span::new("rebuild.icons");
        let mut icon_bmps: HashMap<String, Bitmap> = HashMap::new();
        for g in &groups {
            for a in g.iter().take(2) {
                if let Some(b) = self.icon(a, icon_px) {
                    icon_bmps.insert(a.clone(), b);
                }
            }
        }
        drop(icons_span);
        let _layout = crate::stall::Span::new("rebuild.after_icons");
        let comp = self.comp.clone();
        let (sw, sh) = azr_platform::sys::screen_size();
        let mut ars: HashMap<String, f32> = self
            .shots
            .iter()
            .map(|(k, b)| (k.clone(), b.w as f32 / b.h.max(1) as f32))
            .collect();
        for (k, c) in &self.live {
            if c.has_frame {
                let (w, h) = c.size();
                if h > 0 {
                    ars.insert(k.clone(), w as f32 / h as f32);
                }
            }
        }
        let shots = &self.shots;
        let surf_cache = &mut self.shot_surf;
        surf_cache.retain(|a, _| groups.iter().any(|g| g.contains(a)));
        let title_cache = &mut self.title_surf;
        title_cache.retain(|(a, _, _), _| groups.iter().any(|g| g.first() == Some(a)));
        let hold = self.hold.clone();
        let Some(gfx) = self.gfx.as_ref() else { return };
        let Some(strip) = self.strip.as_mut() else {
            return;
        };
        let prev: HashMap<String, f32> = strip
            .slots
            .iter()
            .filter_map(|sl| sl.apps.first().map(|a| (a.clone(), sl.rect.1)))
            .collect();
        let slide_ms = motion::stage_ms(motion::STRIP_SLIDE_MS);

        let cfg = prefs::get();
        let right = cfg.stage_right;
        let sign = if right { -1.0f32 } else { 1.0 };
        let (tw, th_max, gap) = (
            cfg.stage_size as f32 * dpi,
            cfg.stage_size as f32 * 0.72 * dpi,
            cfg.stage_gap as f32 * dpi,
        );
        strip.w = tw + 56.0 * dpi;
        strip.right = right;
        let slot_h = th_max + 22.0 * dpi;
        let n = groups.len() as f32;
        let tail = if cfg.stage_titles { 22.0 * dpi } else { 0.0 };
        let mut total = n * slot_h + (n - 1.0) * gap;
        let mut scale = 1.0;
        let avail = (sh as f32 - 120.0 * dpi).max(1.0);
        if total + tail > avail {
            scale = ((avail - tail).max(1.0) / total.max(1.0)).clamp(0.05, 1.0);
            total *= scale;
        }
        let (slot_h, gap, tw, th_max) = (slot_h * scale, gap * scale, tw * scale, th_max * scale);
        let tail = if cfg.stage_titles { 22.0 * dpi } else { 0.0 };
        let content_h = total + tail;
        let y0 = ((sh as f32 - content_h) / 2.0).clamp(0.0, (sh as f32 - content_h).max(0.0));
        let pad = 26.0 * dpi;
        let px = if right { sw - strip.w as i32 } else { 0 };
        let _ = strip
            .popup
            .set_rect(px, y0 as i32, strip.w as i32, content_h.ceil() as i32);
        let card_x = if right { strip.w - pad - tw } else { pad };
        let show_titles = cfg.stage_titles;
        let _ = strip.popup.panel.set_rect(0.0, 0.0, 0.0, 0.0);
        if let Ok(k) = strip.popup.content.Children() {
            let _ = k.RemoveAll();
        }
        strip.slots.clear();
        let mut go = |strip: &mut StripUi| -> windows_core::Result<()> {
            let reflowing = groups.iter().enumerate().any(|(i, g)| {
                let sy = i as f32 * (slot_h + gap);
                prev.get(&g[0]).is_some_and(|py| (*py - sy).abs() > 0.5)
            });
            for (i, g) in groups.iter().enumerate() {
                let sy = i as f32 * (slot_h + gap);
                let cont = comp.CreateContainerVisual()?;
                cont.SetSize(Vector2 { X: tw, Y: slot_h })?;
                cont.SetOffset(Vector3 {
                    X: card_x,
                    Y: sy,
                    Z: 0.0,
                })?;
                cont.SetCenterPoint(Vector3 {
                    X: tw / 2.0,
                    Y: slot_h / 2.0,
                    Z: 0.0,
                })?;
                cont.SetTransformMatrix(perspective(
                    tw / 2.0,
                    slot_h / 2.0,
                    azr_core::stage::card_depth(prefs::get().stage_tilt) * dpi,
                ))?;
                let mut cards = Vec::new();
                let mut brushes: Vec<(String, CompositionSurfaceBrush)> = Vec::new();
                let mut front: Rect = (card_x, sy, tw, slot_h);
                let count = g.len().min(3);
                for j in (0..count).rev() {
                    let app = &g[j];
                    let (bw, bh) = gfx_dims(ars.get(app).copied(), tw, th_max);
                    let off = j as f32;
                    let v = comp.CreateSpriteVisual()?;
                    v.SetSize(Vector2 { X: bw, Y: bh })?;
                    let hug = if right { tw - bw } else { 0.0 };
                    let (ox, oy) = (
                        hug + sign * off * 7.0 * dpi * scale,
                        slot_h - bh - 14.0 * dpi * scale - off * 9.0 * dpi * scale,
                    );
                    if j == 0 {
                        front = (card_x + ox, sy + oy, bw, bh);
                    }
                    v.SetOffset(Vector3 {
                        X: ox,
                        Y: oy,
                        Z: 0.0,
                    })?;
                    v.SetCenterPoint(Vector3 {
                        X: bw / 2.0,
                        Y: bh / 2.0,
                        Z: 0.0,
                    })?;
                    v.SetRotationAxis(Vector3 {
                        X: 0.0,
                        Y: 1.0,
                        Z: 0.0,
                    })?;
                    v.SetRotationAngleInDegrees(sign * tilt())?;
                    if j > 0 {
                        v.SetOpacity(0.78)?;
                    }
                    let brush: CompositionBrush = match shots.get(app) {
                        Some(b) => {
                            let key = bitmap_key(b);
                            let surf = match surf_cache.get(app) {
                                Some((k, surf)) if *k == key => surf.clone(),
                                _ => {
                                    let surf = gfx.surface_from_bgra(b.w, b.h, &b.bgra)?;
                                    surf_cache.insert(app.clone(), (key, surf.clone()));
                                    surf
                                }
                            };
                            let br = comp.CreateSurfaceBrushWithSurface(&surf)?;
                            br.SetStretch(CompositionStretch::Fill)?;
                            brushes.push((app.clone(), br.clone()));
                            windows_core::Interface::cast::<CompositionBrush>(&br)?
                        }
                        None => {
                            // No screenshot yet: an opaque card so its 3D turn still reads.
                            let surf = gfx.surface_from_bgra(1, 1, &[52, 46, 42, 236])?;
                            let br = comp.CreateSurfaceBrushWithSurface(&surf)?;
                            br.SetStretch(CompositionStretch::Fill)?;
                            brushes.push((app.clone(), br.clone()));
                            windows_core::Interface::cast::<CompositionBrush>(&br)?
                        }
                    };
                    v.SetBrush(&brush)?;
                    let geo = comp.CreateRoundedRectangleGeometry()?;
                    geo.SetSize(Vector2 { X: bw, Y: bh })?;
                    geo.SetCornerRadius(Vector2 {
                        X: 9.0 * dpi * scale,
                        Y: 9.0 * dpi * scale,
                    })?;
                    let clip = comp.CreateGeometricClip()?;
                    clip.SetGeometry(&geo)?;
                    v.SetClip(&clip)?;
                    cont.Children()?.InsertAtTop(&v)?;
                    cards.push(v);
                }
                for (k, a) in g.iter().take(2).enumerate() {
                    if let Some(b) = icon_bmps.get(a) {
                        let surf = gfx.surface_from_bgra(b.w, b.h, &b.bgra)?;
                        let br = comp.CreateSurfaceBrushWithSurface(&surf)?;
                        br.SetStretch(CompositionStretch::Uniform)?;
                        let v = comp.CreateSpriteVisual()?;
                        v.SetBrush(&br)?;
                        let isz = tw * 0.22;
                        v.SetSize(Vector2 { X: isz, Y: isz })?;
                        let bx = if right {
                            tw - isz + 0.08 * tw - k as f32 * 14.0 * dpi * scale
                        } else {
                            -0.08 * tw + k as f32 * 14.0 * dpi * scale
                        };
                        v.SetOffset(Vector3 {
                            X: bx,
                            Y: slot_h - isz + 2.0 * dpi,
                            Z: 0.0,
                        })?;
                        cont.Children()?.InsertAtTop(&v)?;
                    }
                }
                let mut label = None;
                if show_titles {
                    let title_key = (g[0].clone(), (TITLE_PX * dpi) as i32, tw as i32);
                    let rendered = title_cache.get(&title_key).cloned().or_else(|| {
                        let value = title_surface(gfx, &g[0], title_key.1, title_key.2)?;
                        title_cache.insert(title_key, value.clone());
                        Some(value)
                    });
                    if let Some((surf, lw, lh)) = rendered {
                        let br = comp.CreateSurfaceBrushWithSurface(&surf)?;
                        br.SetStretch(CompositionStretch::None)?;
                        let v = comp.CreateSpriteVisual()?;
                        v.SetBrush(&br)?;
                        v.SetSize(Vector2 {
                            X: lw as f32,
                            Y: lh as f32,
                        })?;
                        // Under the front card, centred on it, a fixed 4 dp gap,
                        // so it never sits above the card or under another window.
                        let (fx, fy) = (front.0 - card_x, front.1 - sy);
                        v.SetOffset(Vector3 {
                            X: fx + (front.2 - lw as f32) / 2.0,
                            Y: fy + front.3 + 4.0 * dpi,
                            Z: 0.0,
                        })?;
                        v.SetOpacity(0.0)?;
                        cont.Children()?.InsertAtTop(&v)?;
                        label = Some(v);
                    }
                }
                strip.popup.content.Children()?.InsertAtTop(&cont)?;
                let held = g.iter().any(|a| hold.contains(a));
                match prev.get(&g[0]) {
                    _ if held => cont.SetOpacity(0.0)?,
                    Some(py) if (py - sy).abs() > 0.5 => {
                        motion::vec3(
                            &comp,
                            &cont,
                            "Offset",
                            Vector3 {
                                X: card_x,
                                Y: *py,
                                Z: 0.0,
                            },
                            Vector3 {
                                X: card_x,
                                Y: sy,
                                Z: 0.0,
                            },
                            slide_ms,
                        )?;
                    }
                    None if !prev.is_empty() => {
                        motion::scalar(&comp, &cont, "Opacity", 0.0, 1.0, slide_ms)?;
                        motion::vec3(
                            &comp,
                            &cont,
                            "Scale",
                            Vector3 {
                                X: 0.9,
                                Y: 0.9,
                                Z: 1.0,
                            },
                            Vector3 {
                                X: 1.0,
                                Y: 1.0,
                                Z: 1.0,
                            },
                            slide_ms,
                        )?;
                    }
                    _ => {}
                }
                strip.slots.push(Slot {
                    apps: g.clone(),
                    rect: (card_x, sy, tw, slot_h),
                    card: front,
                    cont,
                    cards,
                    brushes,
                    label,
                });
            }
            strip.reflow_until = reflowing.then(|| {
                std::time::Instant::now() + std::time::Duration::from_millis(slide_ms as u64)
            });
            Ok(())
        };
        let go_span = crate::stall::Span::new("rebuild.visuals");
        let r = go(strip);
        drop(go_span);
        if let Err(e) = r {
            log::line("stage", &format!("strip gagal: {e}"));
            return;
        }
        if let Some(e) = &self.edge {
            let ew = (2.0 * dpi) as i32;
            e.place(if right { sw - ew } else { 0 }, 0, ew, sh);
            e.set_visible(true);
        }
        let was_shown = strip.shown && !crate::fullscreen::on_selected();
        strip.hover = None;
        if was_shown {
            let _s = crate::stall::Span::new("rebuild.show");
            strip.popup.show();
        }
        // Live captures start on later ticks (each 10-30 ms): never inside the
        // message that draws the strip or starts a slide.
        unsafe {
            SetTimer(Some(self.ctl), T_LIVE_SYNC, 15, None);
        }
    }

    /// Estimated WGC allocation per card: two free-threaded frame-pool buffers
    /// plus the composition surface, all BGRA8. Returns totals for all cards,
    /// the first three, and the first card in the current priority order.
    fn live_capture_costs_mib(&self, apps: &[String]) -> (u32, u32, u32) {
        let mut costs = Vec::new();
        for app in apps {
            let dimensions = self.live.get(app).map(Capture::size).or_else(|| {
                let (parked, _) = self.parked.iter().find(|(_, key)| key == app)?;
                snapshot::frame_rect(parked.hwnd)
                    .map(|(_, _, w, h)| (w, h))
                    .or_else(|| {
                        Some((parked.rect.2 - parked.rect.0, parked.rect.3 - parked.rect.1))
                    })
            });
            let Some((w, h)) = dimensions else { continue };
            let pixels = (w.max(1) as u64).saturating_mul(h.max(1) as u64);
            let bytes = pixels.saturating_mul(12); // 3 BGRA8 surfaces
            costs.push(bytes.div_ceil(1024 * 1024).min(u32::MAX as u64) as u32);
        }
        let all = costs.iter().copied().sum();
        let three = costs.iter().take(3).copied().sum();
        let one = costs.first().copied().unwrap_or(0);
        (all, three, one)
    }

    fn sync_live(&mut self) {
        if crate::fullscreen::display_guard::busy() {
            self.release_live_previews();
            return;
        }
        if !self.strip.as_ref().is_some_and(|strip| strip.shown) {
            self.park_live_previews();
            return;
        }
        let mode = prefs::get().stage_preview_mode;
        if mode != azr_core::settings::StagePreviewMode::HoverLive || !capture::supported() {
            // Still pictures: release the captures and the GPU device they need.
            self.release_live_previews();
            if mode == azr_core::settings::StagePreviewMode::None && !self.shots.is_empty() {
                self.shots.clear();
                self.shot_surf.clear();
                self.rebuild();
            }
            return;
        }
        // Each slot can fan out up to three cards. The cards behind the front
        // are still visibly exposed, so keep those previews live too.
        let mut wanted = Vec::new();
        if let Some(strip) = self.strip.as_ref() {
            let mut add_slot = |i: usize| {
                if let Some(slot) = strip.slots.get(i) {
                    for app in slot.apps.iter().take(3) {
                        if !wanted.contains(app) {
                            wanted.push(app.clone());
                        }
                    }
                }
            };
            if let Some(hover) = strip.hover {
                add_slot(hover);
            }
            for i in 0..strip.slots.len() {
                add_slot(i);
            }
        }
        let previous_tier = self.live_budget.tier();
        let (all_mib, three_mib, one_mib) = {
            let _s = crate::stall::Span::new("live.costs");
            self.live_capture_costs_mib(&wanted)
        };
        if self
            .live_budget
            .update_capture_mib(all_mib, three_mib, one_mib)
        {
            save_live_budget(self.live_budget);
            let limit = self.live_budget.limit();
            let label = match limit {
                0 => "still pictures".to_string(),
                1 => "1 live card".to_string(),
                3 => "3 live cards".to_string(),
                _ => "all visible cards".to_string(),
            };
            log::line(
                "stage",
                &format!(
                    "live capture budget tier {} -> {}: {label}; estimates all={all_mib} MiB, 3={three_mib} MiB, 1={one_mib} MiB",
                    previous_tier,
                    self.live_budget.tier()
                ),
            );
        }
        wanted.truncate(self.live_budget.limit());
        if wanted.is_empty() {
            self.release_live_captures();
            return;
        }
        // Creating the capture device can take tens of milliseconds on the
        // UI thread. Keep that work out of the fly animation and its HWND
        // handoff so a preview refresh cannot freeze the window at the center.
        let reflowing = self.strip.as_ref().is_some_and(|strip| {
            strip
                .reflow_until
                .is_some_and(|until| until > std::time::Instant::now())
        });
        let landed_ms = self.fly_landed.map(|t| t.elapsed().as_millis() as u64);
        if !rules::live_may_start(self.flying(), landed_ms)
            || self.front_pending.is_some()
            || reflowing
        {
            unsafe {
                SetTimer(Some(self.ctl), T_LIVE_SYNC, 100, None);
            }
            return;
        }
        {
            let _s = crate::stall::Span::new("live.drop");
            self.live.retain(|a, _| wanted.contains(a));
        }
        if self.live_gfx.is_none() {
            if let Some(rx) = self.live_gfx_opening.take() {
                match rx.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => {
                        self.live_gfx_opening = Some(rx);
                        unsafe {
                            SetTimer(Some(self.ctl), T_LIVE_SYNC, 30, None);
                        }
                        return;
                    }
                    Ok(Ok(prepared)) => {
                        let _s = crate::stall::Span::new("live.gfx.attach");
                        self.live_gfx = Gfx::from_hardware(&self.comp, prepared).ok();
                    }
                    Ok(Err(e)) => {
                        log::line("stage", &format!("live GPU không khả dụng: {e}"));
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        log::line("stage", "worker tạo live GPU đã dừng");
                    }
                }
                if self.live_gfx.is_none() {
                    self.live_gfx = self.gfx.clone();
                }
            } else {
                let _s = crate::stall::Span::new("live.gfx.open");
                self.live_gfx_opening = Gfx::hardware_on_worker().ok();
                if self.live_gfx_opening.is_some() {
                    unsafe {
                        SetTimer(Some(self.ctl), T_LIVE_SYNC, 30, None);
                    }
                    return;
                }
                self.live_gfx = self.gfx.clone();
            }
            if self.live_gfx.is_none() {
                return;
            }
        }
        let Some(lg) = self.live_gfx.as_ref() else {
            return;
        };
        // Capture every parked app in strip order.
        let candidates: Vec<(String, isize)> = wanted
            .iter()
            .filter_map(|app| {
                let hwnd = self
                    .parked
                    .iter()
                    .find(|(p, a)| a == app && focus::is_alive(p.hwnd))?
                    .0
                    .hwnd;
                Some((app.clone(), hwnd))
            })
            .collect();
        // Forget refusals of windows no longer in the strip.
        self.live_refused
            .retain(|h| candidates.iter().any(|(_, c)| c == h));
        let live: Vec<String> = self.live.keys().cloned().collect();
        // A capture being opened on its worker thread: take it when ready.
        if let Some((app, hwnd, rx)) = self.live_opening.take() {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.live_opening = Some((app, hwnd, rx));
                    unsafe {
                        SetTimer(Some(self.ctl), T_LIVE_SYNC, 30, None);
                    }
                    return;
                }
                Ok(Ok(opened)) if candidates.iter().any(|(a, _)| *a == app) => {
                    let _s = crate::stall::Span::new("live.finish");
                    match opened.finish(lg) {
                        Ok(mut c) => {
                            c.patch = crate::window_dots::patch(hwnd);
                            log::line("stage", &format!("live capture started for {app}"));
                            self.live.insert(app, c);
                            self.live_quiet = 0;
                            unsafe {
                                SetTimer(
                                    Some(self.ctl),
                                    T_LIVE,
                                    rules::live_poll_ms(false, 0),
                                    None,
                                );
                            }
                        }
                        Err(e) => self.refuse_live(hwnd, &app, &e.to_string()),
                    }
                }
                // Left the queue while opening: the capture closes on drop.
                Ok(Ok(_)) => {}
                Ok(Err(e)) => self.refuse_live(hwnd, &app, &e.to_string()),
                Err(_) => self.refuse_live(hwnd, &app, "worker gone"),
            }
            // Next capture (if any) on the next tick.
            unsafe {
                SetTimer(Some(self.ctl), T_LIVE_SYNC, 30, None);
            }
        } else if let Some((app, hwnd)) =
            rules::next_live_capture(&candidates, &live, &self.live_refused)
        {
            let started = {
                let _s = crate::stall::Span::new("live.open");
                capture::open_on_worker(lg, hwnd)
            };
            match started {
                Ok(rx) => {
                    self.live_opening = Some((app, hwnd, rx));
                    unsafe {
                        SetTimer(Some(self.ctl), T_LIVE_SYNC, 30, None);
                    }
                }
                Err(e) => self.refuse_live(hwnd, &app, &e.to_string()),
            }
        }
        self.apply_live_brushes();
    }

    /// Drop live capture sessions and restore the distinct cached stills.
    fn release_live_captures(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_LIVE);
        }
        if self.placeholder_surf.is_none() {
            self.placeholder_surf = self
                .gfx
                .as_ref()
                .and_then(|gfx| gfx.surface_from_bgra(1, 1, &[52, 46, 42, 236]).ok());
        }
        let placeholder = self.placeholder_surf.clone();
        if let Some(strip) = &self.strip {
            for slot in &strip.slots {
                for (app, brush) in &slot.brushes {
                    if let Some(surface) = self
                        .shot_surf
                        .get(app)
                        .map(|(_, surface)| surface)
                        .or(placeholder.as_ref())
                    {
                        let _ = brush.SetSurface(surface);
                    }
                }
            }
        }
        self.live.clear();
        self.live_gfx_opening = None;
        self.live_opening = None;
    }

    /// Drop live captures and their GPU device when Stage no longer needs them.
    /// Strip hidden: stop polling, keep the sessions for a while so showing
    /// the strip again does not reopen every capture.
    fn park_live_previews(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_LIVE);
        }
        if self.live.is_empty() && self.live_gfx.is_none() {
            return;
        }
        if !self.live_grace {
            self.live_grace = true;
            unsafe {
                SetTimer(
                    Some(self.ctl),
                    T_LIVE_GRACE,
                    rules::LIVE_RELEASE_GRACE_MS,
                    None,
                );
            }
        }
    }

    fn release_live_previews(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctl), T_LIVE_GRACE);
        }
        self.live_grace = false;
        let _span = crate::stall::Span::new("live.release");
        self.release_live_captures();
        self.live_gfx_opening = None;
        self.live_gfx = None;
        if self.strip.is_none() {
            // An emptied queue draws nothing: its textures go too.
            self.shot_surf.clear();
            self.title_surf.clear();
        }
    }

    fn activate_strip_at(&mut self, x: f32, y: f32, shift: bool) {
        let selected = self.strip.as_ref().and_then(|strip| {
            strip
                .slots
                .iter()
                .find(|slot| {
                    x >= slot.rect.0 - 8.0
                        && x < slot.rect.0 + slot.rect.2 + 8.0
                        && y >= slot.rect.1
                        && y < slot.rect.1 + slot.rect.3
                })
                .map(|slot| (slot.apps.clone(), slot.cont.clone()))
        });
        let Some((apps, cont)) = selected else { return };
        if shift {
            let ch = self.model.add_to_stage(&apps[0]);
            let wins = stage_windows();
            self.apply(ch, &wins, 0);
        } else {
            // Remove the selected preview from view as soon as the click is
            // handled. Its cached image still supplies the fly-in animation;
            // the real HWND stays parked until that animation hands it over.
            let _ = cont.SetOpacity(0.0);
            if !self.focus_app(&apps[0], 0) {
                let _ = cont.SetOpacity(1.0);
            }
        }
    }

    /// Windows refused a live capture of this window (System Information
    /// does): it keeps its still picture and is not tried again.
    fn refuse_live(&mut self, hwnd: isize, app: &str, why: &str) {
        self.live_refused.push(hwnd);
        log::line(
            "stage",
            &format!("tangkapan hidup gagal untuk {app}: {why}"),
        );
    }

    fn apply_live_brushes(&mut self) {
        let _span = crate::stall::Span::new("live.brushes");
        if self.placeholder_surf.is_none() {
            self.placeholder_surf = self
                .gfx
                .as_ref()
                .and_then(|gfx| gfx.surface_from_bgra(1, 1, &[52, 46, 42, 236]).ok());
        }
        let placeholder = self.placeholder_surf.clone();
        let Some(strip) = self.strip.as_ref() else {
            return;
        };
        for sl in &strip.slots {
            for (a, br) in &sl.brushes {
                let surface = self
                    .live
                    .get(a)
                    .filter(|capture| capture.has_frame)
                    .map(|capture| &capture.surface)
                    .or_else(|| self.shot_surf.get(a).map(|(_, surface)| surface))
                    .or(placeholder.as_ref());
                if let Some(surface) = surface {
                    let _ = br.SetSurface(surface);
                }
            }
        }
    }

    fn poll_live(&mut self) {
        if crate::fullscreen::display_guard::busy() {
            self.release_live_previews();
            return;
        }
        if self.live.is_empty() {
            return;
        }
        if !self.strip.as_ref().is_some_and(|strip| strip.shown) {
            self.park_live_previews();
            return;
        }
        let hover = self
            .strip
            .as_ref()
            .is_some_and(|strip| strip.hover.is_some());
        let interval = rules::live_poll_ms(hover, self.live_quiet);
        unsafe {
            SetTimer(Some(self.ctl), T_LIVE, interval, None);
        }
        // WGC frame copies can stall the UI thread when several full-size
        // windows have pending frames. Keep those copies out of the minimize
        // handoff and card animation; the timer above resumes polling shortly.
        let reflowing = self.strip.as_ref().is_some_and(|strip| {
            strip
                .reflow_until
                .is_some_and(|until| until > std::time::Instant::now())
        });
        if self.flying()
            || self.front_pending.is_some()
            || reflowing
            || !self.min.pending.is_empty()
            || !self.min.to_park.is_empty()
        {
            return;
        }
        let dead: Vec<String> = self
            .live
            .iter()
            .filter_map(|(app, capture)| (!focus::is_alive(capture.hwnd())).then(|| app.clone()))
            .collect();
        if !dead.is_empty() {
            for app in dead {
                self.live.remove(&app);
            }
            self.apply_live_brushes();
            unsafe {
                SetTimer(Some(self.ctl), T_LIVE_SYNC, 1, None);
            }
        }
        let Some(lg) = self.live_gfx.as_ref() else {
            return;
        };
        let mut ready = Vec::new();
        let mut moved = false;
        for (app, c) in &mut self.live {
            let had = c.has_frame;
            let fresh = c.poll(lg);
            moved |= fresh;
            if fresh && !had {
                let (w, h) = c.size();
                ready.push(format!("{app} {w}x{h}"));
            }
        }
        self.live_quiet = if moved {
            0
        } else {
            self.live_quiet.saturating_add(1)
        };
        let now = tick_ms();
        if now.saturating_sub(self.live_health_log_ms) >= 5_000 {
            self.live_health_log_ms = now;
            let health: Vec<String> = self
                .live
                .iter()
                .map(|(app, capture)| {
                    let (frames, age) = capture.frame_health();
                    match age {
                        // A card that stopped moving: say what covers its corner.
                        Some(ms) if ms > 4_000 => format!(
                            "{app}: {frames} frames, last {ms} ms ago (corner under: {})",
                            focus::describe_cover(capture.hwnd())
                        ),
                        Some(ms) => format!("{app}: {frames} frames, last {ms} ms ago"),
                        None => format!("{app}: no frame"),
                    }
                })
                .collect();
            log::line("stage", &format!("live health: {}", health.join("; ")));
        }
        if !ready.is_empty() {
            log::line("stage", &format!("live frame: {}", ready.join(", ")));
            self.apply_live_brushes();
        }
    }

    fn check_overlap(&mut self) {
        let blocked = crate::fullscreen::on_selected()
            || crate::fullscreen::display_guard::busy()
            || paused();
        if blocked {
            if let Some(strip) = self.strip.as_mut() {
                strip.shown = false;
                strip.popup.hide();
            }
            self.release_live_previews();
            return;
        }
        // A card is flying: the strip stays put; the overlap is checked again
        // when the card has landed (finish_fly).
        if self.flying() {
            return;
        }
        let Some(strip) = self.strip.as_ref() else {
            return;
        };
        if prefs::get().stage_strip_pinned {
            // Any maximized app on the strip's screen counts, not only the one
            // in front: a dialog or Settings over it must not pop the cards up.
            use azr_platform::wins::maximized;
            let monitor = maximized::monitor_of(strip.popup.hwnd.0 as isize);
            let maximized = maximized::maximized_on_monitor(monitor);
            self.set_strip_shown(rules::strip_wanted(
                true, false, maximized, self.peek, blocked,
            ));
            return;
        }
        let fg = focus::foreground();
        if fg == 0 || is_desktop(fg) {
            self.set_strip_shown(true);
            return;
        }
        if is_own(fg) {
            return;
        }
        let mut r = RECT::default();
        unsafe {
            if GetWindowRect(HWND(fg as *mut _), &mut r).is_err() {
                return;
            }
        }
        let overlap = if strip.right {
            (r.right as f32) > azr_platform::sys::screen_size().0 as f32 - strip.w + 6.0 * strip.dpi
        } else {
            (r.left as f32) < strip.w - 6.0 * strip.dpi
        };
        self.set_strip_shown(rules::strip_wanted(
            false, overlap, false, self.peek, blocked,
        ));
    }

    fn set_strip_shown(&mut self, show: bool) {
        let comp = self.comp.clone();
        let Some(s) = self.strip.as_mut() else { return };
        if s.shown == show {
            return;
        }
        s.shown = show;
        if !show {
            s.hover = None;
        }
        let out = if s.right { s.w } else { -s.w };
        let from = if show { out } else { 0.0 };
        let to = if show { 0.0 } else { out };
        let _ = motion::vec3(
            &comp,
            &s.popup.content,
            "Offset",
            Vector3 {
                X: from,
                Y: 0.0,
                Z: 0.0,
            },
            Vector3 {
                X: to,
                Y: 0.0,
                Z: 0.0,
            },
            motion::stage_ms(motion::STRIP_SLIDE_MS),
        );
        unsafe {
            if show {
                let _ = KillTimer(Some(self.ctl), T_HIDE);
                let _ = KillTimer(Some(self.ctl), T_LIVE_GRACE);
                s.popup.show();
                SetTimer(Some(self.ctl), T_LIVE_SYNC, 15, None);
            } else {
                SetTimer(
                    Some(self.ctl),
                    T_HIDE,
                    motion::stage_ms(motion::STRIP_SLIDE_MS) + 20,
                    None,
                );
            }
        }
        if show {
            self.live_grace = false;
            if !self.live.is_empty() {
                self.live_quiet = 0;
                unsafe {
                    SetTimer(Some(self.ctl), T_LIVE, rules::live_poll_ms(false, 0), None);
                }
            }
        }
        self.apply_live_brushes();
    }

    fn refresh_shots(&mut self, queue: bool) {
        if prefs::get().stage_preview_mode == azr_core::settings::StagePreviewMode::None {
            if let Some(worker) = &self.shot_worker {
                while worker.results.try_recv().is_ok() {}
            }
            let had_previews = !self.shots.is_empty() || !self.shot_surf.is_empty();
            self.shots.clear();
            self.shot_surf.clear();
            if had_previews && self.strip.as_ref().is_some_and(|strip| strip.shown) {
                self.rebuild();
            }
            return;
        }
        if crate::fullscreen::display_guard::busy() {
            return;
        }
        if self.shot_worker.is_none() {
            self.shot_worker = ShotWorker::start(self.ctl.0 as isize);
        }
        let Some(worker) = &self.shot_worker else {
            return;
        };
        let mut need_rebuild = false;
        while let Ok((app, hwnd, bitmap)) = worker.results.try_recv() {
            self.shot_pending.remove(&app);
            let minimizing = self.min.capture_pending.remove(&hwnd).as_deref() == Some(&app);
            let Some(bitmap) = bitmap.filter(|b| !blank(b)) else {
                let now = std::time::Instant::now();
                let failed = self.shot_failed.entry(app).or_insert((0, now));
                *failed = (failed.0 + 1, now);
                continue;
            };
            self.shot_failed.remove(&app);
            let parked = self
                .parked
                .iter()
                .any(|(p, key)| key == &app && p.hwnd == hwnd);
            if minimizing && !parked {
                // The pre-minimize worker can finish after `on_minimize` has
                // already consumed `pre_shots` and put this card in the strip.
                // In that case keep the fresh frame instead of stranding it
                // until the app is restored from the queue.
                if self.model.strip.iter().any(|group| group.contains(&app)) {
                    self.shots.insert(app.clone(), bitmap);
                    if self.flying() {
                        self.shot_rebuild_pending = true;
                    } else {
                        need_rebuild = true;
                    }
                } else {
                    self.min.pre_shots.insert(hwnd, bitmap);
                }
                continue;
            }
            if !parked && !self.model.current.contains(&app) {
                continue;
            }
            let old = self.shots.get(&app).map(|b| (b.w, b.h));
            let same_shape = old
                .map(|(w, h)| {
                    ((w as f32 / h.max(1) as f32) - (bitmap.w as f32 / bitmap.h.max(1) as f32))
                        .abs()
                        < 0.02
                })
                .unwrap_or(false);
            let mut done = false;
            if same_shape && self.strip.is_some() && !self.flying() {
                let Some(gfx) = self.gfx.as_ref() else {
                    self.shots.insert(app, bitmap);
                    need_rebuild = true;
                    continue;
                };
                if let (Some(strip), Ok(surf)) = (
                    self.strip.as_ref(),
                    gfx.surface_from_bgra(bitmap.w, bitmap.h, &bitmap.bgra),
                ) {
                    for sl in &strip.slots {
                        for (a, br) in &sl.brushes {
                            if *a == app {
                                let _ = br.SetSurface(&surf);
                                done = true;
                            }
                        }
                    }
                }
            }
            if !done && self.model.strip.iter().any(|g| g.iter().any(|a| a == &app)) {
                if self.flying() {
                    self.shot_rebuild_pending = true;
                } else {
                    need_rebuild = true;
                }
            }
            self.shots.insert(app, bitmap);
        }
        let flying = self.flying();
        let (model, failed) = (&self.model, &mut self.shot_failed);
        let shots = &self.shots;
        failed.retain(|app, _| {
            !shots.contains_key(app)
                && (model.current.contains(app) || model.strip.iter().any(|g| g.contains(app)))
        });
        let waits = |app: &String| {
            let failed = failed.get(app);
            !rules::shoot_again(failed.map(|(n, at)| (*n, at.elapsed().as_millis() as u64)))
        };
        let retry = failed.keys().any(|app| !waits(app));
        if (queue || retry) && !flying {
            let wins = stage_windows();
            let split = self.model.split_windows();
            for app in &self.model.current {
                if self.shots.contains_key(app) || self.shot_pending.contains_key(app) || waits(app)
                {
                    continue;
                }
                if let Some(w) = wins
                    .iter()
                    .find(|w| Self::owns(app, w, &split) && !park::is_parked(w.hwnd))
                {
                    if worker.requests.try_send((app.clone(), w.hwnd)).is_ok() {
                        self.shot_pending.insert(app.clone(), w.hwnd);
                    }
                }
            }
            for app in self.model.strip.iter().flat_map(|g| g.iter()) {
                if self.shots.contains_key(app) || self.shot_pending.contains_key(app) || waits(app)
                {
                    continue;
                }
                if let Some((parked, _)) = self.parked.iter().find(|(_, key)| key == app) {
                    if worker.requests.try_send((app.clone(), parked.hwnd)).is_ok() {
                        self.shot_pending.insert(app.clone(), parked.hwnd);
                    }
                }
            }
        }
        if need_rebuild && !self.flying() {
            self.rebuild();
        }
    }

    fn set_hover(&mut self, i: Option<usize>) {
        let comp = self.comp.clone();
        let Some(s) = self.strip.as_mut() else { return };
        if s.hover == i {
            return;
        }
        let sign = if s.right { -1.0f32 } else { 1.0 };
        let ms = motion::stage_ms(motion::CARD_HOVER_MS);
        let tilt = |sl: &Slot, on: bool| {
            let (b, sc) = if on {
                (sign * TILT_HOVER, 1.06)
            } else {
                (sign * tilt(), 1.0)
            };
            for c in &sl.cards {
                let _ = motion::scalar_soft(&comp, c, "RotationAngleInDegrees", b, ms);
                let _ = c.SetRotationAngleInDegrees(b);
            }
            let _ = motion::vec3_soft(
                &comp,
                &sl.cont,
                "Scale",
                Vector3 {
                    X: sc,
                    Y: sc,
                    Z: 1.0,
                },
                ms,
            );
            let _ = sl.cont.SetScale(Vector3 {
                X: sc,
                Y: sc,
                Z: 1.0,
            });
            if let Some(l) = &sl.label {
                let o1 = if on { 1.0 } else { 0.0 };
                let _ = motion::scalar_soft(&comp, l, "Opacity", o1, ms);
                let _ = l.SetOpacity(o1);
            }
        };
        if let Some(old) = s.hover.and_then(|o| s.slots.get(o)) {
            tilt(old, false);
        }
        if let Some(new) = i.and_then(|n| s.slots.get(n)) {
            tilt(new, true);
        }
        s.hover = i;
        self.apply_live_brushes();
        unsafe {
            SetTimer(Some(self.ctl), T_LIVE_SYNC, 15, None);
        }
    }
}

/// Identity of a screenshot: its buffer plus a few sampled pixels, so a new
/// capture of the same app never reuses the previous card's GPU copy.
fn bitmap_key(b: &Bitmap) -> u64 {
    let mut k = (b.bgra.as_ptr() as u64) ^ ((b.w as u64) << 32 | b.h as u64);
    let step = (b.bgra.len() / 61).max(1);
    for (i, px) in b.bgra.iter().step_by(step).enumerate() {
        k = k.rotate_left(5) ^ (*px as u64) ^ i as u64;
    }
    k
}

/// Size of the app name under a queue card, before scaling.
const TITLE_PX: f32 = 11.0;
const TITLE_WEIGHT: i32 = 600;

/// The name under a queue card.
fn card_name(app: &str) -> Option<String> {
    let stem = std::path::Path::new(app_of(app))
        .file_stem()?
        .to_string_lossy()
        .to_string();
    let mut chars = stem.chars();
    Some(chars.next()?.to_uppercase().chain(chars).collect())
}

fn title_surface(
    gfx: &Gfx,
    app: &str,
    px: i32,
    maxw: i32,
) -> Option<(
    windows::UI::Composition::CompositionDrawingSurface,
    i32,
    i32,
)> {
    let _span = crate::stall::Span::new("rebuild.title");
    use azr_platform::text::{measure, render, Style};
    let name = card_name(app)?;
    let style = Style {
        px,
        weight: TITLE_WEIGHT,
    };
    let maxw = maxw.max(8);
    let bmp = if crate::bar_letters::width(&name, &style) + 2 <= maxw {
        crate::bar_letters::letters(&name, &style)?
    } else {
        // Too long for the card: shortened with dots.
        render(&name, &style, maxw, measure(&name, &style).1)?
    };
    let (tw, th) = (bmp.w as i32, bmp.h as i32);
    let mut data = bmp.bgra.clone();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        p[0] = (255 * a / 255) as u8;
        p[1] = (255 * a / 255) as u8;
        p[2] = (255 * a / 255) as u8;
    }
    let surf = gfx.surface_from_bgra(bmp.w, bmp.h, &data).ok()?;
    Some((surf, tw, th))
}

fn gfx_dims(ar: Option<f32>, tw: f32, th_max: f32) -> (f32, f32) {
    let ar = ar.unwrap_or(1.6);
    let (mut w, mut h) = (tw, tw / ar);
    if h > th_max {
        h = th_max;
        w = h * ar;
    }
    (w, h)
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        crate::fullscreen::WM_FULLSCREEN => {
            with(|s| {
                let active = crate::fullscreen::on_selected();
                if active {
                    s.finish_fly();
                    s.kill_dying();
                    s.peek = false;
                }
                if let Some(edge) = &s.edge {
                    edge.set_visible(!active);
                }
                if !active {
                    s.reconcile();
                }
                s.check_overlap();
            });
            LRESULT(0)
        }
        prefs::WM_PREFS => {
            sync();
            with(|s| s.check_overlap());
            LRESULT(0)
        }
        WM_MIN => minimize::on_message(wp.0 as isize),
        WM_CBT_MINIMIZE => minimize::on_cbt_minimize(wp.0 as isize),
        WM_PARKED => minimize::on_parked(),
        WM_GIVE_BACK => {
            St::on_give_back(wp.0 as isize, lp.0);
            LRESULT(0)
        }
        WM_MAKE_ROOM => {
            with(|s| s.on_make_room(wp.0 as isize));
            LRESULT(0)
        }
        WM_FLY => {
            with(|s| {
                if let Some(next) = s.fly_next.take() {
                    s.start_fly(next);
                }
            });
            LRESULT(0)
        }
        WM_FRONT => {
            let target = wp.0 as isize;
            focus::force_foreground(target);
            with(|s| s.finish_front_handoff(Some(target)));
            LRESULT(0)
        }
        WM_FG => {
            SetTimer(Some(hwnd), T_FG, 140, None);
            LRESULT(0)
        }
        WM_LOC => {
            SetTimer(Some(hwnd), T_OVERLAP, 160, None);
            LRESULT(0)
        }
        WM_EDGE_IN => {
            with(|s| {
                s.peek = true;
                s.set_strip_shown(true);
            });
            LRESULT(0)
        }
        WM_EDGE_OUT => {
            SetTimer(Some(hwnd), T_PEEK, 700, None);
            LRESULT(0)
        }
        WM_SHOT_READY => {
            with(|s| {
                if s.active {
                    s.refresh_shots(true);
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            match wp.0 {
                T_FG => {
                    let _ = KillTimer(Some(hwnd), T_FG);
                    with(|s| {
                        if s.active {
                            s.observe();
                            // Closing a maximized app lands on the desktop,
                            // where `observe` stops early: a pinned strip
                            // comes back from here. A window still on its way
                            // to the front is judged when it gets there.
                            if s.front_pending.is_none() && prefs::get().stage_strip_pinned {
                                s.check_overlap();
                            }
                        }
                    });
                }
                T_MIN => minimize::on_timer(hwnd),
                T_FLYPRE => {
                    let _ = KillTimer(Some(hwnd), T_FLYPRE);
                    with(|s| {
                        if let Some(show) = s.fly.as_ref().map(|f| f.show.clone()) {
                            s.unpark_apps(&show);
                        }
                    });
                }
                T_FLY => {
                    with(|s| {
                        let landed = s.flying();
                        s.finish_fly();
                        if landed && s.active && s.shot_rebuild_pending {
                            // Landing and laying the queue out again took
                            // 27 ms in one go: the second part comes next.
                            SetTimer(Some(hwnd), T_FLY, 10, None);
                            return;
                        }
                        if s.active {
                            if std::mem::take(&mut s.shot_rebuild_pending) {
                                s.rebuild();
                                s.apply_icons();
                                s.check_overlap();
                            }
                            s.refresh_shots(true);
                        }
                    });
                }
                T_FLYEND => {
                    let mut flush_minimizes = false;
                    with(|s| {
                        if s.front_pending.is_some() {
                            // This starts a fresh 180 ms retirement timer; let
                            // that timer clean the fly before processing more.
                            s.finish_front_handoff(None);
                        } else {
                            s.kill_dying();
                            flush_minimizes = s.active && !s.min.pending.is_empty();
                        }
                    });
                    // Resume deferred minimize events only after the old fly is
                    // fully retired, so apply() cannot cancel its animation.
                    if flush_minimizes {
                        minimize::on_timer(hwnd);
                    }
                }
                T_LIVE_GRACE => {
                    let _ = KillTimer(Some(hwnd), T_LIVE_GRACE);
                    with(|s| {
                        s.live_grace = false;
                        if !s.strip.as_ref().is_some_and(|st| st.shown) {
                            // One session per tick: dropping them all at once
                            // held the UI ~25 ms.
                            match rules::queue_release(s.live.len()) {
                                rules::QueueRelease::OnePicture => {
                                    if let Some(app) = s.live.keys().next().cloned() {
                                        s.live.remove(&app);
                                    }
                                    s.live_grace = true;
                                    let step = rules::QUEUE_RELEASE_STEP_MS;
                                    SetTimer(Some(s.ctl), T_LIVE_GRACE, step, None);
                                }
                                rules::QueueRelease::Rest => s.release_live_previews(),
                            }
                        }
                    });
                }
                T_LIVE_SYNC => {
                    let _ = KillTimer(Some(hwnd), T_LIVE_SYNC);
                    with(|s| {
                        if s.active {
                            let _s = crate::stall::Span::new("sync_live");
                            s.sync_live();
                        }
                    });
                }
                T_LIVE => {
                    with(|s| {
                        if s.active {
                            s.poll_live();
                        }
                    });
                }
                T_SHOT => {
                    with(|s| {
                        if s.active {
                            // Static cards stay on the image captured when minimized.
                            s.refresh_shots(false);
                        }
                    });
                }
                T_OVERLAP => {
                    let _ = KillTimer(Some(hwnd), T_OVERLAP);
                    with(|s| {
                        s.reconcile();
                        s.check_overlap();
                        s.maximize_check();
                    });
                }
                T_HIDE => {
                    let _ = KillTimer(Some(hwnd), T_HIDE);
                    with(|s| {
                        let hidden = s.strip.as_ref().is_some_and(|st| !st.shown);
                        if hidden {
                            if let Some(st) = &s.strip {
                                st.popup.hide();
                            }
                            // Capture pools and their GPU device are released
                            // after `LIVE_RELEASE_GRACE_MS` of staying hidden.
                            s.park_live_previews();
                        }
                    });
                }
                T_PEEK => {
                    let _ = KillTimer(Some(hwnd), T_PEEK);
                    with(|s| {
                        let over = s
                            .strip
                            .as_ref()
                            .map(|st| st.hover.is_some())
                            .unwrap_or(false);
                        if !over {
                            s.peek = false;
                            s.check_overlap();
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn fly_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn strip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
    match msg {
        WM_MOUSEMOVE => {
            with(|s| {
                let reflowing = s.strip.as_ref().is_some_and(|st| {
                    st.reflow_until
                        .is_some_and(|until| until > std::time::Instant::now())
                });
                if strip_interaction_locked(s.flying(), s.front_pending.is_some(), reflowing) {
                    s.set_hover(None);
                    crate::pointer::over(azr_core::pointer::Over::Nothing, false);
                    return;
                }
                let Some(st) = s.strip.as_mut() else { return };
                if !st.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut t).is_ok() {
                        st.tracking = true;
                    }
                }
                let i = st.slots.iter().position(|sl| {
                    x >= sl.rect.0 - 8.0
                        && x < sl.rect.0 + sl.rect.2 + 8.0
                        && y >= sl.rect.1
                        && y < sl.rect.1 + sl.rect.3
                });
                s.set_hover(i);
                crate::pointer::over(
                    match i {
                        Some(_) => azr_core::pointer::Over::App,
                        None => azr_core::pointer::Over::Nothing,
                    },
                    false,
                );
            });
            LRESULT(0)
        }
        WM_SETCURSOR if crate::pointer::hand_enabled() => LRESULT(1),
        WM_MOUSELEAVE => {
            with(|s| {
                if let Some(st) = s.strip.as_mut() {
                    st.tracking = false;
                }
                s.set_hover(None);
                if s.peek {
                    SetTimer(Some(s.ctl), T_PEEK, 500, None);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with(|s| {
                // A queued app may still be flying in or waiting for Windows
                // to hand it the foreground. Ignore further strip clicks
                // until that handoff finishes so a second click cannot start
                // another restore from stale row visuals.
                let reflowing = s.strip.as_ref().is_some_and(|st| {
                    st.reflow_until
                        .is_some_and(|until| until > std::time::Instant::now())
                });
                if strip_interaction_locked(s.flying(), s.front_pending.is_some(), reflowing) {
                    return;
                }
                let shift = windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                    windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT.0 as i32,
                ) < 0;
                s.activate_strip_at(x, y, shift);
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod rapid_restore_tests {
    use super::{incoming_flight, strip_interaction_locked};

    #[test]
    fn stage_strip_locks_input_during_flight_handoff_and_reflow() {
        assert!(strip_interaction_locked(true, false, false));
        assert!(strip_interaction_locked(false, true, false));
        assert!(strip_interaction_locked(false, false, true));
        assert!(!strip_interaction_locked(false, false, false));
    }

    #[test]
    fn late_park_result_waits_only_for_the_app_flying_in() {
        let show = vec!["chrome.exe".to_string()];
        assert!(incoming_flight(Some(&show), "chrome.exe"));
        assert!(!incoming_flight(Some(&show), "code.exe"));
        assert!(!incoming_flight(None, "chrome.exe"));
    }
}

//! Alt+Tab out of a match in Azr's own look, while Azr itself is closed for
//! the game: drawn by the processor into one layered window by the small
//! process that waits (`game_rest`). The key rules are in
//! `azr_core::switch_keys`, the picture in `game_panel_draw`.
use crate::game_panel_draw::{self as draw, Card, Picture};
use crate::prefs;
use azr_core::dock::items::Win;
use azr_core::switch_keys::{match_next, pick, Act, Held, Key, Keys};
use azr_platform::icons::Bitmap;
use azr_platform::log;
use azr_platform::wins::{caption, enumerate, focus};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, GetStockObject, BLACK_BRUSH, DEVMODEW, ENUM_REGISTRY_SETTINGS, HBRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("AzrGamePanel");
const COVER: PCWSTR = w!("AzrGameCover");
const WM_STEP: u32 = WM_APP + 1;
const WM_ACCEPT: u32 = WM_APP + 2;
const WM_CANCEL: u32 = WM_APP + 3;
const WM_WARM: u32 = WM_APP + 4;
/// Is Alt still down? Its release can be lost (lock screen).
const T_ALT: usize = 1;
/// The screen is back at its own size, or it will not come back.
const T_SCREEN: usize = 2;
/// Longest wait for that before the chosen window is shown.
const SCREEN_WAIT: Duration = Duration::from_millis(1200);

static PANEL: AtomicIsize = AtomicIsize::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
/// The window chosen last, until `take_chosen`.
static CHOSEN: AtomicIsize = AtomicIsize::new(0);
/// The process whose match is running.
static GAME: AtomicU32 = AtomicU32::new(0);

struct Panel {
    hwnd: HWND,
    /// Hides the desktop while it is squeezed into the game's resolution.
    cover: HWND,
    wins: Vec<Win>,
    selected: Option<usize>,
    /// In front when the panel opened.
    from: isize,
    picture: Option<Picture>,
    icons: HashMap<String, Option<Bitmap>>,
    opened: Instant,
    /// Chosen, shown once the screen has its own size again.
    going: Option<(isize, Instant)>,
    /// Times the game took the front back while the user was choosing.
    lost: u32,
}

thread_local! {
    static STATE: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static KEYS: RefCell<Keys> = RefCell::new(Keys::default());
}

fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Starts the panel for as long as the process runs. `own_keys`: with a
/// keyboard hook of its own, else the caller hands every key to `key`.
pub fn start(game: u32, own_keys: bool) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    GAME.store(game, Ordering::Release);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let panel = std::thread::Builder::new()
        .name("azr-game-panel".into())
        .spawn(|| {
            if let Err(e) = run_panel() {
                log::line("panel", &format!("not started: {e}"));
            }
        });
    // Apart from the drawing: every key of the game waits for this thread.
    let keys = own_keys.then(|| {
        std::thread::Builder::new()
            .name("azr-game-keys".into())
            .spawn(run_keys)
    });
    if panel.is_err() || keys.is_some_and(|k| k.is_err()) {
        log::line("panel", "no thread for it");
    }
}

/// The game is over: Windows may give its number to another program.
pub fn end() {
    GAME.store(0, Ordering::Release);
}

/// The user is choosing, or the chosen window is on its way.
pub fn open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// Once after each choice: whether it leads out of the match.
pub fn take_left() -> bool {
    let chosen = CHOSEN.swap(0, Ordering::AcqRel);
    chosen != 0 && !is_game(chosen)
}

fn is_game(hwnd: isize) -> bool {
    let game = GAME.load(Ordering::Acquire);
    game != 0 && crate::fullscreen::gamemode::window_pid(hwnd) == game
}

/// The match still runs, in front or not: every Alt+Tab is this panel's, on
/// its own thread and with the match one press away.
pub fn wanted() -> bool {
    let game = GAME.load(Ordering::Acquire);
    ready() && game != 0 && azr_platform::process::is_alive(game)
}

fn ready() -> bool {
    PANEL.load(Ordering::Acquire) != 0
}

/// Whether the panel of the waiting process is on the screen: Azr, just
/// opened again, leaves that choice to it.
pub fn shown_elsewhere() -> bool {
    unsafe {
        FindWindowW(CLASS, None).is_ok_and(|w| {
            IsWindowVisible(w).as_bool() && !crate::topmost::is_own_window(w.0 as isize)
        })
    }
}

/// From any thread; returns at once.
fn send(act: Act) {
    let (msg, reverse) = match act {
        Act::Step { reverse } => (WM_STEP, reverse),
        Act::Accept => (WM_ACCEPT, false),
        Act::Cancel => (WM_CANCEL, false),
    };
    let panel = HWND(PANEL.load(Ordering::Acquire) as *mut _);
    if !panel.0.is_null() {
        unsafe {
            let _ = PostMessageW(Some(panel), msg, WPARAM(reverse as usize), LPARAM(0));
        }
    }
}

// ---------- keys ----------

fn run_keys() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let module = GetModuleHandleW(None).ok().map(Into::into);
        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0) {
            Ok(hook) => hook,
            Err(e) => {
                log::line("panel", &format!("no keyboard hook: {e}"));
                return;
            }
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && key(&*(lp.0 as *const KBDLLHOOKSTRUCT), wp) {
        return LRESULT(1);
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Runs on a hook thread, always the same one. True: the key is Azr's.
pub fn key(k: &KBDLLHOOKSTRUCT, wp: WPARAM) -> bool {
    let key = match VIRTUAL_KEY(k.vkCode as u16) {
        VK_MENU | VK_LMENU | VK_RMENU => Key::Alt,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Esc,
        _ => return false,
    };
    // Not typed by the user, such as the Alt tap that helps a window up.
    if !ready() || k.flags.contains(LLKHF_INJECTED) {
        return false;
    }
    let is = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 };
    let held = Held {
        alt: k.flags.contains(LLKHF_ALTDOWN),
        ctrl: is(VK_CONTROL),
        shift: is(VK_SHIFT),
        win: is(VK_LWIN) || is(VK_RWIN),
    };
    let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let (take, act) = KEYS.with(|keys| keys.borrow_mut().on_key(key, down, held, k.time));
    if let Some(act) = act {
        send(act);
    }
    take
}

// ---------- the panel ----------

fn run_panel() -> windows_core::Result<()> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        for (class, proc) in [(CLASS, proc as _), (COVER, cover_proc as _)] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: hi,
                lpszClassName: class,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            });
        }
        let make = |class, ex| {
            let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | ex;
            let (name, at) = (w!("Azr"), (0, 0, 1, 1));
            CreateWindowExW(
                ex,
                class,
                name,
                WS_POPUP,
                at.0,
                at.1,
                at.2,
                at.3,
                None,
                None,
                Some(hi),
                None,
            )
        };
        let cover = make(COVER, WS_EX_NOACTIVATE)?;
        let hwnd = make(CLASS, WS_EX_LAYERED)?;
        STATE.with(|s| {
            *s.borrow_mut() = Some(Panel {
                hwnd,
                cover,
                wins: Vec::new(),
                selected: None,
                from: 0,
                picture: None,
                icons: HashMap::new(),
                opened: Instant::now(),
                going: None,
                lost: 0,
            })
        });
        PANEL.store(hwnd.0 as isize, Ordering::Release);
        let _ = PostMessageW(Some(hwnd), WM_WARM, WPARAM(0), LPARAM(0));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// The main screen still has the game's resolution, not the user's.
fn squeezed() -> bool {
    let mut own = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let known = unsafe { EnumDisplaySettingsW(None, ENUM_REGISTRY_SETTINGS, &mut own) }.as_bool();
    known && (own.dmPelsWidth as i32, own.dmPelsHeight as i32) != screen()
}

fn dpi() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

impl Panel {
    fn load_icons(&mut self) -> bool {
        let px = draw::icon_px(dpi());
        let mut new = false;
        for w in &self.wins {
            if !self.icons.contains_key(&w.path) {
                let icon = azr_platform::icons::load(&w.path, px);
                self.icons.insert(w.path.clone(), icon);
                new = true;
            }
        }
        new
    }

    fn list(&mut self) {
        self.wins = enumerate::list_for_switcher(std::process::id());
        let from = self.from;
        match_next(&mut self.wins, |w| w.hwnd == from, |w| is_game(w.hwnd));
    }

    fn draw(&mut self) {
        let cards: Vec<Card> = self
            .wins
            .iter()
            .map(|w| Card {
                title: w.title.clone(),
                icon: self.icons.get(&w.path).cloned().flatten(),
            })
            .collect();
        let light = !prefs::look(prefs::Role::Themed).dark;
        let p = draw::panel(&cards, self.selected, screen(), dpi(), light);
        caption::show_picture(self.hwnd, (p.x, p.y, p.w, p.h), &p.pixels);
        self.picture = Some(p);
    }

    /// The black cover is there exactly while the desktop is squeezed.
    fn cover(&self) -> bool {
        let on = squeezed();
        unsafe {
            if on {
                let (w, h) = screen();
                let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(self.cover, Some(self.hwnd), 0, 0, w, h, flags);
            } else {
                let _ = ShowWindow(self.cover, SW_HIDE);
            }
        }
        on
    }

    fn hide(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_ALT);
            let _ = KillTimer(Some(self.hwnd), T_SCREEN);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            let _ = ShowWindow(self.cover, SW_HIDE);
        }
        self.going = None;
        OPEN.store(false, Ordering::Release);
    }

    fn card_at(&self, x: i32, y: i32) -> Option<usize> {
        let p = self.picture.as_ref()?;
        let (x, y) = (x + p.x, y + p.y);
        p.cards
            .iter()
            .position(|c| x >= c.0 && x < c.0 + c.2 && y >= c.1 && y < c.1 + c.3)
    }
}

fn step(reverse: bool) {
    let opening = with(|p| {
        if p.going.is_some() {
            return None;
        }
        let opening = !open();
        if opening {
            OPEN.store(true, Ordering::Release);
            p.opened = Instant::now();
            p.from = focus::foreground();
            p.selected = None;
            p.lost = 0;
            p.list();
        } else {
            let chosen = p.selected.and_then(|i| p.wins.get(i)).map(|w| w.hwnd);
            p.wins.retain(|w| focus::is_alive(w.hwnd));
            p.selected = chosen.and_then(|c| p.wins.iter().position(|w| w.hwnd == c));
        }
        let front = p.wins.iter().position(|w| w.hwnd == p.from);
        p.selected = pick(p.wins.len(), p.selected, front, reverse);
        p.draw();
        Some((opening, p.hwnd, p.from))
    })
    .flatten();
    let Some((true, hwnd, from)) = opening else {
        return;
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), T_ALT, 40, None);
        SetTimer(Some(hwnd), T_SCREEN, 30, None);
    }
    // Outside the borrow: Windows sends messages to this window meanwhile.
    let ok = take_front(hwnd);
    let squeezed = with(|p| {
        p.cover();
        // Icons not seen before come a moment after the panel.
        if p.load_icons() {
            p.draw();
        }
        (squeezed(), p.opened.elapsed().as_millis(), p.wins.len())
    });
    log::line(
        "panel",
        &format!("open from={from} front={ok} (squeezed, ms, windows)={squeezed:?}"),
    );
}

/// A game that has the screen to itself hides everything until another window
/// is in front, as Windows' own Alt+Tab is.
fn take_front(hwnd: HWND) -> bool {
    unsafe {
        // Windows gives the front only to who had the last input: an empty
        // mouse input counts, and no program sees anything of it.
        let nothing = INPUT {
            r#type: INPUT_MOUSE,
            ..Default::default()
        };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let front = || GetForegroundWindow() == hwnd;
        let mut ok = SetForegroundWindow(hwnd).as_bool() && front();
        if !ok {
            SwitchToThisWindow(hwnd, true);
            // Not `force_foreground`: its Alt tap would end the choice.
            ok = front();
        }
        // The game kept the mouse inside its window.
        let _ = ClipCursor(None::<*const RECT>);
        ok
    }
}

fn accept() {
    let now = with(|p| {
        if !open() || p.going.is_some() {
            return None;
        }
        let target = p.selected.and_then(|i| p.wins.get(i)).map(|w| w.hwnd);
        let target = target.filter(|t| focus::is_alive(*t)).unwrap_or(p.from);
        p.going = Some((target, Instant::now()));
        unsafe {
            let _ = KillTimer(Some(p.hwnd), T_ALT);
        }
        // Back into the match at once; any other window would be squeezed.
        (is_game(target) || !squeezed()).then_some(())
    })
    .flatten();
    if now.is_some() {
        go();
    }
}

fn cancel() {
    if with(|p| p.selected = None).is_some() {
        accept();
    }
}

/// The helper only takes the request: look whether the window came.
fn by_helper(target: isize) -> bool {
    if !crate::admin_helper::front(target) {
        return false;
    }
    let asked = Instant::now();
    while !focus::in_front(target) && asked.elapsed().as_millis() < 500 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    focus::in_front(target)
}

/// Shows the chosen window.
fn go() {
    let Some((target, since)) = with(|p| p.going).flatten() else {
        return;
    };
    let game = is_game(target);
    // Out of sight at once, but still in front: only the program in front may
    // hand that on, and a game takes a while to come.
    with(|p| unsafe {
        caption::show_picture(p.hwnd, (0, 0, 1, 1), &[0]);
        let _ = ShowWindow(p.cover, SW_HIDE);
    });
    // A game running as administrator: only the helper may raise it.
    let ok = by_helper(target) || focus::switch_to(target);
    CHOSEN.store(target, Ordering::Release);
    with(|p| p.hide());
    log::line(
        "panel",
        &format!(
            "to={target} game={} front={ok} waited={} ms squeezed={}",
            game,
            since.elapsed().as_millis(),
            squeezed()
        ),
    );
}

fn on_screen_timer() {
    let front = focus::foreground();
    let again = with(|p| {
        let lost = p.going.is_none() && is_game(front) && p.lost < 3;
        p.lost += lost as u32;
        lost.then_some(p.hwnd)
    });
    if let Some(hwnd) = again.flatten() {
        let ok = take_front(hwnd);
        log::line(
            "panel",
            &format!("the game took the front back; again={ok}"),
        );
    }
    let ready = with(|p| {
        let small = p.cover();
        match p.going {
            Some((_, since)) => !small || since.elapsed() >= SCREEN_WAIT,
            None => false,
        }
    });
    if ready == Some(true) {
        go();
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = || (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_STEP => step(wp.0 != 0),
        WM_ACCEPT => accept(),
        WM_CANCEL => cancel(),
        WM_WARM => {
            with(|p| {
                p.list();
                p.load_icons();
                // Unseen: the first letters drawn take the longest.
                p.draw();
            });
        }
        WM_TIMER if wp.0 == T_ALT => {
            if GetAsyncKeyState(VK_MENU.0 as i32) >= 0 {
                accept();
            }
        }
        WM_TIMER if wp.0 == T_SCREEN => on_screen_timer(),
        // The game let go of its resolution: the middle is elsewhere now.
        WM_DISPLAYCHANGE if open() => {
            with(|p| {
                p.cover();
                p.draw();
                log::line(
                    "panel",
                    &format!(
                        "screen {:?} at {} ms",
                        screen(),
                        p.opened.elapsed().as_millis()
                    ),
                );
            });
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            let hit = with(|p| {
                let hit = p.card_at(x, y);
                if hit.is_some() {
                    p.selected = hit;
                    p.draw();
                }
                hit
            });
            if hit.flatten().is_some() {
                accept();
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn cover_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(h, m, w, l),
    }
}

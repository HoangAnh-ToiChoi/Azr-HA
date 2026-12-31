#![windows_subsystem = "windows"]

mod admin_helper;
mod app_notices;
mod bar_letters;
mod caps_trace;
mod cc_page;
mod clock_page;
mod controlcenter;
mod cost;
mod display;
mod dock;
mod focus_mode;
mod fullscreen;
mod fx;
mod game_panel;
mod game_panel_draw;
mod game_rest;
mod game_typing;
mod game_windows;
mod hotcorners;
mod hud;
mod ime_field;
mod keyhook;
mod launchpad;
mod macshortcuts;
mod mainwin;
mod menubar;
mod menulogo;
mod minimize_source;
mod mission;
mod monitor_follow;
mod motion;
mod netmenu;
mod notch;
mod notification;
mod now_playing;
mod page_draw;
mod panel_shadow;
mod paths;
mod pointer;
mod popup;
mod power;
mod power_menu;
mod prefs;
mod selecting;
mod services;
mod settings_help;
mod settings_win;
mod shell_state;
mod shortcuts;
mod showdesktop;
mod single_instance;
mod soundmenu;
mod spotlight;
mod stage;
mod stall;
mod strip;
mod switcher;
mod topbar_visibility;
mod topmost;
mod trayapps;
mod updates;
mod widgets;
mod window_dots;
mod window_home;
mod winmove_log;

use azr_core::visibility::policy::Mode;
use azr_platform::{log, shell::taskbar};
use azr_ui::glass::Tier;
use windows::core::{w, BOOL};
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::Console::{
    SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::*;

struct Args {
    hide_taskbar: bool,
    demo_surface: bool,
    no_dock: bool,
    no_island: bool,
    no_hud: bool,
    appbar: bool,
    dock_mode: Option<Mode>,
    island_mode: Option<Mode>,
    keep_taskbar: bool,
    open_settings: bool,
    settings_page: Option<u8>,
    settings_scroll: u32,
    open_widgets: bool,
    add_app: Option<String>,
    set_icon: Option<(String, String)>,
    glass: Option<Tier>,
    exit_after: Option<u32>,
    after_game: Option<String>,
}

fn flag_value(v: &[String], name: &str) -> Option<String> {
    v.iter()
        .position(|a| a == name)
        .and_then(|i| v.get(i + 1))
        .cloned()
}

fn parse_args() -> Args {
    let v: Vec<String> = std::env::args().skip(1).collect();
    Args {
        hide_taskbar: v.iter().any(|a| a == "--hide-taskbar"),
        demo_surface: v.iter().any(|a| a == "--demo-surface"),
        no_dock: v.iter().any(|a| a == "--no-dock"),
        no_island: v.iter().any(|a| a == "--no-island"),
        no_hud: v.iter().any(|a| a == "--no-hud"),
        appbar: v.iter().any(|a| a == "--appbar"),
        island_mode: flag_value(&v, "--island-mode").and_then(|s| Mode::parse(&s)),
        dock_mode: flag_value(&v, "--dock-mode").and_then(|s| Mode::parse(&s)),
        add_app: flag_value(&v, "--add-app"),
        set_icon: v
            .iter()
            .position(|a| a == "--set-icon")
            .and_then(|i| Some((v.get(i + 1)?.clone(), v.get(i + 2)?.clone()))),
        open_settings: v.iter().any(|a| a == "--open-settings"),
        settings_page: flag_value(&v, "--settings-page")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|v| *v <= 9),
        settings_scroll: flag_value(&v, "--settings-scroll")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0)
            .min(100000),
        open_widgets: v.iter().any(|a| a == "--open-widgets"),
        keep_taskbar: v.iter().any(|a| a == "--keep-taskbar"),
        glass: flag_value(&v, "--glass").and_then(|s| match s.as_str() {
            "full" => Some(Tier::Full),
            "light" => Some(Tier::Light),
            "solid" => Some(Tier::Solid),
            _ => None,
        }),
        after_game: flag_value(&v, game_rest::AFTER),
        exit_after: v
            .iter()
            .position(|a| a == "--exit-after")
            .and_then(|i| v.get(i + 1))
            .and_then(|s| s.parse().ok()),
    }
}

fn release_all(why: &str) {
    log::line("exit", why);
    pointer::release();
    azr_platform::shell::appbar::release();
    log::line("exit", "appbar ok");
    fx::restore_all();
    log::line("exit", "fx ok");
    // Give windows Stage managed their normal Windows animations back.
    stage::release_transitions();
    log::line("exit", "transitions ok");
    taskbar::restore();
    log::line("exit", "taskbar ok");
}

unsafe extern "system" fn ctrl_handler(t: u32) -> BOOL {
    if t == CTRL_C_EVENT || t == CTRL_BREAK_EVENT || t == CTRL_CLOSE_EVENT {
        release_all("ctrl-handler");
    }
    BOOL(0)
}

struct ExitGuard;
impl Drop for ExitGuard {
    fn drop(&mut self) {
        release_all("drop");
    }
}

fn main() {
    let mut raw = std::env::args_os().skip(1);
    let first = raw.next();
    if first.as_ref().is_some_and(|arg| arg == admin_helper::ARG) {
        admin_helper::run_helper();
        return;
    }
    if first
        .as_ref()
        .is_some_and(|arg| arg == admin_helper::SETUP_ARG)
    {
        let user = raw.next().map(|u| u.to_string_lossy().into_owned());
        std::process::exit(!admin_helper::run_setup(user) as i32);
    }
    if first
        .as_ref()
        .is_some_and(|arg| arg == admin_helper::REMOVE_ARG)
    {
        std::process::exit(!admin_helper::run_remove() as i32);
    }
    if first.is_some_and(|arg| arg == "--taskbar-guard") {
        if let (Some(pid), Some(marker)) = (raw.next(), raw.next()) {
            if let Ok(pid) = pid.to_string_lossy().parse() {
                azr_platform::shell::recovery::wait_and_restore(pid, std::path::Path::new(&marker));
            }
        }
        return;
    }
    if let Some(pid) = flag_value(&std::env::args().collect::<Vec<_>>(), game_rest::ARG) {
        if let Ok(pid) = pid.parse() {
            game_rest::run(pid);
        }
        return;
    }
    let args = parse_args();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    log::init(paths::log());

    let (mutex, event) = match single_instance::acquire(args.open_settings) {
        single_instance::Role::Secondary => return,
        single_instance::Role::Primary(m, e) => (m, e),
    };
    let _keep = mutex;
    azr_platform::diag::log_startup();
    azr_platform::diag::install_crash_log();
    log::line(
        "start",
        &format!("hide={} demo={}", args.hide_taskbar, args.demo_surface),
    );

    taskbar::recover_leftover(&paths::marker());

    std::panic::set_hook(Box::new(|info| {
        log::line("panic", &info.to_string());
        release_all("panic");
    }));
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(ctrl_handler), true);
    }
    let _exit = ExitGuard;

    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }

    let first_launch = prefs::init();
    game_rest::take_over(&args.after_game);
    let pref = prefs::get();
    let host = match azr_ui::host::Host::new() {
        Ok(h) => h,
        Err(e) => {
            log::line("host", &format!("gagal: {e}"));
            return;
        }
    };

    let Ok(main_hwnd) = mainwin::create() else {
        return;
    };
    notification::init(&host.compositor);
    single_instance::listen(event, main_hwnd);
    mainwin::add_tray(main_hwnd);
    if let Some(s) = args.exit_after {
        mainwin::set_exit_timer(main_hwnd, s);
    }

    if let Err(e) = mission::init(&host.compositor) {
        log::line("mission", &format!("gagal: {e}"));
    }
    if let Err(e) = switcher::init() {
        log::line("switcher", &format!("gagal: {e}"));
    }

    if !args.no_dock {
        let created = dock::Dock::create(
            &host,
            main_hwnd,
            dock::Options {
                appbar: args.appbar || (args.dock_mode.is_none() && pref.dock.reserves()),
                mode: args.dock_mode.unwrap_or(pref.dock.mode()),
                glass: args.glass,
            },
        );
        match created {
            Ok(h) => dock::cli_commands(h, args.add_app.clone(), args.set_icon.clone()),
            Err(e) => log::line("dock", &format!("gagal dibuat: {e}")),
        }
    }

    if !args.no_island {
        if let Err(e) = notch::Notch::create(
            &host,
            notch::Options {
                glass: args.glass,
                mode: args.island_mode.unwrap_or(pref.notch.mode()),
                reserve: args.island_mode.is_none() && pref.notch.reserves(),
            },
        ) {
            log::line("notch", &format!("gagal dibuat: {e}"));
        }
    }

    if args.open_settings || args.settings_page.is_some() {
        settings_win::open_page(
            &host.compositor,
            args.settings_page.unwrap_or(0),
            args.settings_scroll as f32,
        );
    }
    if let Err(e) = launchpad::init(&host.compositor) {
        log::line("launchpad", &format!("gagal: {e}"));
    }
    pointer::init();
    if let Err(e) = macshortcuts::init() {
        log::line("macshortcuts", &format!("gagal: {e}"));
    }
    if let Err(e) = azr_platform::clipboard::init() {
        log::line("clipboard", &format!("gagal: {e}"));
    }
    if let Err(e) = spotlight::init(&host.compositor) {
        log::line("spotlight", &format!("gagal: {e}"));
    }
    azr_platform::wins::tracker::install_fx(winmove_log::on_window_event);
    if let Err(e) = stage::init(&host.compositor) {
        log::line("stage", &format!("gagal: {e}"));
    }
    if let Err(e) = controlcenter::init(&host.compositor) {
        log::line("controlcenter", &format!("gagal: {e}"));
    }
    clock_page::init();
    if let Err(e) = menubar::init(&host.compositor) {
        log::line("menubar", &format!("gagal: {e}"));
    }
    if let Err(e) = topmost::init() {
        log::line("topmost", &format!("gagal: {e}"));
    }
    window_dots::init();
    app_notices::init();
    if let Err(e) = hotcorners::init() {
        log::line("hotcorner", &format!("gagal: {e}"));
    }
    if let Err(e) = fx::init(&host) {
        log::line("fx", &format!("gagal: {e}"));
    }
    if let Err(e) = widgets::init(&host.compositor, first_launch) {
        log::line("widgets", &format!("gagal: {e}"));
    }
    azr_platform::sys::trim_later(20_000);
    if args.open_widgets {
        widgets::open_gallery();
    }
    services::init();
    let _hud = if args.no_hud {
        None
    } else {
        hud::Hud::create(&host, args.glass).ok()
    };

    let _demo = if args.demo_surface {
        demo_surface(&host).ok()
    } else {
        None
    };

    mainwin::TAKEOVER_ALLOWED.store(
        !args.no_dock && !args.keep_taskbar,
        std::sync::atomic::Ordering::Relaxed,
    );
    prefs::listen(main_hwnd);
    if pref.autostart {
        mainwin::apply_autostart();
    }
    if pref.hide_snap_bar {
        azr_platform::sys::set_snap_bar(false);
    }
    if args.hide_taskbar
        || (pref.takeover && pref.dock_enabled && !args.no_dock && !args.keep_taskbar)
    {
        mainwin::set_taskbar_hidden(true);
    }
    updates::schedule_check();
    cost::init();

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd == main_hwnd && msg.message == single_instance::WM_OPEN_SETTINGS {
                settings_win::open(&host.compositor);
                continue;
            }
            let _ = TranslateMessage(&msg);
            let t = std::time::Instant::now();
            let cycles = cost::now();
            DispatchMessageW(&msg);
            stall::note(&msg, t.elapsed());
            cost::message(&msg, cycles);
        }
    }
    launchpad::shutdown();
    switcher::shutdown();
    stage::shutdown();
    window_dots::release_full_screens();
    azr_platform::clipboard::shutdown();
    macshortcuts::shutdown();
    release_all("exit");
    unsafe {
        let _ = windows::Win32::System::Threading::TerminateProcess(
            windows::Win32::System::Threading::GetCurrentProcess(),
            0,
        );
    }
    std::process::exit(0);
}

fn demo_surface(host: &azr_ui::host::Host) -> windows::core::Result<azr_ui::host::Surface> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("AzrDemo");
        unsafe extern "system" fn dp(
            h: windows::Win32::Foundation::HWND,
            m: u32,
            w: windows::Win32::Foundation::WPARAM,
            l: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(dp),
            hInstance: hi,
            lpszClassName: class,
            ..Default::default()
        });
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (w_, h_) = (520, 72);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("azr-demo"),
            WS_POPUP | WS_VISIBLE,
            sw / 2 - w_ / 2,
            sh - 12 - h_,
            w_,
            h_,
            None,
            None,
            Some(hi),
            None,
        )?;
        let surface = host.attach(hwnd, (w_ as f32, h_ as f32))?;
        azr_ui::glass::add_panel(
            &host.compositor,
            &surface.root,
            azr_ui::glass::GlassParams::light((w_ as f32, h_ as f32), 24.0),
        )?;
        Ok(surface)
    }
}

use crate::prefs;
use azr_core::window_picture;
use azr_platform::wins::park;
use azr_platform::wins::{enumerate, focus, snapshot, tracker};
use azr_platform::{log, sys};
use azr_ui::gfx::Gfx;
use azr_ui::host::{attach, Host, Surface};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionBitmapInterpolationMode, CompositionDrawingSurface,
    CompositionEasingFunction, CompositionObject, CompositionStretch, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows_core::{Interface, HSTRING};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

const WM_FX: u32 = WM_APP + 60;
const T_CAPTURE: usize = 1;
const T_REFRESH: usize = 2;
const T_HIDE: usize = 3;
const T_RESTORE: usize = 4;

static FX_HWND: AtomicIsize = AtomicIsize::new(0);
const WM_CAPTURE_READY: u32 = WM_APP + 61;

type CaptureResult = Arc<Mutex<Option<(isize, snapshot::Shot, u64)>>>;

#[derive(Clone)]
struct Snap {
    hwnd: isize,
    rect: (i32, i32, i32, i32),
    print: u64,
    surface: CompositionDrawingSurface,
    /// The app, known once its window was closed.
    app: String,
}

struct Fx {
    /// Pictures in a row that were the same as the one kept.
    same_shots: u32,
    hwnd: HWND,
    comp: Compositor,
    gfx: Gfx,
    surface: Surface,
    screen: (i32, i32),
    snap: Option<Snap>,
    parked: Vec<Snap>,
    current: isize,
    sprite: Option<SpriteVisual>,
    genie: Option<ContainerVisual>,
    pending_restore: Option<(isize, isize)>,
    /// Window to minimize, and the Dock, once its picture is taken.
    fresh: Option<(isize, isize)>,
    /// Window (and Dock) whose picture covers it: to be folded next.
    covered: Option<(isize, isize)>,
    /// Window folding under its picture (`window_picture::fold`).
    folding: isize,
    /// How long the next effect holds its first picture before it moves.
    lead: u32,
    /// App to launch (path, name) while its picture grows out of the icon.
    reopening: Option<(String, String)>,
    /// The hidden window that launch will show.
    awaited: isize,
    capture: CaptureResult,
    capture_pending: bool,
    shadow: Option<ShadowWin>,
    shadow_target: isize,
    shadow_key: (i32, i32, i32),
    shadow_rect: (i32, i32, i32, i32),
}

struct ShadowWin {
    hwnd: HWND,
    surface: Surface,
    sprite: SpriteVisual,
}

const T_SHADOW: usize = 5;
const T_SHADOW_WATCH: usize = 6;
const T_FRESH: usize = 7;
const T_COVERED: usize = 8;
const SHADOW_MARGIN: i32 = 44;

thread_local! {
    static FX: RefCell<Option<Fx>> = const { RefCell::new(None) };
}

fn with_fx<R>(f: impl FnOnce(&mut Fx) -> R) -> Option<R> {
    FX.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn enabled() -> bool {
    let p = prefs::get();
    !crate::fullscreen::active() && p.anim && p.min_effect < 2
}

/// Stage sends title-bar minimizes to the queue, so Dock minimizes need snapshots even if effects are off.
fn capture_wanted() -> bool {
    let p = prefs::get();
    !crate::fullscreen::active()
        && azr_core::stage::needs_dock_snapshot(
            p.anim,
            p.min_effect,
            p.stage_minimize_to_queue,
            p.stage,
        )
}

fn genie_on() -> bool {
    prefs::get().min_effect == 0
}

const START_DELAY: u32 = 40;

fn noop() {}

fn hook(event: u32, hwnd: isize) {
    let h = FX_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(h as *mut _)),
                WM_FX,
                WPARAM(event as usize),
                LPARAM(hwnd),
            );
        }
    }
}

pub fn init(host: &Host) -> windows_core::Result<()> {
    restore_all();
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("AzrFx");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi,
            lpszClassName: class,
            ..Default::default()
        });
        let screen = sys::screen_size();
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED,
            class,
            w!("Azr-fx"),
            WS_POPUP,
            0,
            0,
            screen.0,
            screen.1,
            None,
            None,
            Some(hi),
            None,
        )?;
        let _ = SetLayeredWindowAttributes(
            hwnd,
            windows::Win32::Foundation::COLORREF(0),
            255,
            LWA_ALPHA,
        );
        let surface = attach(&host.compositor, hwnd, (screen.0 as f32, screen.1 as f32))?;
        let gfx = Gfx::shared(&host.compositor)?;
        FX_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        FX.with(|c| {
            *c.borrow_mut() = Some(Fx {
                hwnd,
                comp: host.compositor.clone(),
                gfx,
                surface,
                screen,
                snap: None,
                parked: Vec::new(),
                current: 0,
                sprite: None,
                genie: None,
                pending_restore: None,
                fresh: None,
                covered: None,
                folding: 0,
                lead: START_DELAY,
                reopening: None,
                awaited: 0,
                capture: Arc::default(),
                same_shots: 0,
                capture_pending: false,
                shadow: None,
                shadow_target: 0,
                shadow_key: (0, 0, 0),
                shadow_rect: (0, 0, 0, 0),
            })
        });
        prefs::listen(hwnd);
        tracker::install(noop);
        tracker::install_fx(hook);
        if capture_wanted() {
            SetTimer(Some(hwnd), T_REFRESH, 4000, None);
            let fg = focus::foreground();
            if eligible(fg) {
                with_fx(|fx| fx.current = fg);
                SetTimer(Some(hwnd), T_CAPTURE, 600, None);
            }
        }
        {
            let fg = focus::foreground();
            if shadow_eligible(fg) {
                with_fx(|fx| fx.update_shadow(fg, true));
            }
        }
        log::line("fx", "siap");
    }
    Ok(())
}

pub fn restore_all() {
    // Recover windows left off-screen by an interrupted run of an older version.
    let path = crate::paths::config_dir().join("opening.txt");
    if path.is_file() {
        park::restore_file(&path);
    }
}

fn shadow_bitmap(w: i32, h: i32, m: i32, dy: f32, radius: f32, k: i32) -> (u32, u32, Vec<u8>) {
    let (fw, fh) = (w + 2 * m, h + 2 * m);
    let (bw, bh) = (((fw / k).max(2)) as u32, ((fh / k).max(2)) as u32);
    let (hx, hy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (cx, cy) = (fw as f32 / 2.0, fh as f32 / 2.0 + dy);
    let r = radius.min(hx).min(hy);
    let blur = 30.0f32;
    let peak = 0.26f32;
    let mut out = vec![0u8; (bw * bh * 4) as usize];
    for y in 0..bh {
        for x in 0..bw {
            let (px, py) = ((x as f32 + 0.5) * k as f32, (y as f32 + 0.5) * k as f32);
            let (qx, qy) = ((px - cx).abs() - (hx - r), (py - cy).abs() - (hy - r));
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let t = (d / blur).clamp(0.0, 1.0);
            let a = peak * (1.0 - t) * (1.0 - t) * (1.0 - t);
            let i = ((y * bw + x) * 4) as usize;
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    (bw, bh, out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShadowWatch {
    Hide,
    Update(isize),
    Keep,
}

fn decide_watch_shadow(
    target: isize,
    fg: isize,
    fg_eligible: bool,
    target_eligible: bool,
    current_rect: (i32, i32, i32, i32),
    live_rect: Option<(i32, i32, i32, i32)>,
) -> ShadowWatch {
    if target == 0 {
        return ShadowWatch::Hide;
    }
    if fg != target {
        return if fg_eligible {
            ShadowWatch::Update(fg)
        } else {
            ShadowWatch::Hide
        };
    }
    if !target_eligible {
        return ShadowWatch::Hide;
    }
    match live_rect {
        Some(rect) if rect != current_rect => ShadowWatch::Update(target),
        None => ShadowWatch::Hide,
        _ => ShadowWatch::Keep,
    }
}

fn is_alpha_zero(hw: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(hw, GWL_EXSTYLE) as u32;
        if ex & WS_EX_LAYERED.0 == 0 {
            return false;
        }
        let mut alpha = 255u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        GetLayeredWindowAttributes(hw, None, Some(&mut alpha), Some(&mut flags)).is_ok()
            && flags.contains(LWA_ALPHA)
            && alpha == 0
    }
}

fn eligible(h: isize) -> bool {
    if h == 0 || focus::is_desktop(h) || enumerate::cloaked(h) || park::is_parked(h) {
        return false;
    }
    unsafe {
        let hw = HWND(h as *mut _);
        if !IsWindow(Some(hw)).as_bool() || !IsWindowVisible(hw).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hw, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hw, GWL_EXSTYLE) as u32;
        if style & WS_CAPTION.0 != WS_CAPTION.0 || ex & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        if is_alpha_zero(hw) {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hw, Some(&mut pid));
        pid != std::process::id()
    }
}

fn shadow_eligible(h: isize) -> bool {
    if !eligible(h) {
        return false;
    }
    unsafe {
        let hw = HWND(h as *mut _);
        !IsZoomed(hw).as_bool() && !IsIconic(hw).as_bool()
    }
}

fn rect_on_screen(x: i32, y: i32, w: i32, h: i32) -> bool {
    if w < 80 || h < 60 {
        return false;
    }
    let rc = windows::Win32::Foundation::RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    unsafe {
        !windows::Win32::Graphics::Gdi::MonitorFromRect(
            &rc,
            windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL,
        )
        .is_invalid()
    }
}

pub fn restore(target: isize, icon: (i32, i32, i32, i32), dock: isize) -> bool {
    // A Dock minimize animates even when the effect is "none" (see on_event),
    // so its restore must too: `parked` below only holds windows that were
    // animated down, and that is the real gate. Only fullscreen blocks it.
    if crate::fullscreen::active() {
        log::line(
            "fx",
            &format!("restore hwnd={target}: bỏ qua, toàn màn hình"),
        );
        return false;
    }
    let result = with_fx(|fx| {
        // Double-click: already on its way.
        if fx.pending_restore.is_some_and(|(t, _)| t == target) {
            return true;
        }
        if fx.pending_restore.is_some() {
            log::line(
                "fx",
                &format!("restore hwnd={target}: bỏ qua, đang có restore khác"),
            );
            return false;
        }
        let Some(pos) = fx.parked.iter().position(|p| p.hwnd == target) else {
            log::line(
                "fx",
                &format!(
                    "restore hwnd={target}: bỏ qua, không có ảnh chụp (parked={})",
                    fx.parked.len()
                ),
            );
            return false;
        };
        let s = fx.parked.remove(pos);
        let (x, y, w, h) = s.rect;
        fx.lead = START_DELAY.max(crate::stage::make_room(target));
        fx.play(s.surface.clone(), icon, (x, y, w, h), Kind::Restore);
        fx.snap = Some(s);
        fx.pending_restore = Some((target, dock));
        unsafe {
            SetTimer(
                Some(fx.hwnd),
                T_RESTORE,
                fx.lead + Kind::Restore.ms() - 30,
                None,
            );
        }
        true
    });
    if result.is_none() {
        log::line("fx", &format!("restore hwnd={target}: bỏ qua, Fx đang bận"));
    }
    result.unwrap_or(false)
}

/// Dock click on the window in front: it goes down as it looks now, not as it
/// looked at the last picture, up to four seconds ago. False: minimize it
/// without waiting.
pub fn minimize(target: isize, dock: isize) -> bool {
    if crate::fullscreen::active() || !eligible(target) {
        return false;
    }
    with_fx(|fx| {
        fx.current = target;
        fx.capture_current();
        if !fx.capture_pending {
            return false;
        }
        fx.fresh = Some((target, dock));
        unsafe { SetTimer(Some(fx.hwnd), T_FRESH, window_picture::FRESH_MS, None) != 0 }
    })
    .unwrap_or(false)
}

fn minimize_waiting() {
    let Some((target, dock)) = with_fx(|fx| fx.fresh.take()).flatten() else {
        return;
    };
    if focus::in_front(target) && with_fx(|fx| fx.cover(target, dock)).unwrap_or(false) {
        return;
    }
    fold_now(target, dock);
}

fn fold_covered() {
    if let Some((target, dock)) = with_fx(|fx| fx.covered.take()).flatten() {
        fold_now(target, dock);
    }
}

fn fold_now(target: isize, dock: isize) {
    // Another window was chosen meanwhile: this one is not pulled back over it.
    if !focus::in_front(target) || !focus::activate(target, dock) {
        with_fx(|fx| {
            if std::mem::take(&mut fx.folding) == target {
                fx.hide_overlay();
            }
        });
        crate::minimize_source::clear_dock(target);
        crate::stage::cancel_minimize_bypass(target);
        log::line("fx", &format!("minimize failed hwnd={target}"));
    }
}

/// Dock click on an app whose window was closed to the tray: the window grows
/// out of the icon, then the app is asked to show it. False: nothing known,
/// launch the app the plain way.
pub fn reopen(app: &str, launch: &str, name: &str, icon: (i32, i32, i32, i32)) -> bool {
    if !enabled() {
        return false;
    }
    with_fx(|fx| {
        // Double-click: already on its way.
        if fx.reopening.as_ref().is_some_and(|(l, _)| l == launch) {
            return true;
        }
        if fx.pending_restore.is_some() || fx.reopening.is_some() || fx.awaited != 0 {
            return false;
        }
        let Some(s) = fx.parked.iter().rev().find(|s| {
            let visible = unsafe { IsWindowVisible(HWND(s.hwnd as *mut _)).as_bool() };
            window_picture::reopens(&s.app, app, focus::is_alive(s.hwnd), visible)
        }) else {
            return false;
        };
        let (hwnd, surface, rect) = (s.hwnd, s.surface.clone(), s.rect);
        fx.lead = START_DELAY.max(crate::stage::make_room(hwnd));
        if !fx.play(surface, icon, rect, Kind::Restore) {
            return false;
        }
        fx.reopening = Some((launch.to_owned(), name.to_owned()));
        fx.awaited = hwnd;
        unsafe {
            SetTimer(
                Some(fx.hwnd),
                T_RESTORE,
                fx.lead + Kind::Restore.ms() - 30,
                None,
            );
        }
        true
    })
    .unwrap_or(false)
}

fn launch_reopened() {
    let app = with_fx(|fx| {
        let app = fx.reopening.take();
        if app.is_some() && fx.awaited != 0 {
            // The picture stands in for the window until the app shows it.
            unsafe { SetTimer(Some(fx.hwnd), T_HIDE, window_picture::REOPEN_HOLD_MS, None) };
        }
        app
    })
    .flatten();
    if let Some((path, name)) = app {
        crate::dock::dock_launch::open(&path, &name);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Minimize,
    Restore,
}

impl Kind {
    fn ms(self) -> u32 {
        let g = genie_on();
        match self {
            Kind::Minimize => {
                if g {
                    540
                } else {
                    420
                }
            }
            Kind::Restore => {
                if g {
                    470
                } else {
                    340
                }
            }
        }
    }
}

fn span(ms: u32) -> TimeSpan {
    TimeSpan {
        Duration: ms as i64 * 10_000,
    }
}

impl Fx {
    fn ease(
        &self,
        a: (f32, f32),
        b: (f32, f32),
    ) -> windows_core::Result<CompositionEasingFunction> {
        self.comp
            .CreateCubicBezierEasingFunction(
                Vector2 { X: a.0, Y: a.1 },
                Vector2 { X: b.0, Y: b.1 },
            )?
            .cast()
    }

    fn vec3(
        &self,
        obj: &CompositionObject,
        prop: &str,
        from: Vector3,
        frames: &[(f32, Vector3, (f32, f32), (f32, f32))],
        ms: u32,
    ) -> windows_core::Result<()> {
        let a = self.comp.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, from)?;
        for (t, v, c1, c2) in frames {
            a.InsertKeyFrameWithEasingFunction(*t, *v, &self.ease(*c1, *c2)?)?;
        }
        a.SetDuration(span(ms))?;
        a.SetDelayTime(span(self.lead))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        obj.StartAnimation(&HSTRING::from(prop), &a)
    }

    fn scalar(
        &self,
        obj: &CompositionObject,
        prop: &str,
        frames: &[(f32, f32)],
        ms: u32,
    ) -> windows_core::Result<()> {
        let a = self.comp.CreateScalarKeyFrameAnimation()?;
        for (t, v) in frames {
            a.InsertKeyFrame(*t, *v)?;
        }
        a.SetDuration(span(ms))?;
        a.SetDelayTime(span(self.lead))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        obj.StartAnimation(&HSTRING::from(prop), &a)
    }

    fn play(
        &mut self,
        surface: CompositionDrawingSurface,
        a: (i32, i32, i32, i32),
        b: (i32, i32, i32, i32),
        kind: Kind,
    ) -> bool {
        if matches!(kind, Kind::Minimize | Kind::Restore) && genie_on() {
            let (win, icon) = if kind == Kind::Restore {
                (b, a)
            } else {
                (a, b)
            };
            match self.play_genie(surface, win, icon, kind == Kind::Restore) {
                Ok(()) => {
                    log::line(
                        "fx",
                        &format!(
                            "animasi {} genie ({} ms) jendela {win:?} ikon {icon:?}",
                            if kind == Kind::Restore {
                                "restore"
                            } else {
                                "minimize"
                            },
                            kind.ms()
                        ),
                    );
                    self.show_overlay(kind.ms());
                    return true;
                }
                Err(e) => {
                    log::line("fx", &format!("genie gagal: {e}"));
                    return false;
                }
            }
        }
        let mut go = || -> windows_core::Result<()> {
            let (win, icon) = match kind {
                Kind::Restore => (b, a),
                _ => (a, b),
            };
            let (wx, wy, ww, wh) = (
                win.0 as f32,
                win.1 as f32,
                win.2.max(1) as f32,
                win.3.max(1) as f32,
            );
            let (ix, iy, iw, ih) = (
                icon.0 as f32,
                icon.1 as f32,
                icon.2.max(1) as f32,
                icon.3.max(1) as f32,
            );
            if let Some(old) = self.sprite.take() {
                let _ = self.surface.root.Children()?.Remove(&old);
            }
            let sprite = self.comp.CreateSpriteVisual()?;
            let brush = self.comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            let _ = brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear);
            sprite.SetBrush(&brush)?;
            sprite.SetSize(Vector2 { X: ww, Y: wh })?;
            sprite.SetCenterPoint(Vector3 {
                X: ww / 2.0,
                Y: wh / 2.0,
                Z: 0.0,
            })?;
            self.surface.root.Children()?.InsertAtTop(&sprite)?;
            let obj: CompositionObject = sprite.cast()?;
            let at_win = Vector3 {
                X: wx,
                Y: wy,
                Z: 0.0,
            };
            let at_icon = Vector3 {
                X: ix + iw / 2.0 - ww / 2.0,
                Y: iy + ih / 2.0 - wh / 2.0,
                Z: 0.0,
            };
            let (sx, sy) = (iw / ww, ih / wh);
            let one = Vector3 {
                X: 1.0,
                Y: 1.0,
                Z: 1.0,
            };
            let ms = kind.ms();
            match kind {
                Kind::Minimize => {
                    sprite.SetOffset(at_win)?;
                    sprite.SetScale(one)?;
                    // One smooth curve for path, shape and size (no mid-way squash).
                    let curve = ((0.4, 0.0), (0.2, 1.0));
                    self.vec3(
                        &obj,
                        "Offset",
                        at_win,
                        &[(1.0, at_icon, curve.0, curve.1)],
                        ms,
                    )?;
                    let to = Vector3 {
                        X: sx,
                        Y: sy,
                        Z: 1.0,
                    };
                    self.vec3(&obj, "Scale", one, &[(1.0, to, curve.0, curve.1)], ms)?;
                    self.scalar(&obj, "Opacity", &[(0.0, 1.0), (0.5, 1.0), (1.0, 0.0)], ms)?;
                }
                Kind::Restore => {
                    let from = Vector3 {
                        X: sx,
                        Y: sy,
                        Z: 1.0,
                    };
                    sprite.SetOffset(at_icon)?;
                    sprite.SetScale(from)?;
                    self.vec3(
                        &obj,
                        "Offset",
                        at_icon,
                        &[(1.0, at_win, (0.2, 0.8), (0.2, 1.0))],
                        ms,
                    )?;
                    self.vec3(
                        &obj,
                        "Scale",
                        from,
                        &[(1.0, one, (0.2, 0.8), (0.2, 1.0))],
                        ms,
                    )?;
                    self.scalar(&obj, "Opacity", &[(0.0, 0.0), (0.12, 1.0), (1.0, 1.0)], ms)?;
                }
            }
            self.sprite = Some(sprite);
            log::line(
                "fx",
                &format!(
                    "animasi {} ({ms} ms) dari {a:?} ke {b:?}",
                    match kind {
                        Kind::Minimize => "minimize",
                        Kind::Restore => "restore",
                    }
                ),
            );
            self.show_overlay(ms);
            Ok(())
        };
        if let Err(e) = go() {
            log::line("fx", &format!("animasi gagal: {e}"));
            return false;
        }
        true
    }

    fn play_genie(
        &mut self,
        surface: CompositionDrawingSurface,
        win: (i32, i32, i32, i32),
        icon: (i32, i32, i32, i32),
        reverse: bool,
    ) -> windows_core::Result<()> {
        use azr_core::genie::{self, Rect as GRect};
        if let Some(old) = self.genie.take() {
            let _ = self.surface.root.Children()?.Remove(&old);
        }
        if let Some(old) = self.sprite.take() {
            let _ = self.surface.root.Children()?.Remove(&old);
        }
        let w = GRect {
            x: win.0 as f32,
            y: win.1 as f32,
            w: win.2.max(1) as f32,
            h: win.3.max(1) as f32,
        };
        let ic = GRect {
            x: icon.0 as f32,
            y: icon.1 as f32,
            w: icon.2.max(1) as f32,
            h: icon.3.max(1) as f32,
        };
        let n = ((w.h / 5.0) as usize).clamp(48, 120);
        let sh = w.h / n as f32;
        let ms = if reverse {
            Kind::Restore.ms()
        } else {
            Kind::Minimize.ms()
        };
        let samples = ((ms / 12) as usize).clamp(24, 48);
        let root = self.comp.CreateContainerVisual()?;
        self.surface.root.Children()?.InsertAtTop(&root)?;
        let (dur, delay) = (span(ms), span(self.lead));
        let v3 = |p: (f32, f32), z: f32| Vector3 {
            X: p.0,
            Y: p.1,
            Z: z,
        };
        for i in 0..n {
            let s = self.comp.CreateSpriteVisual()?;
            let b = self.comp.CreateSurfaceBrushWithSurface(&surface)?;
            b.SetStretch(CompositionStretch::Fill)?;
            let _ = b.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear);
            b.SetTransformMatrix(Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: n as f32,
                M31: 0.0,
                M32: -(i as f32) * sh,
            })?;
            s.SetBrush(&b)?;
            s.SetSize(Vector2 { X: w.w, Y: sh })?;
            s.SetCenterPoint(Vector3 {
                X: 0.0,
                Y: 0.0,
                Z: 0.0,
            })?;
            let (o0, s0) = genie::slice(i, n, genie::tau_at(0.0, reverse), w, ic);
            s.SetOffset(v3(o0, 0.0))?;
            s.SetScale(v3(s0, 1.0))?;
            root.Children()?.InsertAtTop(&s)?;

            let ao = self.comp.CreateVector3KeyFrameAnimation()?;
            let asc = self.comp.CreateVector3KeyFrameAnimation()?;
            for k in 0..samples {
                let t = k as f32 / (samples - 1) as f32;
                let (o, sc) = genie::slice(i, n, genie::tau_at(t, reverse), w, ic);
                ao.InsertKeyFrame(t, v3(o, 0.0))?;
                asc.InsertKeyFrame(t, v3(sc, 1.0))?;
            }
            for a in [&ao, &asc] {
                a.SetDuration(dur)?;
                a.SetDelayTime(delay)?;
                a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            }
            let obj: CompositionObject = s.cast()?;
            obj.StartAnimation(&HSTRING::from("Offset"), &ao)?;
            obj.StartAnimation(&HSTRING::from("Scale"), &asc)?;
        }
        let fade = self.comp.CreateScalarKeyFrameAnimation()?;
        if reverse {
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(0.08, 1.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
        } else {
            fade.InsertKeyFrame(0.0, 1.0)?;
            fade.InsertKeyFrame(0.88, 1.0)?;
            fade.InsertKeyFrame(1.0, 0.0)?;
        }
        fade.SetDuration(dur)?;
        fade.SetDelayTime(delay)?;
        fade.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        root.SetOpacity(if reverse { 0.0 } else { 1.0 })?;
        root.cast::<CompositionObject>()?
            .StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        self.genie = Some(root);
        Ok(())
    }

    /// Lays the picture of `target` over it and starts it towards the Dock;
    /// the window itself folds under it a moment later.
    fn cover(&mut self, target: isize, dock: isize) -> bool {
        if self.pending_restore.is_some() || self.reopening.is_some() {
            return false;
        }
        let Some(s) = self.snap.clone().filter(|s| s.hwnd == target) else {
            return false;
        };
        crate::dock::reveal_for(START_DELAY + Kind::Minimize.ms() + 450);
        self.lead = START_DELAY;
        let icon = self.icon_rect(target);
        if !self.play(s.surface.clone(), s.rect, icon, Kind::Minimize) {
            return false;
        }
        self.covered = Some((target, dock));
        self.folding = target;
        unsafe { SetTimer(Some(self.hwnd), T_COVERED, window_picture::COVER_MS, None) != 0 }
    }

    fn capture_current(&mut self) {
        let h = self.current;
        if self.capture_pending
            || h == 0
            || !capture_wanted()
            || !eligible(h)
            || focus::is_minimized(h)
            || park::is_parked(h)
        {
            return;
        }
        let result = Arc::clone(&self.capture);
        let ctl = self.hwnd.0 as isize;
        self.capture_pending = std::thread::Builder::new()
            .name("Azr-window-preview".into())
            .spawn(move || {
                let shot = snapshot::capture(h, 1).filter(|shot| !crate::stage::blank(&shot.bmp));
                *result.lock().unwrap_or_else(|e| e.into_inner()) = shot.map(|shot| {
                    let shot = crate::window_dots::dress(h, shot);
                    let print = window_picture::fingerprint(&shot.bmp.bgra);
                    (h, shot, print)
                });
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(ctl as *mut _)),
                        WM_CAPTURE_READY,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            })
            .is_ok();
    }

    fn finish_capture(&mut self) {
        self.capture_pending = false;
        let result = self
            .capture
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some((h, shot, print)) = result else {
            return;
        };
        if h != self.current || !capture_wanted() || !focus::is_alive(h) {
            return;
        }
        let kept = self.snap.as_ref().map(|s| (s.hwnd, s.rect, s.print));
        if window_picture::can_keep(kept, (h, shot.rect, print), self.same_shots) {
            self.same_shots += 1;
            return;
        }
        self.same_shots = 0;
        if let Ok(surface) = self
            .gfx
            .surface_from_bgra(shot.bmp.w, shot.bmp.h, &shot.bmp.bgra)
        {
            self.snap = Some(Snap {
                hwnd: h,
                rect: shot.rect,
                print,
                surface,
                app: String::new(),
            });
        }
    }

    fn icon_rect(&self, hwnd: isize) -> (i32, i32, i32, i32) {
        crate::dock::icon_rect_for(hwnd).unwrap_or((
            self.screen.0 / 2 - 24,
            self.screen.1 - 70,
            48,
            48,
        ))
    }

    fn on_event(&mut self, event: u32, h: isize) {
        self.on_look_event(event, h);
        match event {
            tracker::EV_HIDE => self.on_hide(h),
            tracker::EV_SHOW if h == self.awaited && self.reopening.is_none() => self.on_awaited(),
            _ => {}
        }
        // A Dock-click minimize always plays the Dock animation (Stage mode).
        let dock_min = event == tracker::EV_MINIMIZE_START && crate::minimize_source::from_dock(h);
        if !capture_wanted() && !dock_min {
            return;
        }
        match event {
            tracker::EV_FOREGROUND => {
                if eligible(h) {
                    self.current = h;
                    unsafe {
                        SetTimer(Some(self.hwnd), T_CAPTURE, 350, None);
                    }
                }
            }
            tracker::EV_MOVESIZE_END if h == self.current => unsafe {
                SetTimer(Some(self.hwnd), T_CAPTURE, 350, None);
            },
            tracker::EV_MINIMIZE_START => {
                if let Some(s) = &self.snap {
                    if s.hwnd == h && self.pending_restore.is_none() && (enabled() || dock_min) {
                        let (surface, rect) = (s.surface.clone(), s.rect);
                        let keep = s.clone();
                        let covered = std::mem::take(&mut self.folding);
                        if window_picture::fold(covered, h) == window_picture::Fold::Start {
                            crate::dock::reveal_for(START_DELAY + Kind::Minimize.ms() + 450);
                            self.lead = START_DELAY;
                            let icon = self.icon_rect(h);
                            self.play(surface, rect, icon, Kind::Minimize);
                        }
                        self.keep_picture(keep);
                    }
                }
            }
            tracker::EV_DESTROY => {
                self.parked.retain(|p| p.hwnd != h);
                if self.snap.as_ref().is_some_and(|s| s.hwnd == h) {
                    self.snap = None;
                }
                if self.current == h {
                    self.current = 0;
                }
            }
            _ => {}
        }
    }

    fn hide_shadow(&mut self) {
        self.shadow_target = 0;
        self.shadow_rect = (0, 0, 0, 0);
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_SHADOW);
            let _ = KillTimer(Some(self.hwnd), T_SHADOW_WATCH);
        }
        if let Some(s) = &self.shadow {
            let _ = s.sprite.SetOpacity(0.0);
            unsafe {
                let _ = ShowWindow(s.hwnd, SW_HIDE);
            }
        }
    }

    fn watch_shadow(&mut self) {
        let t = self.shadow_target;
        let fg = focus::foreground();
        let fg_ok = fg != 0 && fg != t && shadow_eligible(fg);
        let t_ok = t != 0 && fg == t && shadow_eligible(t);
        let live_rect = if t_ok { snapshot::frame_rect(t) } else { None };
        match decide_watch_shadow(t, fg, fg_ok, t_ok, self.shadow_rect, live_rect) {
            ShadowWatch::Hide => self.hide_shadow(),
            ShadowWatch::Update(h) => self.update_shadow(h, true),
            ShadowWatch::Keep => {}
        }
    }

    fn on_look_event(&mut self, event: u32, h: isize) {
        match event {
            tracker::EV_FOREGROUND => {
                if shadow_eligible(h) {
                    self.update_shadow(h, true);
                } else {
                    self.hide_shadow();
                }
            }
            tracker::EV_LOCATION if h == self.shadow_target => {
                if shadow_eligible(h) {
                    self.update_shadow(h, false);
                    unsafe {
                        SetTimer(Some(self.hwnd), T_SHADOW, 120, None);
                    }
                } else {
                    self.hide_shadow();
                }
            }
            tracker::EV_MOVESIZE_END if h == self.shadow_target => {
                self.update_shadow(h, true);
            }
            tracker::EV_MINIMIZE_START
            | tracker::EV_DESTROY
            | tracker::EV_HIDE
            | tracker::EV_CLOAKED
                if h == self.shadow_target =>
            {
                self.hide_shadow();
            }
            _ => {}
        }
    }

    fn ensure_shadow_window(&mut self) -> windows_core::Result<()> {
        if self.shadow.is_some() {
            return Ok(());
        }
        unsafe {
            let hi: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("AzrShadow");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(shadow_proc),
                hInstance: hi,
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                class,
                w!("Azr-shadow"),
                WS_POPUP,
                0,
                0,
                100,
                100,
                None,
                None,
                Some(hi),
                None,
            )?;
            let _ = SetLayeredWindowAttributes(
                hwnd,
                windows::Win32::Foundation::COLORREF(0),
                255,
                LWA_ALPHA,
            );
            let surface = attach(&self.comp, hwnd, (100.0, 100.0))?;
            let sprite = self.comp.CreateSpriteVisual()?;
            surface.root.Children()?.InsertAtTop(&sprite)?;
            self.shadow = Some(ShadowWin {
                hwnd,
                surface,
                sprite,
            });
        }
        Ok(())
    }

    fn update_shadow(&mut self, h: isize, full: bool) {
        if crate::fullscreen::active() {
            self.hide_shadow();
            return;
        }
        let p = prefs::get();
        if !p.win_shadow || h == 0 || !shadow_eligible(h) {
            self.hide_shadow();
            return;
        }
        let Some((x, y, w, ht)) = snapshot::frame_rect(h) else {
            self.hide_shadow();
            return;
        };
        if !rect_on_screen(x, y, w, ht) {
            self.hide_shadow();
            return;
        }
        if self.ensure_shadow_window().is_err() {
            return;
        }
        let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96) as f32 / 96.0;
        let (m, dy, radius) = (
            (SHADOW_MARGIN as f32 * scale) as i32,
            10.0 * scale,
            8.0 * scale,
        );
        let (fw, fh) = (w + 2 * m, ht + 2 * m);
        let key = (fw, fh, radius as i32);
        let go = |this: &mut Fx| -> windows_core::Result<()> {
            let Some(sh) = &this.shadow else {
                return Ok(());
            };
            if full && key != this.shadow_key {
                let (bw, bh, data) = shadow_bitmap(w, ht, m, dy, radius, 4);
                let surface = this.gfx.surface_from_bgra(bw, bh, &data)?;
                let brush = this.comp.CreateSurfaceBrushWithSurface(&surface)?;
                brush.SetStretch(CompositionStretch::Fill)?;
                sh.sprite.SetBrush(&brush)?;
                sh.sprite.SetSize(Vector2 {
                    X: fw as f32,
                    Y: fh as f32,
                })?;
                sh.surface.root.SetSize(Vector2 {
                    X: fw as f32,
                    Y: fh as f32,
                })?;
                this.shadow_key = key;
            }
            if !shadow_eligible(h) {
                return Err(windows_core::Error::empty());
            }
            let _ = sh.sprite.SetOpacity(1.0);
            unsafe {
                let below = GetWindow(HWND(h as *mut _), GW_HWNDNEXT).unwrap_or(HWND_BOTTOM);
                let _ = SetWindowPos(
                    sh.hwnd,
                    Some(below),
                    x - m,
                    y - m,
                    fw,
                    fh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            Ok(())
        };
        if go(self).is_ok() {
            self.shadow_target = h;
            self.shadow_rect = (x, y, w, ht);
            unsafe {
                SetTimer(Some(self.hwnd), T_SHADOW_WATCH, 250, None);
            }
        } else {
            self.hide_shadow();
        }
    }

    /// Under the Dock: a tall window going down must not cover its icons.
    fn show_overlay(&self, ms: u32) {
        let below = match crate::dock::window() {
            0 => HWND_TOPMOST,
            dock => HWND(dock as *mut _),
        };
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(below),
                0,
                0,
                self.screen.0,
                self.screen.1,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(self.hwnd), T_HIDE, self.lead + ms + 80, None);
        }
    }

    /// Keeps the picture of a window that left the screen, for its return.
    fn keep_picture(&mut self, picture: Snap) {
        self.parked.retain(|p| p.hwnd != picture.hwnd);
        self.parked.push(picture);
        let sizes: Vec<_> = self.parked.iter().map(|p| (p.rect.2, p.rect.3)).collect();
        self.parked.drain(..window_picture::too_many(&sizes));
    }

    fn on_hide(&mut self, h: isize) {
        let hidden = unsafe { !IsWindowVisible(HWND(h as *mut _)).as_bool() };
        if !hidden || !focus::is_alive(h) {
            return;
        }
        let Some(mut picture) = self.snap.clone().filter(|s| s.hwnd == h) else {
            return;
        };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid)) };
        picture.app = enumerate::exe_path_of_pid(pid).unwrap_or_default();
        self.keep_picture(picture);
    }

    fn on_awaited(&mut self) {
        let target = self.awaited;
        // Its three buttons are laid out under the picture, before it goes:
        // else those of Windows show for a moment.
        if let Some((x, y, w, h)) = snapshot::frame_rect(std::mem::take(&mut self.awaited)) {
            crate::window_dots::coming(target, (x, y, w, h));
        }
        // Shown is not drawn yet.
        unsafe { SetTimer(Some(self.hwnd), T_HIDE, 100, None) };
    }

    fn hide_overlay(&mut self) {
        if let Some(old) = self.genie.take() {
            if let Ok(k) = self.surface.root.Children() {
                let _ = k.Remove(&old);
            }
        }
        if let Some(old) = self.sprite.take() {
            if let Ok(k) = self.surface.root.Children() {
                let _ = k.Remove(&old);
            }
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn apply_prefs(&mut self) {
        let fg = focus::foreground();
        if shadow_eligible(fg) {
            self.update_shadow(fg, true);
        } else {
            self.hide_shadow();
        }
        unsafe {
            if capture_wanted() {
                SetTimer(Some(self.hwnd), T_REFRESH, 4000, None);
                if self.current == 0 {
                    let fg = focus::foreground();
                    if eligible(fg) {
                        self.current = fg;
                        SetTimer(Some(self.hwnd), T_CAPTURE, 200, None);
                    }
                }
            } else {
                let _ = KillTimer(Some(self.hwnd), T_REFRESH);
                self.snap = None;
                self.hide_overlay();
                restore_all();
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CAPTURE_READY => {
            let ready = with_fx(|fx| {
                fx.finish_capture();
                let Some((target, _)) = fx.fresh else {
                    return false;
                };
                if fx.snap.as_ref().is_some_and(|s| s.hwnd == target) {
                    return true;
                }
                // That was the window in front before.
                fx.capture_current();
                false
            });
            if ready == Some(true) {
                minimize_waiting();
            }
            LRESULT(0)
        }
        WM_FX => {
            with_fx(|fx| fx.on_event(wp.0 as u32, lp.0));
            LRESULT(0)
        }
        crate::fullscreen::WM_FULLSCREEN => {
            with_fx(|fx| {
                if crate::fullscreen::active() {
                    fx.hide_shadow();
                    fx.hide_overlay();
                    fx.pending_restore = None;
                    fx.awaited = 0;
                } else {
                    fx.apply_prefs();
                }
            });
            LRESULT(0)
        }
        prefs::WM_PREFS => {
            with_fx(|fx| fx.apply_prefs());
            LRESULT(0)
        }
        WM_TIMER => {
            let id = wp.0;
            match id {
                // T_HIDE is killed only once it really ran: if Fx is busy the
                // timer retries instead of leaving the overlay on screen.
                T_CAPTURE | T_RESTORE | T_SHADOW | T_FRESH | T_COVERED => {
                    let _ = KillTimer(Some(hwnd), id);
                }
                _ => {}
            }
            // Not before the app was even called: it is still on its way.
            let given_up = |fx: &mut Fx| fx.awaited != 0 && fx.reopening.is_none();
            if id == T_HIDE && with_fx(given_up).unwrap_or(false) {
                crate::stage::room_unused();
            }
            match id {
                T_FRESH => minimize_waiting(),
                T_COVERED => fold_covered(),
                T_RESTORE => launch_reopened(),
                _ => {}
            }
            with_fx(|fx| match id {
                T_SHADOW => {
                    let t = fx.shadow_target;
                    if t != 0 {
                        fx.update_shadow(t, true);
                    }
                }
                T_SHADOW_WATCH => fx.watch_shadow(),
                T_CAPTURE | T_REFRESH => fx.capture_current(),
                T_HIDE => {
                    let _ = KillTimer(Some(hwnd), T_HIDE);
                    fx.hide_overlay();
                    fx.pending_restore = None;
                    fx.awaited = 0;
                    fx.folding = 0;
                }
                T_RESTORE => {
                    if let Some((t, dock)) = fx.pending_restore {
                        if let Some(s) = fx.snap.as_ref().filter(|s| s.hwnd == t) {
                            crate::window_dots::coming(t, s.rect);
                        }
                        let ok = focus::activate(t, dock);
                        log::line("fx", &format!("restore hwnd={t} ok={ok}"));
                    }
                }
                _ => {}
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn shadow_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(-1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod shadow_tests {
    use super::{decide_watch_shadow, ShadowWatch};

    #[test]
    fn watch_hides_shadow_when_target_becomes_ineligible_or_vanishes() {
        let rect = (48, 32, 1600, 900);
        assert_eq!(
            decide_watch_shadow(10, 10, false, false, rect, Some(rect)),
            ShadowWatch::Hide
        );
        assert_eq!(
            decide_watch_shadow(10, 10, false, true, rect, None),
            ShadowWatch::Hide
        );
        assert_eq!(
            decide_watch_shadow(10, 20, false, false, rect, None),
            ShadowWatch::Hide
        );
        assert_eq!(
            decide_watch_shadow(10, 20, true, false, rect, None),
            ShadowWatch::Update(20)
        );
        assert_eq!(
            decide_watch_shadow(10, 10, false, true, rect, Some(rect)),
            ShadowWatch::Keep
        );
    }
}

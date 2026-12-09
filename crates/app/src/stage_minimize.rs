//! Stage Manager queue behaviour that goes beyond "switch parks the previous
//! app": the minimize button sending an app to the queue, queue overflow to the
//! Dock, several apps sharing the main screen, and where a slide ends.
//! Wiring lives in `stage.rs`; every decision is taken in `azr_core::stage`.

use super::*;
use azr_core::stage::{minimize_route, minimizes_to_park, MinimizeRoute, MinimizeSource};
use azr_core::winrect::{minimize_slide_start, slide_in_rects};
use std::time::{Duration, Instant};

/// Wait after the last minimize before deciding (a Win+M burst must be complete).
// Keep the minimize and Stage flight visually connected. The app snapshots
// are already cached while on screen, so we only need a short burst window.
const MIN_SETTLE_MS: u32 = 32;
/// How long after parking a minimized window a parked foreground is ignored.
const MIN_GUARD_MS: u64 = 400;
/// How long an Azr-made minimize may still be waiting for its event.
// Windows can report one minimize twice, and a failed park re-minimizes the
// window: any minimize of a window Azr just handled is ignored this long,
// otherwise minimize -> queue -> Dock -> queue loops forever.
const OWN_MIN_TTL: Duration = Duration::from_millis(3000);

/// Minimize bookkeeping kept in `St`.
pub(super) struct MinState {
    /// Until when a foreground change onto a parked window is ignored.
    guard: Instant,
    /// Minimize events waiting for [`MIN_SETTLE_MS`].
    pub(super) pending: Vec<(isize, Instant)>,
    /// Slide start of windows parked before `apply` runs.
    pub(super) outs: Vec<(String, Rect)>,
    /// Windows Azr minimized itself (queue overflow); their event is not a user minimize.
    own: Vec<(isize, Instant)>,
    /// Snapshot requests started at EVENT_SYSTEM_MINIMIZESTART.
    pub(super) capture_pending: std::collections::HashMap<isize, String>,
    /// Snapshots completed before the window was parked, keyed by HWND.
    pub(super) pre_shots: std::collections::HashMap<isize, Bitmap>,
}

impl Default for MinState {
    fn default() -> Self {
        Self {
            guard: Instant::now(),
            pending: Vec::new(),
            outs: Vec::new(),
            own: Vec::new(),
            capture_pending: std::collections::HashMap::new(),
            pre_shots: std::collections::HashMap::new(),
        }
    }
}

/// `WM_MIN` from the WinEvent hook.
pub(super) fn on_message(hwnd: isize) -> LRESULT {
    with(|s| {
        if s.active {
            s.queue_minimize(hwnd);
        }
    });
    LRESULT(0)
}

/// `T_MIN`: the minimize burst has settled.
pub(super) fn on_timer(ctl: HWND) {
    unsafe {
        let _ = KillTimer(Some(ctl), T_MIN);
    }
    with(|s| {
        if s.active {
            s.flush_minimizes();
            s.release_parked_foreground();
        }
    });
}

impl St {
    /// Asks the model, with the settings read now, what switching to `app` changes.
    /// `hwnd` is the window that came to the front.
    pub(super) fn focus_model(&mut self, app: &str, running: &[String], hwnd: isize) -> Change {
        let p = prefs::get();
        self.model
            .set_screen_apps(p.stage_screen_apps.clamp(1, 3) as usize);
        self.model.overflow_to_dock = p.stage_overflow_to_dock;
        let maximized = self
            .parked
            .iter()
            .find(|(k, _)| k.hwnd == hwnd)
            .map(|(k, _)| k.maximized)
            .unwrap_or_else(|| unsafe { IsZoomed(HWND(hwnd as *mut _)).as_bool() });
        if self.model.screen_apps > 1 {
            self.sync_maximized();
        }
        self.model.focus_ex(app, running, maximized)
    }

    /// Tells the model which on-screen apps really have a maximized window now.
    fn sync_maximized(&mut self) {
        let zoomed: Vec<String> = enumerate::list(std::process::id())
            .iter()
            .filter(|w| {
                self.parked
                    .iter()
                    .any(|(p, _)| p.hwnd == w.hwnd && p.maximized)
                    || unsafe { IsZoomed(HWND(w.hwnd as *mut _)).as_bool() }
            })
            .map(|w| key_of(&w.path))
            .filter(|k| self.model.current.contains(k))
            .collect();
        self.model.set_maximized(&zoomed);
    }

    /// A window was maximized in place: the other shared apps leave the screen.
    pub(super) fn maximize_check(&mut self) {
        if !self.active || self.model.screen_apps < 2 || self.model.current.len() < 2 {
            return;
        }
        let fg = focus::foreground();
        if fg != 0 && unsafe { IsZoomed(HWND(fg as *mut _)).as_bool() } {
            self.refresh();
        }
    }

    /// After the minimize guard, a parked window must not stay in front: treat
    /// it as the user switching to it, which brings it back on screen.
    fn release_parked_foreground(&mut self) {
        // A slide-in (e.g. a Dock click bringing the app back) owns the focus.
        if Instant::now() < self.min.guard || self.fly.is_some() || Instant::now() < self.busy_until
        {
            return;
        }
        let fg = focus::foreground();
        if fg == 0 || !park::is_parked(fg) {
            return;
        }
        // Windows handed focus to a queued window after a minimize: keep it in
        // the queue and give focus to what is still on screen (or the desktop).
        let wins = enumerate::list(std::process::id());
        let on_screen = self.model.current.iter().rev().find_map(|app| {
            wins.iter()
                .find(|w| {
                    key_of(&w.path) == *app
                        && !park::is_parked(w.hwnd)
                        && !focus::is_minimized(w.hwnd)
                })
                .map(|w| w.hwnd)
        });
        match on_screen {
            Some(h) => {
                focus::force_foreground(h);
            }
            None => park::give_up_foreground(HWND(fg as *mut _)),
        }
    }

    /// Queue overflow to the Dock: parked windows are minimized straight from
    /// the parked state with their saved place, so no frame shows on screen and
    /// the Dock restores them where they were.
    pub(super) fn dock_apps(&mut self, apps: &[String], wins: &[azr_core::dock::items::Win]) {
        if apps.is_empty() {
            return;
        }
        for w in wins.iter().filter(|w| apps.contains(&key_of(&w.path))) {
            if focus::is_minimized(w.hwnd) {
                continue;
            }
            self.min.own.push((w.hwnd, Instant::now()));
            match self.parked.iter().position(|(p, _)| p.hwnd == w.hwnd) {
                Some(i) => park::unpark_minimized(&self.parked.remove(i).0),
                None => unsafe {
                    let _ = ShowWindow(HWND(w.hwnd as *mut _), SW_SHOWMINNOACTIVE);
                },
            }
        }
        self.save();
    }

    /// Where a parked window will be put back, nudged clear of the queue strip.
    pub(super) fn landing(&self, p: &Parked) -> Parked {
        let mut q = *p;
        let Some(s) = self.strip.as_ref() else {
            return q;
        };
        let sw = azr_platform::sys::screen_size().0;
        let edge = (s.w + 8.0 * s.dpi) as i32;
        if !q.maximized && s.right && q.rect.2 > sw - edge {
            let dx = (q.rect.2 - (sw - edge)).min(q.rect.0.max(0));
            q.rect = (q.rect.0 - dx, q.rect.1, q.rect.2 - dx, q.rect.3);
        } else if !q.maximized && !s.right && q.rect.0 < edge {
            let dx = edge - q.rect.0;
            q.rect = (q.rect.0 + dx, q.rect.1, q.rect.2 + dx, q.rect.3);
            if q.rect.2 > sw {
                q.rect.2 = sw;
            }
        }
        q
    }

    /// Start (the queue card `from`) and end (where the window really lands)
    /// of the slide into the main screen. `None`: nothing parked for `app`.
    pub(super) fn slide_rects(&self, app: &str, from: Rect) -> Option<(Rect, Rect)> {
        let (p, _) = self.parked.iter().find(|(_, a)| a == app)?;
        let q = self.landing(p);
        let card = (
            from.0.round() as i32,
            from.1.round() as i32,
            (from.0 + from.2).round() as i32,
            (from.1 + from.3).round() as i32,
        );
        let (_, end) = match park::work_area_of(q.rect) {
            Some(work) => slide_in_rects(card, q.rect, q.maximized, work),
            None => (card, q.rect),
        };
        // The slide starts at the card, with its exact (fractional) position.
        Some((
            from,
            (
                end.0 as f32,
                end.1 as f32,
                (end.2 - end.0) as f32,
                (end.3 - end.1) as f32,
            ),
        ))
    }

    /// The minimize button sends the window's app to the front of the queue.
    fn on_minimize(&mut self, hwnd: isize) {
        if !prefs::get().stage_minimize_to_queue || crate::fullscreen::on_selected() || is_own(hwnd)
        {
            return;
        }
        let wins = enumerate::list(std::process::id());
        let Some(w) = wins.iter().find(|w| w.hwnd == hwnd) else {
            return;
        };
        let app = key_of(&w.path);
        if app.is_empty() || excluded(&app) || self.refused.contains(&app) {
            return;
        }
        let running = running_apps(&wins, &self.refused);
        self.model.prune(&running);
        self.model
            .set_screen_apps(prefs::get().stage_screen_apps.clamp(1, 3) as usize);
        self.model.overflow_to_dock = prefs::get().stage_overflow_to_dock;
        // Whatever happens next, this window's own echo events must not re-enter.
        self.min.own.push((hwnd, Instant::now()));
        if let Some(bitmap) = self.min.pre_shots.remove(&hwnd) {
            self.shots.insert(app.clone(), bitmap);
        }
        let before = self.model.clone();
        let ch = self.model.minimize(&app);
        if ch.park.is_empty() {
            return;
        }
        self.finish_fly();
        let Some(outs) = self.park_minimized_window(hwnd, &app) else {
            self.model = before;
            return;
        };
        self.min.outs = outs;
        self.apply(ch, &wins, 0);
        self.min.guard = self.busy_until + Duration::from_millis(MIN_GUARD_MS);
    }

    /// Minimize events wait [`MIN_SETTLE_MS`] so a Win+M burst is seen whole.
    fn queue_minimize(&mut self, hwnd: isize) {
        // A fullscreen game's minimize event can arrive while Windows is
        // switching display modes and the fullscreen monitor latch is settling.
        // Never send that game through Stage's minimize-to-queue path.
        if crate::fullscreen::is_game_window(hwnd) {
            return;
        }
        self.min.own.retain(|(_, t)| t.elapsed() < OWN_MIN_TTL);
        if self.min.own.iter().any(|&(w, _)| w == hwnd) {
            return;
        }
        // Any user minimize: the window Windows activates next must not pull a
        // queued app onto the screen.
        let soon = Instant::now() + Duration::from_millis(800);
        if self.min.guard < soon {
            self.min.guard = soon;
        }
        let source = if crate::minimize_source::from_dock(hwnd) {
            MinimizeSource::Dock
        } else {
            MinimizeSource::Other
        };
        let to_queue = prefs::get().stage_minimize_to_queue;
        if minimize_route(source, to_queue) == MinimizeRoute::Dock {
            if source == MinimizeSource::Dock && to_queue {
                // Dock-made minimize: stays a plain minimize, echoes are ignored.
                self.min.own.push((hwnd, Instant::now()));
            }
            return;
        }
        // Capture before Windows finishes minimizing the window. The worker
        // keeps PrintWindow off the Stage message loop, avoiding a UI hitch.
        if !self.min.capture_pending.contains_key(&hwnd) {
            let wins = enumerate::list(std::process::id());
            if let Some(w) = wins.iter().find(|w| w.hwnd == hwnd) {
                let app = key_of(&w.path);
                if !app.is_empty()
                    && !excluded(&app)
                    && !is_own(hwnd)
                    && !self.shot_pending.contains_key(&app)
                {
                    if self.shot_worker.is_none() {
                        self.shot_worker = ShotWorker::start(self.ctl.0 as isize);
                    }
                    if let Some(worker) = &self.shot_worker {
                        if worker.requests.try_send((app.clone(), hwnd)).is_ok() {
                            self.min.capture_pending.insert(hwnd, app);
                        }
                    }
                }
            }
        }
        self.min.pending.push((hwnd, Instant::now()));
        unsafe {
            SetTimer(Some(self.ctl), T_MIN, MIN_SETTLE_MS, None);
        }
    }

    fn flush_minimizes(&mut self) {
        let pending = std::mem::take(&mut self.min.pending);
        let Some(&(_, t0)) = pending.first() else {
            return;
        };
        let events: Vec<(isize, u64)> = pending
            .iter()
            .map(|&(w, t)| (w, t.saturating_duration_since(t0).as_millis() as u64))
            .collect();
        let selected = minimizes_to_park(&events);
        for &(hwnd, _) in &pending {
            if !selected.contains(&hwnd) {
                self.min.capture_pending.remove(&hwnd);
                self.min.pre_shots.remove(&hwnd);
            }
        }
        for hwnd in selected {
            self.on_minimize(hwnd);
        }
    }

    /// Parks the window that was just minimized; returns where its slide
    /// starts. `None`: the window could not be parked and stays minimized.
    fn park_minimized_window(&mut self, hwnd: isize, app: &str) -> Option<Vec<(String, Rect)>> {
        let Some(p) = park::park_minimized(hwnd) else {
            log::line(
                "stage",
                &format!("{app}: cửa sổ thu nhỏ không vào cột được"),
            );
            return None;
        };
        self.parked.push((p, app.to_string()));
        if !self.shots.contains_key(app) && !self.shot_pending.contains_key(app) {
            // Retry asynchronously after parking if the pre-minimize capture
            // was unavailable. Never block the Stage UI thread on PrintWindow.
            if self.shot_worker.is_none() {
                self.shot_worker = ShotWorker::start(self.ctl.0 as isize);
            }
            if let Some(worker) = &self.shot_worker {
                if worker.requests.try_send((app.to_string(), hwnd)).is_ok() {
                    self.shot_pending.insert(app.to_string(), hwnd);
                }
            }
        }
        if !self.shots.contains_key(app) {
            return Some(vec![]);
        }
        // The slide starts where the window was last on screen.
        let work = park::work_area_of(p.rect).unwrap_or(p.rect);
        let (l, t, r, b) = minimize_slide_start(p.rect, p.maximized, work);
        Some(vec![(
            app.to_string(),
            (l as f32, t as f32, (r - l) as f32, (b - t) as f32),
        )])
    }

    /// Right after a minimize parks a window, Windows hands the foreground to
    /// the next window, which may itself be parked; that must not pull it
    /// out of the queue. Only until the guard deadline.
    pub(super) fn ignore_just_minimized(&mut self, fg: isize) -> bool {
        let left = self.min.guard.saturating_duration_since(Instant::now());
        let ignore = fg != 0 && !left.is_zero() && park::is_parked(fg);
        if ignore {
            // Look again when the guard ends: a parked window must not stay in front.
            unsafe {
                SetTimer(Some(self.ctl), T_MIN, left.as_millis() as u32 + 40, None);
            }
        }
        ignore
    }
}

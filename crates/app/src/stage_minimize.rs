//! Stage Manager queue behaviour that goes beyond "switch parks the previous
//! app": the minimize button sending an app to the queue, queue overflow to the
//! Dock, several apps sharing the main screen, and where a slide ends.
//! Wiring lives in `stage.rs`; every decision is taken in `azr_core::stage`.

use super::*;
use azr_core::stage::{
    brought_back_since, minimize_is_echo, minimize_route, minimizes_to_park, MinimizeRoute,
    MinimizeSource,
};
use azr_core::winrect::{minimize_slide_start, slide_in_rects};
use std::time::{Duration, Instant};

/// Wait after the last minimize before deciding (a Win+M burst must be complete).
// Keep the minimize and Stage flight visually connected. The app snapshots
// are already cached while on screen, so we only need a short burst window.
const MIN_SETTLE_MS: u32 = 32;
/// How long an Azr-made minimize may still be waiting for its event.
// Windows can report one minimize twice, and a failed park re-minimizes the
// window: any minimize of a window Azr just handled is ignored this long,
// otherwise minimize -> queue -> Dock -> queue loops forever.
const OWN_MIN_TTL: Duration = Duration::from_millis(azr_core::stage::MINIMIZE_ECHO_MS);

/// A window that goes down without a card in the queue looks lost to the user:
/// say why in the log.
fn left_minimized(hwnd: isize, why: &str) {
    log::line("stage", &format!("minimize hwnd={hwnd} not queued: {why}"));
}

/// A new minimize must wait until both the current slide and foreground handoff
/// are complete; otherwise apply() retires the current fly early.
fn minimize_must_wait(flying: bool, foreground_handoff: bool) -> bool {
    flying || foreground_handoff
}

#[cfg(test)]
mod minimize_flight_tests {
    use super::minimize_must_wait;

    #[test]
    fn rapid_minimizes_wait_for_each_active_flight_and_handoff() {
        assert!(minimize_must_wait(true, false));
        assert!(minimize_must_wait(false, true));
        assert!(minimize_must_wait(true, true));
        assert!(!minimize_must_wait(false, false));
    }
}

/// Minimize bookkeeping kept in `St`.
pub(super) struct MinState {
    /// Minimize events waiting for [`MIN_SETTLE_MS`].
    pub(super) pending: Vec<(isize, Instant)>,
    /// Slide start of windows parked before `apply` runs.
    pub(super) outs: Vec<(String, Rect)>,
    /// Windows Azr minimized itself (queue overflow); their event is not a user minimize.
    pub(super) own: Vec<(isize, Instant)>,
    /// Windows restored while Stage classifies whether a minimize should enter the queue.
    pub(super) restored_early: Vec<isize>,
    /// Minimize commands held by the CBT hook while Stage classifies them.
    pub(super) blocked: Vec<isize>,
    /// Snapshot requests started at EVENT_SYSTEM_MINIMIZESTART.
    pub(super) capture_pending: std::collections::HashMap<isize, String>,
    /// Snapshots completed before the window was parked, keyed by HWND.
    pub(super) pre_shots: std::collections::HashMap<isize, Bitmap>,
    /// Minimized windows whose fly already started; parked on the next `T_MIN`
    /// tick so the (cross-process, sometimes slow) move never delays the fly.
    pub(super) to_park: Vec<(isize, String)>,
}

impl Default for MinState {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            outs: Vec::new(),
            own: Vec::new(),
            restored_early: Vec::new(),
            blocked: Vec::new(),
            capture_pending: std::collections::HashMap::new(),
            pre_shots: std::collections::HashMap::new(),
            to_park: Vec::new(),
        }
    }
}

/// `WM_MIN` from the WinEvent hook.
pub(super) fn on_message(hwnd: isize) -> LRESULT {
    with(|s| {
        if s.active {
            s.queue_minimize(hwnd, false);
        }
    });
    LRESULT(0)
}

/// A global CBT hook held the minimize command before Windows changed the
/// window state. Queue it using Stage's normal path; declined requests are
/// completed as real minimizes.
pub(super) fn on_cbt_minimize(hwnd: isize) -> LRESULT {
    with(|s| {
        if s.active {
            s.queue_minimize(hwnd, true);
        } else {
            s.complete_minimize(hwnd);
        }
    });
    LRESULT(0)
}

/// `WM_PARKED`: a worker finished moving a minimized window off screen.
pub(super) fn on_parked() -> LRESULT {
    let shots = winops::take_shots();
    let icons = winops::take_icons();
    let done = winops::take_parked();
    with(|s| {
        if s.active {
            let px = s.icon_px();
            for (app, at, b) in icons {
                s.icon_pending.remove(&app);
                if at == px {
                    s.icons.entry(app).or_insert(b);
                }
            }
            s.take_worker_shots(shots);
            s.finish_parks(done);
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
            {
                let _span = crate::stall::Span::new("min.timer.park");
                s.park_deferred();
            }
            {
                let _span = crate::stall::Span::new("min.timer.flush");
                s.flush_minimizes();
            }
            {
                let _span = crate::stall::Span::new("min.timer.focus");
                s.release_parked_foreground();
            }
        }
    });
}

impl St {
    pub(super) fn complete_minimize(&mut self, hwnd: isize) {
        if focus::is_minimized(hwnd) {
            return;
        }
        let hook_ready = self
            .cbt_hook
            .as_ref()
            .is_none_or(|hook| hook.allow_next_minimize(hwnd));
        if !hook_ready {
            log::line("stage", "CBT bypass table full; disabling minimize hook");
            self.cbt_hook.take();
        }
        focus::show(HWND(hwnd as *mut _), SW_MINIMIZE);
    }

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
        let away = self.elsewhere(app, hwnd);
        self.model.focus_beside(app, running, maximized, &away)
    }

    /// Tells the model which on-screen apps really have a maximized window now.
    fn sync_maximized(&mut self) {
        let split = self.model.split_windows();
        let zoomed: Vec<String> = stage_windows()
            .iter()
            .filter(|w| {
                self.parked
                    .iter()
                    .any(|(p, _)| p.hwnd == w.hwnd && p.maximized)
                    || unsafe { IsZoomed(HWND(w.hwnd as *mut _)).as_bool() }
            })
            .map(|w| self.card_of(w, &split))
            .filter(|k| self.model.current.contains(k))
            .collect();
        self.model.set_maximized(&zoomed);
    }

    /// A window was maximized in place: the other shared apps leave the screen.
    pub(super) fn maximize_check(&mut self) {
        if super::paused()
            || !self.active
            || self.model.screen_apps < 2
            || self.model.current.len() < 2
        {
            return;
        }
        let fg = focus::foreground();
        if fg == 0 || !unsafe { IsZoomed(HWND(fg as *mut _)).as_bool() } {
            return;
        }
        let wins = stage_windows();
        let Some(w) = wins.iter().find(|w| w.hwnd == fg) else {
            return;
        };
        let app = self.card_of(w, &self.model.split_windows());
        // Already known as maximized: the switch it caused is done (no feedback loop).
        if app.is_empty()
            || excluded(&app)
            || self.refused.iter().any(|r| r == app_of(&app))
            || self.model.maximized.contains(&app)
            || !self.model.current.contains(&app)
        {
            return;
        }
        let running = running_apps(&wins, &self.refused, &self.model.split_windows());
        let ch = self.focus_model(&app, &running, fg);
        self.apply(ch, &wins, 0);
    }

    /// After a minimize Windows may hand the focus to a queued window. Nobody
    /// asked for it: give focus back to what is on screen, change no model.
    pub(super) fn release_parked_foreground(&mut self) {
        if super::paused() {
            return;
        }
        let fg = focus::foreground();
        if fg == 0 || !park::is_parked(fg) {
            return;
        }
        let wins = stage_windows();
        self.give_focus_back(fg, &wins);
    }

    /// A queued window `fg` holds the focus without an intent: keep it in the
    /// queue and give focus to the on-screen app (or the desktop).
    pub(super) fn give_focus_back(&mut self, fg: isize, wins: &[azr_core::dock::items::Win]) {
        if super::paused() {
            return;
        }
        // A slide-in owns the focus until it ends.
        if self.fly.as_ref().is_some_and(|f| f.activate == fg)
            || self.fly_next.as_ref().is_some_and(|f| f.activate == fg)
        {
            return;
        }
        let split = self.model.split_windows();
        let on_screen = self.model.current.iter().rev().find_map(|app| {
            wins.iter()
                .find(|w| {
                    Self::owns(app, w, &split)
                        && !park::is_parked(w.hwnd)
                        && !focus::is_minimized(w.hwnd)
                })
                .map(|w| w.hwnd)
        });
        // As a message of its own: taking the focus back holds the UI thread
        // 10-30 ms, on top of what asked for it. 0 = the desktop.
        unsafe {
            let _ = PostMessageW(
                Some(self.ctl),
                super::WM_GIVE_BACK,
                WPARAM(on_screen.unwrap_or(0) as usize),
                LPARAM(fg),
            );
        }
    }

    /// `WM_GIVE_BACK`: from the queued window `from` to `to` (0 = desktop).
    pub(super) fn on_give_back(to: isize, from: isize) {
        // The user may have picked or folded a window meanwhile: theirs stays.
        if focus::foreground() != from
            || !park::is_parked(from)
            || super::peek_intent().is_some_and(|(hwnd, _)| hwnd == from)
        {
            return;
        }
        if to == 0 {
            park::give_up_foreground(HWND(from as *mut _));
            if focus::foreground() != from {
                with(|s| s.release_echo = Some(Instant::now()));
            }
        } else if !park::is_parked(to) && !focus::is_minimized(to) {
            focus::force_foreground(to);
        }
    }

    /// Queue overflow to the Dock: parked windows are minimized straight from
    /// the parked state with their saved place, so no frame shows on screen and
    /// the Dock restores them where they were.
    pub(super) fn dock_apps(&mut self, apps: &[String], wins: &[azr_core::dock::items::Win]) {
        if apps.is_empty() {
            return;
        }
        let split = self.model.split_windows();
        for w in wins
            .iter()
            .filter(|w| apps.iter().any(|a| Self::owns(a, w, &split)))
        {
            if focus::is_minimized(w.hwnd) {
                continue;
            }
            self.min.own.retain(|(h, _)| *h != w.hwnd);
            self.min.own.push((w.hwnd, Instant::now()));
            match self.parked.iter().position(|(p, _)| p.hwnd == w.hwnd) {
                Some(i) => park::unpark_minimized(&self.parked.remove(i).0),
                None => focus::show(HWND(w.hwnd as *mut _), SW_SHOWMINNOACTIVE),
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
        // A window in full screen covers the strip; nudged, it would be cut off.
        if park::returns_full_screen(&mut q) {
            return q;
        }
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
    fn on_minimize(&mut self, hwnd: isize) -> bool {
        let _span = crate::stall::Span::new("on_minimize");
        if !prefs::get().stage_minimize_to_queue
            || crate::fullscreen::on_selected()
            || super::paused()
            || is_own(hwnd)
        {
            return false;
        }
        let wins = {
            let _s = crate::stall::Span::new("stage_windows");
            stage_windows()
        };
        let Some(w) = wins.iter().find(|w| w.hwnd == hwnd) else {
            return false;
        };
        let app = self.minimize_card(w, &wins);
        if app.is_empty() || excluded(&app) || self.refused.iter().any(|r| r == app_of(&app)) {
            return false;
        }
        let running = running_apps(&wins, &self.refused, &self.model.split_windows());
        self.model.prune(&running);
        self.model
            .set_screen_apps(prefs::get().stage_screen_apps.clamp(1, 3) as usize);
        self.model.overflow_to_dock = prefs::get().stage_overflow_to_dock;
        self.quiet = false;
        // Whatever happens next, this window's own echo events must not re-enter.
        if !self.min.own.iter().any(|(owned, _)| *owned == hwnd) {
            self.min.own.push((hwnd, Instant::now()));
        }
        if let Some(bitmap) = self.min.pre_shots.remove(&hwnd) {
            self.shots.insert(app.clone(), bitmap);
        }
        let before = self.model.clone();
        let away = self.elsewhere(&app, hwnd);
        let ch = self.model.minimize_beside(&app, &away);
        if ch.park.is_empty() {
            // A fast restore/minimize can reach us while this card is already
            // in the queue. Keep the existing card and move the HWND out of
            // Windows' iconic state again so it remains restorable from Stage.
            let already_queued = self
                .model
                .strip
                .iter()
                .any(|group| group.iter().any(|queued| queued == &app));
            if already_queued {
                if !self.min.to_park.iter().any(|(queued, _)| *queued == hwnd) {
                    self.min.to_park.push((hwnd, app));
                }
                unsafe {
                    SetTimer(Some(self.ctl), T_MIN, 1, None);
                }
            }
            return already_queued;
        }
        self.finish_fly();
        let Some(outs) = self.slide_start(hwnd, &app) else {
            self.model = before;
            return false;
        };
        self.min.outs = outs;
        self.apply(ch, &wins, 0);
        // Park right after this message, once the fly is on screen.
        if !self.min.to_park.iter().any(|(queued, _)| *queued == hwnd) {
            self.min.to_park.push((hwnd, app));
        }
        unsafe {
            SetTimer(Some(self.ctl), T_MIN, 1, None);
        }
        true
    }

    /// Parks the windows whose fly started on the previous message. A window
    /// that refuses leaves the queue again (it stays minimized, as before).
    /// The move is cross-process (the app must answer), 10-30 ms for a busy
    /// app, so it runs on the window-ops worker instead of freezing the UI.
    pub(super) fn park_deferred(&mut self) {
        let todo = std::mem::take(&mut self.min.to_park);
        if todo.is_empty() {
            return;
        }
        for (hwnd, app) in todo {
            winops::send(self.ctl.0 as isize, winops::Op::Park(hwnd, app));
        }
    }

    /// Card images captured on the window-ops worker (see `apply`).
    fn take_worker_shots(&mut self, shots: Vec<(String, isize, Option<Bitmap>)>) {
        let mut got = false;
        for (app, hwnd, b) in shots {
            match b {
                Some(b) if !super::blank(&b) => {
                    self.shots.insert(app, b);
                    got = true;
                }
                _ => {
                    self.no_shot.insert(hwnd);
                }
            }
        }
        if got {
            if self.flying() {
                self.shot_rebuild_pending = true;
            } else {
                self.rebuild();
            }
        }
    }

    /// Forget parks that were refused long enough ago (`rules::refusal_active`).
    fn expire_refusals(&mut self) {
        self.refused_at
            .retain(|(_, t)| rules::refusal_active(t.elapsed().as_millis() as u64));
        let keep = &self.refused_at;
        self.refused.retain(|a| keep.iter().any(|(k, _)| k == a));
    }

    fn finish_parks(&mut self, done: Vec<(isize, String, Option<park::Parked>)>) {
        let mut refused = false;
        for (hwnd, app, p) in done {
            match p {
                // Brought back (queue card, Dock) before the worker finished:
                // put it straight back on screen instead of hiding it.
                // A split window card can share its executable key with a
                // sibling that is still on screen. `on_screen` deliberately
                // treats that card as on-screen after it rejoins the app, so
                // an explicit queued-card check must win while this park is
                // completing; otherwise minimizing one Chrome window
                // immediately unparks it because another Chrome window stays
                // visible.
                Some(p)
                    if self.model.on_screen(&app)
                        && !self.model.strip.iter().any(|group| group.contains(&app)) =>
                {
                    let showing = self.fly_show();
                    if incoming_flight(showing, &app) {
                        // A queued app can be clicked before its original park
                        // operation returns. Keep that late result parked until
                        // the fly-in finishes; otherwise its real HWND appears
                        // under the moving cards and sticks out of the flight.
                        self.keep_parked(p, &app);
                    } else {
                        winops::send(self.ctl.0 as isize, winops::Op::Unpark(self.landing(&p)));
                        self.min.own.retain(|(w, _)| *w != hwnd);
                    }
                }
                Some(p) => self.keep_parked(p, &app),
                None if !azr_core::stage::park_refused(
                    park::is_parked(hwnd),
                    self.parked.iter().any(|(p, _)| p.hwnd == hwnd),
                ) => {}
                None => {
                    // Refused (or gone): stop managing the app, as before.
                    log::line("stage", &format!("{app} menolak diparkir; tidak dikelola"));
                    let _ = hwnd;
                    self.model.strip.retain(|g| !g.contains(&app));
                    let app = app_of(&app).to_string();
                    if !self.refused.contains(&app) {
                        self.refused.push(app.clone());
                    }
                    self.refused_at.retain(|(a, _)| *a != app);
                    self.refused_at.push((app.clone(), Instant::now()));
                    refused = true;
                }
            }
        }
        if refused {
            self.rebuild();
        }
    }

    /// Where the fly of a just-minimized window starts (read-only).
    /// `None`: the window is gone.
    fn slide_start(&self, hwnd: isize, app: &str) -> Option<Vec<(String, Rect)>> {
        let (rect, maximized) = park::minimized_rect(hwnd)?;
        if !self.shots.contains_key(app) {
            return Some(vec![]);
        }
        let work = park::work_area_of(rect).unwrap_or(rect);
        let (l, t, r, b) = minimize_slide_start(rect, maximized, work);
        Some(vec![(
            app.to_string(),
            (l as f32, t as f32, (r - l) as f32, (b - t) as f32),
        )])
    }

    /// Finishes a minimize Stage undid early (to picture the window). The
    /// minimize event this raises is Stage's own: recorded so `queue_minimize`
    /// treats it as an echo instead of restoring the window again (a multi-app
    /// burst otherwise restores and re-minimizes forever).
    pub(super) fn minimize_again(&mut self, hwnd: isize) {
        self.min.own.retain(|(w, _)| *w != hwnd);
        self.min.own.push((hwnd, Instant::now()));
        winops::send(self.ctl.0 as isize, winops::Op::MinimizeAgain(hwnd));
    }

    /// Minimize events wait [`MIN_SETTLE_MS`] so a Win+M burst is seen whole.
    fn queue_minimize(&mut self, hwnd: isize, blocked: bool) {
        self.expire_refusals();
        // A fullscreen game's minimize event can arrive while Windows is
        // switching display modes and the fullscreen monitor latch is settling.
        // Never send that game through Stage's minimize-to-queue path.
        if crate::fullscreen::is_game_window(hwnd) || super::paused() {
            if blocked {
                self.complete_minimize(hwnd);
            }
            return;
        }
        self.min.own.retain(|(_, t)| t.elapsed() < OWN_MIN_TTL);
        let handled = self
            .min
            .own
            .iter()
            .find(|&&(w, _)| w == hwnd)
            .map(|(_, t)| t.elapsed().as_millis() as u64);
        let brought_back = brought_back_since(blocked, raised_ms_ago(hwnd), handled);
        if brought_back {
            self.min.own.retain(|(w, _)| *w != hwnd);
        }
        if minimize_is_echo(handled, brought_back) {
            left_minimized(hwnd, "Azr's own minimize");
            if blocked {
                self.complete_minimize(hwnd);
            }
            return;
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
            if blocked {
                self.complete_minimize(hwnd);
            }
            return;
        }
        // Only undo the minimize after confirming Stage can own this window.
        // Windows must keep its normal minimize behavior for excluded windows.
        let wins = stage_windows();
        let Some(w) = wins.iter().find(|w| w.hwnd == hwnd) else {
            left_minimized(hwnd, "not a window of Stage");
            if blocked {
                self.complete_minimize(hwnd);
            }
            return;
        };
        let app = self.minimize_card(w, &wins);
        if app.is_empty()
            || excluded(&app)
            || is_own(hwnd)
            || self.refused.iter().any(|r| r == app_of(&app))
        {
            left_minimized(hwnd, "excluded or refused before");
            if blocked {
                self.complete_minimize(hwnd);
            }
            return;
        }
        if blocked {
            if !self.min.blocked.contains(&hwnd) {
                self.min.blocked.push(hwnd);
            }
        } else if !self.min.restored_early.contains(&hwnd) {
            winops::send(self.ctl.0 as isize, winops::Op::RestoreMinimized(hwnd));
            self.min.restored_early.push(hwnd);
        }
        // Capture before Windows finishes minimizing the window. The worker
        // keeps PrintWindow off the Stage message loop, avoiding a UI hitch.
        if prefs::get().stage_preview_mode != azr_core::settings::StagePreviewMode::None
            && !self.min.capture_pending.contains_key(&hwnd)
        {
            // Filed under the card the window goes to (`<app>#<hwnd>` for a
            // window card), so a picture landing after the park is kept.
            if !self.shot_pending.contains_key(&app) {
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
        if !self.min.pending.iter().any(|(pending, _)| *pending == hwnd) {
            self.min.pending.push((hwnd, Instant::now()));
        }
        unsafe {
            SetTimer(Some(self.ctl), T_MIN, MIN_SETTLE_MS, None);
        }
    }

    fn flush_minimizes(&mut self) {
        // A later minimize must not finish/cut off the fly already in progress.
        // Keep its event queued until T_FLYEND releases the current animation.
        if minimize_must_wait(self.flying(), self.front_pending.is_some()) {
            return;
        }
        let pending = std::mem::take(&mut self.min.pending);
        let Some(&(_, t0)) = pending.first() else {
            return;
        };
        let events: Vec<(isize, u64)> = pending
            .iter()
            .map(|&(w, t)| (w, t.saturating_duration_since(t0).as_millis() as u64))
            .collect();
        // A burst from several windows of one app (common with Chrome profiles)
        // is not Win+M: keep each HWND as its own Stage card. Preserve the
        // existing show-desktop guard for bursts spanning different apps.
        let wins = stage_windows();
        let keys: Vec<String> = events
            .iter()
            .filter_map(|(hwnd, _)| {
                self.min.capture_pending.get(hwnd).cloned().or_else(|| {
                    wins.iter()
                        .find(|w| w.hwnd == *hwnd)
                        .map(|w| key_of(&w.path))
                })
            })
            .collect();
        let same_app_burst = events.len() > 1
            && keys.len() == events.len()
            && keys
                .windows(2)
                .all(|pair| app_of(&pair[0]) == app_of(&pair[1]));
        let selected: Vec<isize> = if same_app_burst {
            events.iter().map(|(hwnd, _)| *hwnd).collect()
        } else {
            minimizes_to_park(&events)
        };
        if events.len() > 1 {
            log::line(
                "stage",
                &format!(
                    "minimize batch={} same_app={} queued={}",
                    events.len(),
                    same_app_burst,
                    selected.len()
                ),
            );
        }
        for &(hwnd, _) in &pending {
            if !selected.contains(&hwnd) {
                self.min.capture_pending.remove(&hwnd);
                self.min.pre_shots.remove(&hwnd);
                if self.min.blocked.contains(&hwnd) {
                    self.min.blocked.retain(|w| *w != hwnd);
                    self.complete_minimize(hwnd);
                } else if self.min.restored_early.contains(&hwnd) {
                    self.minimize_again(hwnd);
                    self.min.restored_early.retain(|w| *w != hwnd);
                }
            }
        }
        for (index, hwnd) in selected.iter().copied().enumerate() {
            if minimize_must_wait(self.flying(), self.front_pending.is_some()) {
                let waiting = selected[index..].iter().copied();
                for hwnd in waiting {
                    if let Some((_, at)) = pending.iter().find(|(pending, _)| *pending == hwnd) {
                        if !self.min.pending.iter().any(|(queued, _)| *queued == hwnd) {
                            self.min.pending.push((hwnd, *at));
                        }
                    }
                }
                break;
            }
            let restored = self.min.restored_early.contains(&hwnd);
            let blocked = self.min.blocked.contains(&hwnd);
            let accepted = self.on_minimize(hwnd);
            if !accepted {
                left_minimized(hwnd, "no card for it");
            }
            self.min.restored_early.retain(|w| *w != hwnd);
            self.min.blocked.retain(|w| *w != hwnd);
            if !accepted && blocked {
                self.complete_minimize(hwnd);
            } else if !accepted && restored {
                // If Stage rejected the window or could not create a queue
                // card, finish the minimize the user originally requested.
                self.minimize_again(hwnd);
            }
        }
    }

    /// Records a window parked by [`Self::park_deferred`].
    fn keep_parked(&mut self, p: park::Parked, app: &str) {
        let hwnd = p.hwnd;
        // A queued window can be parked again after Windows briefly minimizes
        // it. Preserve the original restore rectangle instead of adding a
        // second entry for the same HWND.
        if self.parked.iter().any(|(old, _)| old.hwnd == hwnd) {
            return;
        }
        rules::queued_anew(&mut self.repark_tried, hwnd);
        self.parked.push((p, app.to_string()));
        if prefs::get().stage_preview_mode != azr_core::settings::StagePreviewMode::None
            && !self.shots.contains_key(app)
            && !self.shot_pending.contains_key(app)
        {
            if self.shot_worker.is_none() {
                self.shot_worker = ShotWorker::start(self.ctl.0 as isize);
            }
            if let Some(worker) = &self.shot_worker {
                if worker.requests.try_send((app.to_string(), hwnd)).is_ok() {
                    self.shot_pending.insert(app.to_string(), hwnd);
                }
            }
        }
    }
}

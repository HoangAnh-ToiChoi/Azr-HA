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

    fn take_from_strip(&mut self, app: &str) -> Option<Group> {
        let i = self.strip.iter().position(|g| g.iter().any(|a| a == app))?;
        Some(self.strip.remove(i))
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
        if self.screen_apps > 1 {
            self.focus_shared(app, maximized, &mut ch);
        } else if !self.current.iter().any(|a| a == app) {
            let incoming = self
                .take_from_strip(app)
                .unwrap_or_else(|| vec![app.to_string()]);
            let prev = std::mem::replace(&mut self.current, incoming.clone());
            ch.park.extend(prev.iter().cloned());
            ch.show.extend(incoming);
            self.queue_front(prev, &mut ch);
        }
        for a in running {
            if !self.contains(a) && !self.docked.contains(a) && self.strip.len() < self.cap() {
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
            Some(i) if self.screen_apps > 1 => vec![self.current.remove(i)],
            Some(_) => std::mem::take(&mut self.current),
            None => vec![app.to_string()],
        };
        let mut ch = Change {
            park: group.clone(),
            ..Default::default()
        };
        self.queue_front(group, &mut ch);
        ch
    }

    pub fn add_to_stage(&mut self, app: &str) -> Change {
        let mut ch = Change::default();
        if self.current.iter().any(|a| a == app) {
            return ch;
        }
        let grp = self
            .take_from_strip(app)
            .unwrap_or_else(|| vec![app.to_string()]);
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
        self.queue_front(g, &mut ch);
        ch
    }

    pub fn prune(&mut self, running: &[String]) {
        self.current.retain(|a| running.contains(a));
        for g in &mut self.strip {
            g.retain(|a| running.contains(a));
        }
        self.strip.retain(|g| !g.is_empty());
        self.docked.retain(|a| running.contains(a));
        self.maximized.retain(|a| running.contains(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

//! macOS touches of the Dock that the user turns on in Settings: hopping until
//! an app opens, and the red number of waiting notifications.

use super::*;
use azr_core::dock::badge::{label, App, Notice, Read};
use azr_core::dock::bounce::{keeps_hopping, HOP_MS};
use azr_platform::notices;
use std::sync::mpsc::Sender;
use std::sync::Mutex;

pub(super) const TIMER_HOP: usize = 116;
pub(super) const TIMER_BADGE: usize = 117;
pub(super) const WM_NOTICES: u32 = WM_APP + 61;
const BADGE_POLL_MS: u32 = 4000;

static LATEST: Mutex<Option<notices::Waiting>> = Mutex::new(None);

pub(super) struct Extras {
    /// Pinned exe -> the background exe it was last seen running as.
    brains: HashMap<String, String>,
    launching: Vec<(String, Instant)>,
    asker: Option<Sender<notices::Ask>>,
    waiting: Option<notices::Waiting>,
    read: Read,
    since: i64,
    shown: HashMap<String, String>,
    /// Messages wait for an app without a window: it may quit at any time.
    tray: bool,
}

impl Extras {
    pub fn new() -> Self {
        let since = notices::now();
        Self {
            brains: HashMap::new(),
            launching: Vec::new(),
            asker: None,
            waiting: None,
            read: Read::since(since),
            since,
            shown: HashMap::new(),
            tray: false,
        }
    }
}

impl Dock {
    /// The app at `path` was just launched from the Dock.
    pub(super) fn hop_until_open(&mut self, path: &str) {
        let list = &mut self.extras.launching;
        list.retain(|(p, _)| p != path);
        list.push((path.to_owned(), Instant::now()));
        self.hop();
        self.set_region(self.region_full);
    }

    pub(super) fn note_brains(&mut self) {
        for i in &self.items {
            if let Some(pin) = &i.pin_path {
                self.extras.brains.insert(key_of(pin), i.path.clone());
            }
        }
    }

    /// The exe left in the background once the window of `it` is closed
    /// (`com.docker.backend.exe`): force quit must still reach it.
    pub(super) fn brain_of(&self, it: &Item) -> Option<String> {
        self.extras.brains.get(&key_of(it.launch_path())).cloned()
    }

    pub(super) fn is_hopping(&self) -> bool {
        !self.extras.launching.is_empty()
    }

    pub(super) fn hop(&mut self) {
        let items = &self.items;
        self.extras.launching.retain(|(path, since)| {
            let open = items
                .iter()
                .any(|i| i.running() && (same_app(path, &i.path) || i.is_pin(path)));
            keeps_hopping(open, since.elapsed().as_millis())
        });
        if self.extras.launching.is_empty() {
            kill(self.hwnd, TIMER_HOP);
            return self.set_region(self.tracking);
        }
        if !self.fullscreen && self.dragging.is_none() {
            for (path, _) in &self.extras.launching {
                if let Some(v) = self.view_of(path) {
                    let _ = v.hop(&self.comp, self.icon_y, HOP_MS);
                }
            }
        }
        timer(self.hwnd, TIMER_HOP, HOP_MS + 40);
    }

    fn view_of(&self, path: &str) -> Option<&View> {
        self.views
            .iter()
            .find(|v| matches!(&v.kind, Kind::App { path: p } if p == path))
    }

    /// Starts or stops the badges after a Settings change.
    pub(super) fn sync_badges(&mut self) {
        if !crate::prefs::get().dock_mac {
            kill(self.hwnd, TIMER_BADGE);
            self.extras.asker = None;
            self.extras.waiting = None;
            self.draw_badges(false);
        } else if self.extras.asker.is_none() {
            let hwnd = self.hwnd.0 as isize;
            self.extras.asker = Some(notices::spawn(self.extras.since, move |w| {
                *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(hwnd as *mut _)), WM_NOTICES, WPARAM(0), LPARAM(0));
                }
            }));
            self.ask_notices();
        }
    }

    pub(super) fn ask_notices(&mut self) {
        // An answer that came while the Dock was busy is picked up here.
        self.on_notices();
        let Some(asker) = &self.extras.asker else {
            return kill(self.hwnd, TIMER_BADGE);
        };
        // Nothing is read during a game or a film.
        if !self.fullscreen {
            let windows = self.items.iter().flat_map(|i| i.hwnds.clone()).collect();
            let ask = notices::Ask {
                windows,
                check_running: self.extras.tray,
            };
            if asker.send(ask).is_err() {
                // Windows refused: ask again only when the option is switched on again.
                return kill(self.hwnd, TIMER_BADGE);
            }
        }
        timer(self.hwnd, TIMER_BADGE, BADGE_POLL_MS);
    }

    pub(super) fn on_notices(&mut self) {
        let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner()).take();
        if self.extras.asker.is_some() && latest.is_some() {
            self.extras.waiting = latest;
            self.app_in_front_is_read();
            self.draw_badges(false);
        }
    }

    /// The user went to another app: its number goes away at once.
    pub(super) fn on_front_app(&mut self) {
        if self.extras.asker.is_some() {
            self.app_in_front_is_read();
            self.draw_badges(false);
        }
    }

    fn app_in_front_is_read(&mut self) {
        let front = focus::foreground();
        if let Some(i) = self.items.iter().find(|i| i.hwnds.contains(&front)) {
            self.extras.read.opened(i.launch_path(), notices::now());
        }
    }

    /// `fresh`: the icons were rebuilt, so none of them carries its badge yet.
    pub(super) fn draw_badges(&mut self, fresh: bool) {
        let mut want = HashMap::new();
        let mut tray = false;
        if let Some(w) = &self.extras.waiting {
            let known: &[Notice] = &w.notices;
            for i in &self.items {
                let ids: Vec<String> = i
                    .hwnds
                    .iter()
                    .filter_map(|h| w.ids.get(h).cloned())
                    .collect();
                let app = App {
                    path: i.launch_path(),
                    name: &i.name,
                    has_window: i.running(),
                    ids: &ids,
                };
                tray |= !app.has_window && self.extras.read.arrived(&app, known) > 0;
                if let Some(text) = label(self.extras.read.unread(&app, known, &w.running)) {
                    want.insert(i.launch_path().to_owned(), text);
                }
            }
        }
        self.extras.tray = tray;
        if !fresh && want == self.extras.shown {
            return;
        }
        let zoom = self.m.max_scale;
        for v in self.views.iter_mut() {
            let Kind::App { path } = &v.kind else {
                continue;
            };
            let text = want.get(path).cloned();
            if text != v.badge_text {
                if let Err(e) = v.set_badge(&self.comp, &self.gfx, text.as_deref(), zoom) {
                    log::line("dock", &format!("badge: {e}"));
                }
            }
        }
        self.extras.shown = want;
    }
}

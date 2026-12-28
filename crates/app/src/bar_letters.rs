//! The menu bar's words (app name, menu titles) drawn ahead on a worker.
//! Drawing the ten or so new words of an app while it opens took 20-40 ms on
//! the UI thread, a visible hitch on every first switch to it.
use azr_core::menubar::Prepared;
use azr_platform::icons::Bitmap;
use azr_platform::text::{measure, render, Style};
use azr_platform::wins::enumerate;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const APP_WEIGHT: i32 = 800;
pub const BAR_WEIGHT: i32 = 600;
const WORDS: usize = 96;

type Word = (String, i32, i32);

#[derive(Default)]
struct Drawn {
    words: HashMap<Word, (i32, i32, Bitmap)>,
    windows: Prepared,
}

fn drawn() -> MutexGuard<'static, Option<Drawn>> {
    static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);
    DRAWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the words of this window are drawn; asks the worker the first time.
pub fn ready(hwnd: isize, px: i32) -> bool {
    if hwnd == 0 {
        return true;
    }
    static WORKER: OnceLock<Mutex<Sender<(isize, i32)>>> = OnceLock::new();
    let (known, ask) = {
        let mut all = drawn();
        let all = all.get_or_insert_with(Drawn::default);
        (all.windows.done(hwnd, px), all.windows.ask(hwnd, px))
    };
    if ask {
        let tx = WORKER.get_or_init(|| {
            let (tx, rx) = channel::<(isize, i32)>();
            let _ = std::thread::Builder::new()
                .name("azr-bar-letters".into())
                .spawn(move || {
                    for (hwnd, px) in rx {
                        prepare(hwnd, px);
                    }
                });
            Mutex::new(tx)
        });
        let _ = tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send((hwnd, px));
    }
    known
}

fn prepare(hwnd: isize, px: i32) {
    let mut words: Vec<(String, i32)> = azr_platform::menus::read(hwnd)
        .unwrap_or_default()
        .into_iter()
        .take(20)
        .map(|top| (top.title, BAR_WEIGHT))
        .collect();
    words.extend(app_name(hwnd).map(|name| (name, APP_WEIGHT)));
    for (text, weight) in words {
        draw_ahead(text, px, weight);
    }
    if let Some(d) = drawn().as_mut() {
        d.windows.finish(hwnd, px);
    }
}

/// Draws a word on the calling worker for `letters` to find.
pub fn draw_ahead(text: String, px: i32, weight: i32) {
    let key = (text, px, weight);
    if drawn().as_ref().is_some_and(|d| d.words.contains_key(&key)) {
        return;
    }
    let style = Style { px, weight };
    let (w, h) = measure(&key.0, &style);
    let Some(bmp) = render(&key.0, &style, w + 2, h) else {
        return;
    };
    let mut all = drawn();
    let words = &mut all.get_or_insert_with(Drawn::default).words;
    if words.len() >= WORDS {
        words.clear();
    }
    words.insert(key, (w, h, bmp));
}

/// The name the bar shows for a window's app.
pub fn app_name(hwnd: isize) -> Option<String> {
    enumerate::list(std::process::id())
        .iter()
        .find(|w| w.hwnd == hwnd)
        .map(|w| {
            if w.name.is_empty() {
                azr_core::dock::items::name_from_path(&w.path)
            } else {
                w.name.clone()
            }
        })
        .filter(|name| !name.is_empty())
}

/// Width of a word, without asking Windows when it is drawn already.
pub fn width(text: &str, style: &Style) -> i32 {
    let key = (text.to_string(), style.px, style.weight);
    let known = drawn()
        .as_ref()
        .and_then(|d| d.words.get(&key).map(|word| word.0));
    known.unwrap_or_else(|| measure(text, style).0)
}

/// The word's letters; drawn here and now when the worker has not.
pub fn letters(text: &str, style: &Style) -> Option<Bitmap> {
    let key = (text.to_string(), style.px, style.weight);
    let known = drawn()
        .as_ref()
        .and_then(|d| d.words.get(&key).map(|word| word.2.clone()));
    known.or_else(|| {
        let (w, h) = measure(text, style);
        render(text, style, w + 2, h)
    })
}

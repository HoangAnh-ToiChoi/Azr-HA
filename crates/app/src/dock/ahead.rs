//! What the Dock shows when the mouse rests on an icon (name tag, window
//! titles), drawn on a worker from the moment the mouse gets there: drawing it
//! when the tag opened froze the icons for 30-90 ms under a moving mouse.
use crate::bar_letters;
use azr_platform::icons::Bitmap;
use azr_platform::text::{render, Style};
use azr_platform::wins::{focus, names};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Text, font size, weight, and the box it is drawn in.
type Title = (String, i32, i32, i32, i32);
const TITLES: usize = 32;

pub enum Job {
    /// Name of the app at this path, or the other name when it has none.
    Name(String, String, Style),
    Titles(Vec<isize>, Style, (i32, i32)),
}

fn titles() -> MutexGuard<'static, Option<HashMap<Title, Bitmap>>> {
    static DRAWN: Mutex<Option<HashMap<Title, Bitmap>>> = Mutex::new(None);
    DRAWN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn app_label(path: &str, other: &str) -> String {
    let name = names::friendly(path);
    if name.is_empty() {
        other.to_string()
    } else {
        name
    }
}

pub fn ask(job: Job) {
    static WORKER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let _ = std::thread::Builder::new()
            .name("azr-dock-ahead".into())
            .spawn(move || rx.into_iter().for_each(draw));
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
}

fn draw(job: Job) {
    match job {
        Job::Name(path, other, style) => {
            bar_letters::draw_ahead(app_label(&path, &other), style.px, style.weight);
        }
        Job::Titles(windows, style, (w, h)) => {
            for hwnd in windows {
                let key = (focus::title(hwnd), style.px, style.weight, w, h);
                if titles().as_ref().is_some_and(|t| t.contains_key(&key)) {
                    continue;
                }
                let Some(bmp) = render(&key.0, &style, w, h) else {
                    continue;
                };
                let mut all = titles();
                let all = all.get_or_insert_with(HashMap::new);
                if all.len() >= TITLES {
                    all.clear();
                }
                all.insert(key, bmp);
            }
        }
    }
}

/// The title's letters; drawn here and now when the worker has not.
pub fn title(text: &str, style: &Style, w: i32, h: i32) -> Option<Bitmap> {
    let key = (text.to_string(), style.px, style.weight, w, h);
    let known = titles().as_ref().and_then(|t| t.get(&key).cloned());
    known.or_else(|| render(text, style, w, h))
}

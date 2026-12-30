use azr_core::clip_panel::{
    image_budget, thumb_size, IMAGE_HISTORY_BYTES as MAX_IMAGE_BYTES,
    IMAGE_HISTORY_MAX as MAX_IMAGES,
};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
/// Images: thumbnail long side; originals are kept in a bounded disk cache.
const THUMB_MAX: u32 = 320;
const DIB_READ_MAX: usize = 256 * 1024 * 1024;
const DIB_STORE_MAX: usize = 32 * 1024 * 1024;
const IMAGE_STORE_BYTES: u64 = 512 * 1024 * 1024;
const KEEP_SECS: i64 = 8 * 60 * 60; // matches the "last 8 hours" text in the panel
const MAX_ITEMS: usize = 100;
const MAX_CHARS: usize = 4000;
const MAX_CLIPBOARD_BYTES: usize = 400_000;

#[derive(Clone, Debug)]
pub struct Entry {
    pub at: i64,
    pub text: String,
}

/// A copied picture: a BGRA thumbnail for the list plus an optional on-disk original DIB.
#[derive(Clone, Debug)]
pub struct Image {
    pub id: u64,
    pub at: i64,
    pub w: u32,
    pub h: u32,
    pub thumb: Arc<Vec<u8>>,
    original: Option<std::path::PathBuf>,
}

impl Image {
    fn bytes(&self) -> usize {
        self.thumb.len()
    }
}

enum Clip {
    Text(String),
    Image(Image),
}

static HISTORY: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
/// Oldest first.
static IMAGES: Mutex<Vec<Image>> = Mutex::new(Vec::new());
static ENABLED: AtomicBool = AtomicBool::new(false);
static IMAGE_STORE_LOADED: AtomicBool = AtomicBool::new(false);
static HWND_LISTENER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn push(history: &mut Vec<Entry>, text: &str, now: i64) {
    let t = text.trim_end_matches(['\r', '\n', '\0']);
    if t.trim().is_empty() {
        return;
    }
    let t: String = t.chars().take(MAX_CHARS).collect();
    history.retain(|e| e.text != t && now - e.at <= KEEP_SECS);
    history.insert(0, Entry { at: now, text: t });
    history.truncate(MAX_ITEMS);
}

/// Adds `img` (newest last), replacing an identical one and evicting the oldest past the caps.
fn push_image(list: &mut Vec<Image>, img: Image, max_entries: usize, max_total: usize) {
    let mut kept = Vec::with_capacity(list.len());
    for old in list.drain(..) {
        if old.id == img.id || img.at - old.at > KEEP_SECS {
            if old.id != img.id || old.original != img.original {
                remove_image_file(&old);
            }
        } else {
            kept.push(old);
        }
    }
    *list = kept;
    let sizes: Vec<usize> = list.iter().map(Image::bytes).collect();
    let mut gone = image_budget(&sizes, img.bytes(), max_entries, max_total);
    gone.sort_unstable_by(|a, b| b.cmp(a));
    for i in gone {
        remove_image_file(&list[i]);
        list.remove(i);
    }
    list.push(img);
}

fn image_dir() -> std::path::PathBuf {
    if let Some(config) = std::env::var_os("AZR_CONFIG_DIR") {
        return std::path::PathBuf::from(config).join("clipboard-images");
    }
    std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Azr")
        .join("clipboard-images")
}

fn image_path(id: u64) -> std::path::PathBuf {
    image_dir().join(format!("{id:016x}.dib"))
}

/// Keep full-resolution data on disk; only thumbnails count against the RAM budget.
fn store_image(img: &mut Image, dib: &[u8]) {
    if dib.len() > DIB_STORE_MAX {
        return;
    }
    let dir = image_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = image_path(img.id);
    if std::fs::write(&path, dib).is_ok() {
        img.original = Some(path);
    }
}

fn remove_image_file(img: &Image) {
    if let Some(path) = &img.original {
        let _ = std::fs::remove_file(path);
    }
}

/// Remove expired, evicted, or over-budget full-resolution image files.
fn prune_image_files() {
    let Ok(entries) = std::fs::read_dir(image_dir()) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, u64, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()?.to_str()? != "dib" {
                return None;
            }
            let id = u64::from_str_radix(path.file_stem()?.to_str()?, 16).ok()?;
            let meta = e.metadata().ok()?;
            Some((
                meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                id,
                meta.len(),
                path,
            ))
        })
        .collect();
    files.sort_by_key(|(time, _, _, _)| *time);
    let alive: std::collections::HashSet<u64> = IMAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|img| img.id)
        .collect();
    let mut bytes: u64 = files.iter().map(|(_, _, size, _)| *size).sum();
    let mut count = files.len();
    for (_, id, size, path) in files {
        if !alive.contains(&id) || count > MAX_IMAGES || bytes > IMAGE_STORE_BYTES {
            if std::fs::remove_file(path).is_ok() {
                count = count.saturating_sub(1);
                bytes = bytes.saturating_sub(size);
            }
        }
    }
}

fn load_image_store() {
    if IMAGE_STORE_LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(image_dir()) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()?.to_str()? != "dib" {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    files.sort_by_key(|(time, _)| *time);
    let mut restored = Vec::new();
    for (time, path) in files.into_iter().rev().take(MAX_IMAGES).rev() {
        let Ok(dib) = std::fs::read(&path) else {
            continue;
        };
        if dib.len() > DIB_READ_MAX {
            continue;
        }
        let at = time
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        if let Some(mut img) = image_from_dib(&dib, at) {
            img.original = Some(path);
            restored.push(img);
        }
    }
    let now = now_secs();
    restored.retain(|img| now - img.at <= KEEP_SECS);
    let mut images = IMAGES.lock().unwrap_or_else(|e| e.into_inner());
    for img in restored {
        push_image(&mut images, img, MAX_IMAGES, MAX_IMAGE_BYTES);
    }
    drop(images);
    prune_image_files();
}

/// Drops text and pictures older than the keep time (no timer: runs on each clipboard change).
fn prune_expired(now: i64) {
    HISTORY.lock().unwrap().retain(|e| now - e.at <= KEEP_SECS);
    let mut images = IMAGES.lock().unwrap();
    let mut kept = Vec::with_capacity(images.len());
    for img in images.drain(..) {
        if now - img.at > KEEP_SECS {
            remove_image_file(&img);
        } else {
            kept.push(img);
        }
    }
    *images = kept;
}

/// Pictures in history, newest first.
pub fn images() -> Vec<Image> {
    load_image_store();
    let now = now_secs();
    let mut g = IMAGES.lock().unwrap();
    g.retain(|e| now - e.at <= KEEP_SECS);
    g.iter().rev().cloned().collect()
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Thumbnail (BGRA, long side <= `max`) of a packed 24/32-bit DIB; other formats give `None`.
fn dib_thumbnail(dib: &[u8], max: u32) -> Option<(u32, u32, Vec<u8>)> {
    let size = le32(dib, 0)? as usize;
    let (w, h) = (le32(dib, 4)? as i32, le32(dib, 8)? as i32);
    let bpp = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?) as usize;
    let (comp, used) = (le32(dib, 16)?, le32(dib, 32)? as usize);
    let bitfields = comp == 3;
    if size < 40 || w <= 0 || h == 0 || !matches!(bpp, 24 | 32) || !matches!(comp, 0 | 3) {
        return None;
    }
    let (w, top_down, h) = (w as usize, h < 0, h.unsigned_abs() as usize);
    if w > 32_768 || h > 32_768 || (bitfields && le32(dib, 40)? != 0x00FF_0000) {
        return None;
    }
    let off = size + if bitfields && size == 40 { 12 } else { 0 } + used.min(256) * 4;
    let stride = (w * bpp).div_ceil(32) * 4;
    if off + stride.checked_mul(h)? > dib.len() {
        return None;
    }
    let (tw, th) = thumb_size(w as u32, h as u32, max);
    let (tw, th) = (tw as usize, th as usize);
    let mut out = vec![255u8; tw * th * 4];
    for ty in 0..th {
        for tx in 0..tw {
            let mut acc = [0u32; 3];
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                let sy = ((ty * 4 + fy) * h) / (4 * th);
                let sx = ((tx * 4 + fx) * w) / (4 * tw);
                let row = if top_down { sy } else { h - 1 - sy };
                let p = off + row * stride + sx * bpp / 8;
                for c in 0..3 {
                    acc[c] += dib[p + c] as u32;
                }
            }
            let o = (ty * tw + tx) * 4;
            for c in 0..3 {
                out[o + c] = (acc[c] / 4) as u8;
            }
        }
    }
    Some((tw as u32, th as u32, out))
}

/// Packed bottom-up 32-bit DIB from BGRA pixels, for putting a thumbnail back on the clipboard.
fn dib_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Vec<u8> {
    let mut d = Vec::with_capacity(40 + bgra.len());
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(h as i32).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&[0; 24]);
    for row in bgra.chunks_exact(w as usize * 4).rev() {
        d.extend_from_slice(row);
    }
    d
}

fn image_from_dib(dib: &[u8], now: i64) -> Option<Image> {
    let (w, h, thumb) = dib_thumbnail(dib, THUMB_MAX)?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (w, h, &thumb).hash(&mut hasher);
    Some(Image {
        id: hasher.finish(),
        at: now,
        w,
        h,
        thumb: Arc::new(thumb),
        original: None,
    })
}

/// The kept texts, without the ones that are too old.
fn fresh_history() -> std::sync::MutexGuard<'static, Vec<Entry>> {
    let now = now_secs();
    let mut g = HISTORY.lock().unwrap();
    g.retain(|e| now - e.at <= KEEP_SECS);
    g
}

pub fn history() -> Vec<Entry> {
    fresh_history().clone()
}

/// How many texts and pictures are kept.
pub fn stored() -> usize {
    let texts = fresh_history().len();
    texts + IMAGES.lock().unwrap().len()
}

/// Forgets one kept text. What is on the clipboard now stays there.
pub fn forget_text(text: &str) {
    drop_text(&mut HISTORY.lock().unwrap(), text);
}

fn drop_text(history: &mut Vec<Entry>, text: &str) {
    history.retain(|e| e.text != text);
}

/// Forgets one kept picture, its file included.
pub fn forget_image(id: u64) {
    drop_image(&mut IMAGES.lock().unwrap(), id);
}

fn drop_image(images: &mut Vec<Image>, id: u64) {
    if let Some(i) = images.iter().position(|img| img.id == id) {
        remove_image_file(&images.remove(i));
    }
}

pub fn clear() {
    HISTORY.lock().unwrap().clear();
    let mut images = IMAGES.lock().unwrap();
    for img in images.iter() {
        remove_image_file(img);
    }
    images.clear();
    drop(images);
    prune_image_files();
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        clear();
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

fn opted_out(exclude: bool, can_include: Option<&[u8]>) -> bool {
    exclude || can_include.is_some_and(|b| b.len() < 4 || b[..4] == [0; 4])
}

fn decode_text(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() % 2 != 0 || bytes.len() > MAX_CLIPBOARD_BYTES {
        return None;
    }
    let end = bytes.chunks_exact(2).position(|b| b == [0, 0])?;
    let text: Vec<u16> = bytes[..end * 2]
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    Some(String::from_utf16_lossy(&text))
}

unsafe fn read_clip(hwnd: HWND) -> Option<Clip> {
    for _ in 0..6 {
        if OpenClipboard(Some(hwnd)).is_ok() {
            let r = (|| {
                let has = |name| {
                    let f = RegisterClipboardFormatW(name);
                    (f != 0 && IsClipboardFormatAvailable(f).is_ok()).then_some(f)
                };
                let can = has(w!("CanIncludeInClipboardHistory")).map(|f| {
                    let Ok(h) = GetClipboardData(f) else {
                        return Vec::new();
                    };
                    let g = windows::Win32::Foundation::HGLOBAL(h.0);
                    let p = GlobalLock(g) as *const u8;
                    if p.is_null() {
                        return Vec::new();
                    }
                    let v = std::slice::from_raw_parts(p, GlobalSize(g).min(4)).to_vec();
                    let _ = GlobalUnlock(g);
                    v
                });
                if opted_out(
                    has(w!("ExcludeClipboardContentFromMonitorProcessing")).is_some(),
                    can.as_deref(),
                ) {
                    return None;
                }
                if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
                    return read_dib();
                }
                let h = GetClipboardData(CF_UNICODETEXT).ok()?;
                let g = windows::Win32::Foundation::HGLOBAL(h.0);
                let size = GlobalSize(g);
                if size == 0 || size % 2 != 0 || size > MAX_CLIPBOARD_BYTES {
                    return None;
                }
                let p = GlobalLock(g) as *const u8;
                if p.is_null() {
                    return None;
                }
                let result = decode_text(std::slice::from_raw_parts(p, size));
                let _ = GlobalUnlock(g);
                result.map(Clip::Text)
            })();
            let _ = CloseClipboard();
            return r;
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    None
}

#[cfg(test)]
unsafe fn read_text(hwnd: HWND) -> Option<String> {
    match read_clip(hwnd) {
        Some(Clip::Text(t)) => Some(t),
        _ => None,
    }
}

/// Picture on the open clipboard (no text next to it), if it is a plain DIB within limits.
unsafe fn read_dib() -> Option<Clip> {
    if IsClipboardFormatAvailable(CF_DIB).is_err() {
        return None;
    }
    let g = windows::Win32::Foundation::HGLOBAL(GetClipboardData(CF_DIB).ok()?.0);
    let size = GlobalSize(g);
    if !(40..=DIB_READ_MAX).contains(&size) {
        return None;
    }
    let p = GlobalLock(g) as *const u8;
    if p.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(p, size);
    let img = image_from_dib(bytes, now_secs()).map(|mut img| {
        store_image(&mut img, bytes);
        img
    });
    let _ = GlobalUnlock(g);
    img.map(Clip::Image)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        prune_expired(now_secs());
        if ENABLED.load(Ordering::Relaxed) {
            match read_clip(hwnd) {
                Some(Clip::Text(t)) => push(&mut HISTORY.lock().unwrap(), &t, now_secs()),
                Some(Clip::Image(i)) => {
                    {
                        let mut images = IMAGES.lock().unwrap();
                        push_image(&mut images, i, MAX_IMAGES, MAX_IMAGE_BYTES);
                    }
                    prune_image_files();
                }
                None => {}
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn init() -> windows_core::Result<()> {
    load_image_store();
    unsafe {
        let hi = GetModuleHandleW(None)?.into();
        let class = w!("AzrClipboard");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi,
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Azr-clip"),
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
        AddClipboardFormatListener(hwnd)?;
        HWND_LISTENER.store(hwnd.0 as isize, Ordering::Relaxed);
    }
    Ok(())
}

pub fn shutdown() {
    let h = HWND_LISTENER.swap(0, Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = RemoveClipboardFormatListener(HWND(h as *mut _));
        }
    }
}

/// Whether some window holds the clipboard open right now.
pub fn is_open() -> bool {
    use windows::Win32::System::DataExchange::GetOpenClipboardWindow;
    unsafe { GetOpenClipboardWindow() }.is_ok_and(|h| !h.0.is_null())
}

/// Replaces the clipboard content with `bytes` in `format`.
fn set_clip(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let hwnd = HWND(HWND_LISTENER.load(Ordering::Relaxed) as *mut _);
        for _ in 0..6 {
            if OpenClipboard(Some(hwnd)).is_ok() {
                let ok = (|| {
                    let _ = EmptyClipboard();
                    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
                    let p = GlobalLock(h) as *mut u8;
                    if p.is_null() {
                        let _ = windows::Win32::Foundation::GlobalFree(Some(h));
                        return None;
                    }
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                    let _ = GlobalUnlock(h);
                    if SetClipboardData(format, Some(windows::Win32::Foundation::HANDLE(h.0)))
                        .is_err()
                    {
                        // Windows did not take ownership: free it ourselves.
                        let _ = windows::Win32::Foundation::GlobalFree(Some(h));
                        return None;
                    }
                    Some(())
                })()
                .is_some();
                let _ = CloseClipboard();
                return ok;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        false
    }
}

/// The text now on the clipboard, for pasting into one of Azr's own fields.
pub fn text_to_paste(owner: isize) -> Option<String> {
    unsafe {
        OpenClipboard(Some(HWND(owner as *mut _))).ok()?;
        let text = (|| {
            let g = windows::Win32::Foundation::HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
            let size = GlobalSize(g).min(MAX_CLIPBOARD_BYTES) / 2;
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(p, size);
            let end = units.iter().position(|c| *c == 0).unwrap_or(size);
            let text = String::from_utf16_lossy(&units[..end]);
            let _ = GlobalUnlock(g);
            Some(text)
        })();
        let _ = CloseClipboard();
        text
    }
}

pub fn copy_text(text: &str) -> bool {
    let wide: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    set_clip(CF_UNICODETEXT, &wide)
}

/// Puts the picture with this `id` back on the clipboard (the original, else the thumbnail).
pub fn copy_image(id: u64) -> bool {
    let Some(img) = IMAGES.lock().unwrap().iter().find(|i| i.id == id).cloned() else {
        return false;
    };
    match img
        .original
        .as_ref()
        .and_then(|path| std::fs::read(path).ok())
    {
        Some(original) => set_clip(CF_DIB, &original),
        None => set_clip(CF_DIB, &dib_from_bgra(img.w, img.h, &img.thumb)),
    }
}

#[allow(dead_code)]
fn _unused(_: PCWSTR) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardened_clipboard_decoder_rejects_unterminated_and_odd_buffers() {
        assert_eq!(decode_text(&[65, 0]), None);
        assert_eq!(decode_text(&[65, 0, 0]), None);
        assert_eq!(decode_text(&[]), None);
        assert_eq!(decode_text(&[65, 0, 0, 0, 66, 0]).as_deref(), Some("A"));
        assert_eq!(decode_text(&[0, 0]).as_deref(), Some(""));
        assert_eq!(decode_text(&vec![65; MAX_CLIPBOARD_BYTES + 2]), None);
        let unicode: Vec<u8> = "Xin chào 😀"
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode_text(&unicode).as_deref(), Some("Xin chào 😀"));
    }

    #[test]
    fn penanda_sensitif_diabaikan() {
        assert!(!opted_out(false, None), "tanpa penanda: simpan");
        assert!(opted_out(true, None));
        assert!(
            opted_out(false, Some(&0u32.to_le_bytes())),
            "CanIncludeInClipboardHistory=0"
        );
        assert!(
            !opted_out(false, Some(&1u32.to_le_bytes())),
            "CanIncludeInClipboardHistory=1"
        );
        assert!(
            opted_out(false, Some(&[1, 0])),
            "data rusak dianggap jangan"
        );
        assert!(opted_out(true, Some(&1u32.to_le_bytes())), "Exclude menang");
    }

    unsafe fn put(text: &str, can_include: Option<u32>) {
        assert!(OpenClipboard(None).is_ok());
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let h = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).unwrap();
        std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(h) as *mut u16, wide.len());
        let _ = GlobalUnlock(h);
        SetClipboardData(
            CF_UNICODETEXT,
            Some(windows::Win32::Foundation::HANDLE(h.0)),
        )
        .unwrap();
        if let Some(v) = can_include {
            let h = GlobalAlloc(GMEM_MOVEABLE, 4).unwrap();
            std::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), GlobalLock(h) as *mut u8, 4);
            let _ = GlobalUnlock(h);
            SetClipboardData(
                RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
                Some(windows::Win32::Foundation::HANDLE(h.0)),
            )
            .unwrap();
        }
        let _ = CloseClipboard();
    }

    #[test]
    #[ignore = "menimpa papan klip sistem; jalankan manual: cargo test -p azr-platform clipboard -- --ignored"]
    fn papan_klip_asli_menghormati_can_include() {
        unsafe {
            let lama = read_text(HWND::default());
            put("rahasia-uji", Some(0));
            assert_eq!(read_text(HWND::default()), None);
            put("boleh-uji", Some(1));
            assert_eq!(read_text(HWND::default()).as_deref(), Some("boleh-uji"));
            put(lama.as_deref().unwrap_or(""), None);
        }
    }

    #[test]
    fn deleting_one_copied_text_keeps_the_others_in_order() {
        let mut h = Vec::new();
        for (i, t) in ["a", "ab", "c"].iter().enumerate() {
            push(&mut h, t, 1000 + i as i64);
        }
        drop_text(&mut h, "a");
        let left = |h: &[Entry]| h.iter().map(|e| e.text.clone()).collect::<Vec<_>>();
        assert_eq!(left(&h), ["c", "ab"]);
        drop_text(&mut h, "not there");
        assert_eq!(left(&h), ["c", "ab"]);
        push(&mut h, "a", 1010);
        assert_eq!(left(&h), ["a", "c", "ab"], "copied again, it is back");
    }

    #[test]
    fn deleting_one_picture_removes_only_its_file() {
        let dir = std::env::temp_dir().join(format!("azr-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut list: Vec<Image> = (1..=3u64)
            .map(|id| {
                let file = dir.join(format!("{id}.dib"));
                std::fs::write(&file, [0]).unwrap();
                Image {
                    id,
                    at: 1000,
                    w: 1,
                    h: 1,
                    thumb: Arc::new(vec![0; 4]),
                    original: Some(file),
                }
            })
            .collect();
        drop_image(&mut list, 2);
        drop_image(&mut list, 9);
        assert_eq!(list.iter().map(|i| i.id).collect::<Vec<_>>(), [1, 3]);
        let there = |id: u64| dir.join(format!("{id}.dib")).exists();
        assert!(there(1) && !there(2) && there(3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn push_dedups_trims_old_and_caps() {
        let mut h = Vec::new();
        push(&mut h, "a", 1000);
        push(&mut h, "b\r\n", 1001);
        push(&mut h, "a", 1002);
        assert_eq!(
            h.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        push(&mut h, "   ", 1003);
        assert_eq!(h.len(), 2, "kosong diabaikan");
        push(&mut h, "baru", 1000 + KEEP_SECS + 10);
        assert_eq!(h.len(), 1, "yang lebih tua dari 8 jam dibuang");
        for i in 0..150 {
            push(&mut h, &format!("x{i}"), 5_000_000 + i);
        }
        assert_eq!(h.len(), MAX_ITEMS);
        let long = "z".repeat(10_000);
        push(&mut h, &long, 6_000_000);
        assert_eq!(h[0].text.chars().count(), MAX_CHARS);
    }

    fn dib(w: u32, h: u32, bpp: u16, top_down: bool, px: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let stride = ((w * bpp as u32).div_ceil(32) * 4) as usize;
        let mut d = Vec::new();
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&(w as i32).to_le_bytes());
        let hh = if top_down { -(h as i32) } else { h as i32 };
        d.extend_from_slice(&hh.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&bpp.to_le_bytes());
        d.extend_from_slice(&[0; 24]);
        for r in 0..h {
            let y = if top_down { r } else { h - 1 - r };
            let mut row = vec![0u8; stride];
            for x in 0..w {
                let o = x as usize * bpp as usize / 8;
                row[o..o + 3].copy_from_slice(&px(x, y));
            }
            d.extend_from_slice(&row);
        }
        d
    }

    #[test]
    fn dib_is_downscaled_to_a_small_bgra_thumbnail() {
        let red_top = |_x: u32, y: u32| if y < 500 { [0, 0, 255] } else { [255, 0, 0] };
        for (bpp, td) in [(24, false), (32, false), (24, true)] {
            let d = dib(1000, 1000, bpp, td, red_top);
            let (w, h, t) = dib_thumbnail(&d, 320).unwrap();
            assert_eq!((w, h), (320, 320));
            assert_eq!(t.len(), 320 * 320 * 4);
            assert_eq!(t[..4], [0, 0, 255, 255], "top row is red (BGRA)");
            assert_eq!(
                t[(319 * 320) * 4..][..4],
                [255, 0, 0, 255],
                "bottom row is blue"
            );
        }
        assert!(dib_thumbnail(&[0; 10], 320).is_none());
        assert!(dib_thumbnail(&dib(10, 10, 24, false, |_, _| [0; 3])[..100], 320).is_none());
        let mut bad = dib(4, 4, 24, false, |_, _| [0; 3]);
        bad[14] = 8;
        assert!(
            dib_thumbnail(&bad, 320).is_none(),
            "8-bit palette is skipped"
        );
    }

    #[test]
    fn thumbnail_round_trips_through_a_dib() {
        let src = dib(5, 3, 32, false, |x, y| [x as u8 * 10, y as u8 * 20, 7]);
        let (w, h, t) = dib_thumbnail(&src, 320).unwrap();
        let back = dib_from_bgra(w, h, &t);
        assert_eq!(dib_thumbnail(&back, 320).unwrap(), (w, h, t));
    }

    fn img(id: u64, at: i64, n: usize) -> Image {
        Image {
            id,
            at,
            w: 1,
            h: 1,
            thumb: Arc::new(vec![0; n]),
            original: None,
        }
    }

    #[test]
    fn image_history_is_capped_deduped_and_expires() {
        let mut l = Vec::new();
        for i in 0..20 {
            push_image(&mut l, img(i, 1000 + i as i64, 10), 12, 1_000);
        }
        assert_eq!(l.len(), 12);
        assert_eq!(l[0].id, 8, "oldest were dropped");
        push_image(&mut l, img(15, 1100, 10), 12, 1_000);
        assert_eq!(
            (l.len(), l.last().unwrap().id),
            (12, 15),
            "same image moves up"
        );
        let mut l = vec![img(1, 0, 600), img(2, 1, 300)];
        push_image(&mut l, img(3, 2, 300), 12, 1_000);
        assert_eq!(l.iter().map(|i| i.id).collect::<Vec<_>>(), vec![2, 3]);
        push_image(&mut l, img(4, 2 + KEEP_SECS + 5, 10), 12, 1_000);
        assert_eq!(l.len(), 1, "older than the keep time are dropped");
    }
}

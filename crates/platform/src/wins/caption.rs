//! The minimize, maximize and close buttons of other apps' windows, and the
//! small layered window drawn over them.

use azr_core::window_dots::{from_hit, is_buried, layer, neighbour, Area, Button, Layer};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

/// An app that takes longer than this to answer keeps its own buttons.
const ANSWER_MS: u32 = 60;

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// Asks the app which of its buttons is at a screen point. `Err` when it does
/// not answer: busy, or running as administrator.
pub fn button_at(hwnd: isize, x: i32, y: i32) -> Result<Option<Button>, ()> {
    let mut code = 0usize;
    let at = (y as u16 as u32) << 16 | x as u16 as u32;
    let answered = unsafe {
        SendMessageTimeoutW(
            h(hwnd),
            WM_NCHITTEST,
            WPARAM(0),
            LPARAM(at as i32 as isize),
            SMTO_ABORTIFHUNG,
            ANSWER_MS,
            Some(&mut code),
        )
    };
    if answered.0 == 0 {
        return Err(());
    }
    Ok(from_hit(code as i32))
}

/// Clicks one of the window's own buttons, without waiting for the app.
pub fn press(hwnd: isize, button: Button) {
    let command = match button {
        Button::Minimize => SC_MINIMIZE,
        Button::Maximize if zoomed(hwnd) => SC_RESTORE,
        // Greyed out on a window of fixed size.
        Button::Maximize if !can_grow(hwnd) => return,
        Button::Maximize => SC_MAXIMIZE,
        Button::Close => SC_CLOSE,
    };
    unsafe {
        let _ = PostMessageW(
            Some(h(hwnd)),
            WM_SYSCOMMAND,
            WPARAM(command as usize),
            LPARAM(0),
        );
    }
}

/// A window with Windows' own title bar says so; the others decide themselves.
pub fn can_grow(hwnd: isize) -> bool {
    let style = unsafe { GetWindowLongW(h(hwnd), GWL_STYLE) } as u32;
    style & WS_CAPTION.0 != WS_CAPTION.0 || style & WS_MAXIMIZEBOX.0 != 0
}

/// The process a window belongs to; 0 once the window is gone.
pub fn process(hwnd: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h(hwnd), Some(&mut pid)) };
    pid
}

/// The window a bubble or dialog belongs to; 0 for a window of its own.
pub fn owner(hwnd: isize) -> isize {
    let root = unsafe { GetAncestor(h(hwnd), GA_ROOTOWNER) }.0 as isize;
    if root == hwnd {
        0
    } else {
        root
    }
}

/// The program a window belongs to.
pub fn exe(hwnd: isize) -> Option<String> {
    super::enumerate::exe_path_of_pid(process(hwnd))
}

/// A main window with all three buttons, not a dialog or a popup.
pub fn has_all_buttons(hwnd: isize) -> bool {
    let all = WS_CAPTION.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;
    unsafe { GetWindowLongW(h(hwnd), GWL_STYLE) as u32 & all == all }
}

pub fn zoomed(hwnd: isize) -> bool {
    unsafe { IsZoomed(h(hwnd)).as_bool() }
}

pub fn scale(hwnd: isize) -> f32 {
    unsafe { GetDpiForWindow(h(hwnd)).max(96) as f32 / 96.0 }
}

/// Visible, not minimized, not hidden by Windows on another desktop.
pub fn on_screen(hwnd: isize) -> bool {
    unsafe {
        IsWindowVisible(h(hwnd)).as_bool()
            && !IsIconic(h(hwnd)).as_bool()
            && !super::enumerate::cloaked(hwnd)
    }
}

/// The window as seen, without the invisible border around it.
pub fn frame(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            h(hwnd),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .ok()?;
    }
    (r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
}

/// Where Windows says it draws the window's buttons, on the screen.
pub fn drawn_buttons(hwnd: isize) -> Option<Area> {
    let (mut r, mut window) = (RECT::default(), RECT::default());
    unsafe {
        DwmGetWindowAttribute(
            h(hwnd),
            DWMWA_CAPTION_BUTTON_BOUNDS,
            &mut r as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .ok()?;
        GetWindowRect(h(hwnd), &mut window).ok()?;
    }
    let (x, y) = (window.left, window.top);
    (r.right > r.left).then_some((r.left + x, r.top + y, r.right + x, r.bottom + y))
}

/// A top-down 32-bit picture and the device context it is selected in.
struct Canvas {
    screen: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    len: usize,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                ReleaseDC(None, screen);
                return None;
            };
            let before = SelectObject(dc, bitmap.into());
            Some(Canvas {
                screen,
                dc,
                bitmap,
                before,
                bits: bits as *mut u32,
                len: (w * h) as usize,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            ReleaseDC(None, self.screen);
        }
    }
}

/// Whether the window itself is what one sees at a screen point, not a panel
/// lying over it.
pub fn seen_at(hwnd: isize, x: i32, y: i32) -> bool {
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == h(hwnd) }
}

/// A piece of the screen, row by row from the top, as 0xRRGGBB.
pub fn screen_picture(x: i32, y: i32, w: i32, height: i32) -> Option<Vec<u32>> {
    let mut canvas = Canvas::new(w, height)?;
    unsafe {
        BitBlt(
            canvas.dc,
            0,
            0,
            w,
            height,
            Some(canvas.screen),
            x,
            y,
            SRCCOPY,
        )
        .ok()?
    };
    Some(canvas.pixels().iter().map(|p| p & 0xFF_FFFF).collect())
}

/// Shows premultiplied pixels in the layered window `cover`.
pub fn show_picture(cover: HWND, (x, y, w, height): (i32, i32, i32, i32), picture: &[u32]) {
    let Some(mut canvas) = Canvas::new(w, height) else {
        return;
    };
    if picture.len() != canvas.len {
        return;
    }
    canvas.pixels().copy_from_slice(picture);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    unsafe {
        let _ = UpdateLayeredWindow(
            cover,
            Some(canvas.screen),
            Some(&POINT { x, y }),
            Some(&SIZE { cx: w, cy: height }),
            Some(canvas.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }
}

/// The full-screen window in which Azr moves a picture of a window right now.
fn flight() -> Option<HWND> {
    [w!("AzrStageFly"), w!("AzrFx")].iter().find_map(|class| {
        let mut after = None;
        // Bounded: the window list may change underneath.
        for _ in 0..8 {
            let found = unsafe { FindWindowExW(None, after, *class, None) }.ok()?;
            if unsafe { IsWindowVisible(found) }.as_bool() {
                return Some(found);
            }
            after = Some(found);
        }
        None
    })
}

pub fn flying() -> bool {
    flight().is_some()
}

/// Shows `cover` for a window that is about to come to the front: above it,
/// whatever Windows does with their order, and under the picture still flying.
pub fn place_ahead(cover: HWND, x: i32, y: i32) {
    let put = |after: HWND, flags: SET_WINDOW_POS_FLAGS| unsafe {
        let _ = SetWindowPos(
            cover,
            Some(after),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | flags,
        );
    };
    match flight() {
        Some(picture) => {
            put(HWND_TOPMOST, SWP_HIDEWINDOW);
            put(picture, SWP_SHOWWINDOW);
        }
        None => put(HWND_TOPMOST, SWP_SHOWWINDOW),
    }
}

/// False while a dialog of the window is open: it then has no buttons to tell.
pub fn enabled(hwnd: isize) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h(hwnd)).as_bool() }
}

/// How far the pointer is from the right and the top edge of the window's
/// screen; `None` when it is on another one.
pub fn pointer_from_corner(hwnd: isize) -> Option<(i32, i32)> {
    let mut at = POINT::default();
    let mut screen = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetCursorPos(&mut at).ok()?;
        let monitor = MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST);
        let same = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) == monitor;
        (same && GetMonitorInfoW(monitor, &mut screen).as_bool())
            .then(|| (screen.rcMonitor.right - at.x, at.y - screen.rcMonitor.top))
    }
}

/// The windows over `window`, nearest first. The list can change while it is
/// read, so it ends after a few hundred.
pub fn above(window: HWND) -> impl Iterator<Item = isize> {
    let next = |w: HWND| unsafe { GetWindow(w, GW_HWNDPREV).ok() };
    std::iter::successors(next(window), move |w| next(*w))
        .take(500)
        .map(|w| w.0 as isize)
}

/// Waits until what was just shown or hidden is so on the screen.
pub fn wait_for_screen() {
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
}

/// The nearest visible window above this one.
pub fn seen_above(window: isize) -> Option<isize> {
    neighbour(above(h(window)).map(|w| (w, unsafe { IsWindowVisible(h(w)).as_bool() })))
}

/// All top-level windows, the topmost first.
pub fn from_top() -> impl Iterator<Item = isize> {
    let next = |w: HWND| unsafe { GetWindow(w, GW_HWNDNEXT).ok() };
    std::iter::successors(unsafe { GetTopWindow(None).ok() }, move |w| next(*w))
        .take(500)
        .map(|w| w.0 as isize)
}

/// Always on top of ordinary windows.
pub fn on_top(hwnd: isize) -> bool {
    unsafe { GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Moves `cover` and puts it right above the window it belongs to, so that
/// anything opened later covers both.
pub fn place_above(cover: HWND, target: isize, x: i32, y: i32) {
    unsafe {
        let topmost = |w: HWND| on_top(w.0 as isize);
        let put = |after: Option<HWND>, more: SET_WINDOW_POS_FLAGS| {
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | more;
            let _ = SetWindowPos(cover, after, x, y, 0, 0, flags);
        };
        let above = seen_above(target).map(h);
        let same_layer = topmost(cover) == topmost(h(target));
        // Right above already, and as much on top as the window itself.
        if above == Some(cover) && same_layer {
            return put(None, SWP_NOZORDER);
        }
        let layer = layer(topmost(h(target)), above.map(topmost));
        // Asked for the top by an app that is not in front, Windows stops under
        // the front window; put behind an always-on-top window, an ordinary one
        // stays ordinary. Going through the always-on-top layer avoids both.
        if layer != Layer::Under || !same_layer {
            put(Some(HWND_TOPMOST), SET_WINDOW_POS_FLAGS(0));
        }
        match layer {
            Layer::Under => put(above, SET_WINDOW_POS_FLAGS(0)),
            Layer::TopOfTopmost => {}
            Layer::TopOfNormal => put(Some(HWND_NOTOPMOST), SET_WINDOW_POS_FLAGS(0)),
        }
    }
}

/// `place_above` for the window in front, whose dots must be seen: should
/// Windows not do it, they go over a panel rather than stay under the window.
pub fn keep_above(cover: HWND, target: isize, x: i32, y: i32) {
    place_above(cover, target, x, y);
    if !is_buried(target, above(cover)) {
        return;
    }
    let put = |after: HWND| unsafe {
        let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
        let _ = SetWindowPos(cover, Some(after), 0, 0, 0, 0, flags);
    };
    put(HWND_TOPMOST);
    if !on_top(target) {
        put(HWND_NOTOPMOST);
    }
}

//! Tell the input method (Vietnamese IME etc.) where the caret is. Owned by task J.
//!
//! Custom-drawn text fields have no native caret, so the IME puts its
//! composition box at (0,0). `set_caret` reports the real position.

/// Where the caret sits inside a custom search field, in client pixels:
/// `(x, y_top, height)`.
///
/// `field_x`/`field_w` are the field's left edge and width, `center_y` its
/// vertical centre, `text_w` the pixel width of the typed text.
pub fn caret_rect(
    field_x: f32,
    field_w: f32,
    center_y: f32,
    dpi: f32,
    text_w: f32,
) -> (i32, i32, i32) {
    let left = field_x + 52.0 * dpi; // after the search icon
    let right = field_x + field_w - 70.0 * dpi - 90.0 * dpi; // same clip as the text
    let x = (left + text_w.max(0.0)).min(right.max(left));
    let h = 28.0 * dpi;
    (
        x.round() as i32,
        (center_y - h / 2.0).round() as i32,
        h.round() as i32,
    )
}

#[cfg(windows)]
pub use win::{clear_caret, composition, set_caret};

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::Input::Ime::{
        ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
        ImmSetCompositionWindow, CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_FORCE_POSITION,
        COMPOSITIONFORM, GCS_COMPSTR, GCS_RESULTSTR,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateCaret, DestroyCaret, SetCaretPos};

    /// Report the caret (client pixels) to the IME and keep a hidden system caret there.
    pub fn set_caret(hwnd: HWND, x: i32, y: i32, h: i32) {
        unsafe {
            // Hidden caret (never ShowCaret'd): TSF-based IMEs follow its position.
            let _ = CreateCaret(hwnd, None, 1, h.max(1));
            let _ = SetCaretPos(x, y);
            let himc = ImmGetContext(hwnd);
            if himc.0.is_null() {
                return;
            }
            let comp = COMPOSITIONFORM {
                dwStyle: CFS_FORCE_POSITION,
                ptCurrentPos: POINT { x, y },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &comp);
            let cand = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_CANDIDATEPOS,
                ptCurrentPos: POINT { x, y: y + h },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCandidateWindow(himc, &cand);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }

    /// The IME's in-progress text (`result == false`) or just-committed text
    /// (`result == true`), so the field can draw it inline in its own font.
    pub fn composition(hwnd: HWND, result: bool) -> Option<String> {
        unsafe {
            let himc = ImmGetContext(hwnd);
            if himc.0.is_null() {
                return None;
            }
            let which = if result { GCS_RESULTSTR } else { GCS_COMPSTR };
            let bytes = ImmGetCompositionStringW(himc, which, None, 0);
            let mut out = None;
            if bytes >= 0 {
                // Whole UTF-16 units only, and never pass more room than we allocated.
                let n = bytes as usize / 2;
                let mut buf = vec![0u16; n];
                let got = if n == 0 {
                    0
                } else {
                    ImmGetCompositionStringW(
                        himc,
                        which,
                        Some(buf.as_mut_ptr() as *mut _),
                        (n * 2) as u32,
                    )
                };
                if got >= 0 {
                    let units = (got as usize / 2).min(n);
                    out = Some(String::from_utf16_lossy(&buf[..units]));
                }
            }
            let _ = ImmReleaseContext(hwnd, himc);
            out
        }
    }

    /// Remove the hidden caret (call when the window hides).
    pub fn clear_caret() {
        unsafe {
            let _ = DestroyCaret();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::caret_rect;

    #[test]
    fn caret_starts_after_the_search_icon_when_empty() {
        let (x, _, _) = caret_rect(0.0, 620.0, 27.0, 1.0, 0.0);
        assert_eq!(x, 52);
    }

    #[test]
    fn caret_sits_after_the_typed_text() {
        let (x, y, h) = caret_rect(10.0, 620.0, 27.0, 1.0, 100.0);
        assert_eq!(x, 162);
        assert_eq!((y, h), (13, 28));
    }

    #[test]
    fn caret_is_clamped_inside_the_field() {
        let (x, _, _) = caret_rect(0.0, 620.0, 27.0, 1.0, 5000.0);
        assert_eq!(x, 620 - 70 - 90);
    }

    #[test]
    fn caret_scales_with_dpi() {
        let (x, y, h) = caret_rect(0.0, 1240.0, 54.0, 2.0, 0.0);
        assert_eq!((x, y, h), (104, 26, 56));
    }
}

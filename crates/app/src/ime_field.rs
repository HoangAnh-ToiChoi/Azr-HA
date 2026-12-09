//! Inline IME composition for Azr's custom text fields (settings, widgets,
//! control center). Same behaviour as the Launchpad search box: the IME's own
//! composition window is hidden and the in-progress text is drawn inline in
//! the field by appending it to the field text.

use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_SETCONTEXT,
    WM_IME_STARTCOMPOSITION,
};

const ISC_SHOWUICOMPOSITIONWINDOW: isize = 0x8000_0000;
const GCS_COMPSTR: isize = 0x8;
const GCS_RESULTSTR: isize = 0x800;

/// True for the four IME messages we take over, but only while a text field is focused.
fn takes_over(msg: u32, field_focused: bool) -> bool {
    field_focused
        && matches!(
            msg,
            WM_IME_SETCONTEXT
                | WM_IME_STARTCOMPOSITION
                | WM_IME_COMPOSITION
                | WM_IME_ENDCOMPOSITION
        )
}

#[derive(Default)]
pub struct ImeField {
    /// Field text before the current composition, plus syllables already committed.
    base: Option<String>,
    /// Address of the field `base` belongs to, so it never leaks into another field.
    owner: usize,
}

impl ImeField {
    /// Show `committed` (kept) and `composing` (temporary) after the field text, capped at `max` chars.
    fn apply(&mut self, text: &mut String, committed: &str, composing: &str, max: usize) {
        let id = text as *const String as usize;
        if self.owner != id {
            self.base = None; // composition started in another field: stale
        }
        self.owner = id;
        let base = self.base.get_or_insert_with(|| text.clone());
        base.push_str(committed);
        if let Some((i, _)) = base.char_indices().nth(max) {
            base.truncate(i);
        }
        *text = format!("{base}{composing}");
        if let Some((i, _)) = text.char_indices().nth(max) {
            text.truncate(i);
        }
    }

    /// Composition ended: drop what was never committed.
    fn end(&mut self, text: &mut String) {
        let id = text as *const String as usize;
        if let Some(base) = self.base.take() {
            if self.owner == id {
                *text = base;
            }
        }
    }

    /// Handle one IME message for the focused field (`None` = no field focused).
    /// `Some(result)` means handled: the caller should re-render its field.
    pub fn handle(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        text: Option<&mut String>,
        max: usize,
    ) -> Option<LRESULT> {
        if !takes_over(msg, text.is_some()) {
            self.base = None;
            return None;
        }
        let text = text?;
        Some(match msg {
            WM_IME_SETCONTEXT => unsafe {
                DefWindowProcW(hwnd, msg, wp, LPARAM(lp.0 & !ISC_SHOWUICOMPOSITIONWINDOW))
            },
            WM_IME_COMPOSITION => {
                let committed = azr_platform::ime::composition(hwnd, true)
                    .filter(|_| lp.0 & GCS_RESULTSTR != 0)
                    .unwrap_or_default();
                let composing = azr_platform::ime::composition(hwnd, false)
                    .filter(|_| lp.0 & GCS_COMPSTR != 0)
                    .unwrap_or_default();
                self.apply(text, &committed, &composing, max);
                LRESULT(0)
            }
            WM_IME_ENDCOMPOSITION => {
                self.end(text);
                LRESULT(0)
            }
            _ => LRESULT(0), // WM_IME_STARTCOMPOSITION: swallow, no IME box
        })
    }
}

thread_local! {
    static SHARED: RefCell<ImeField> = RefCell::new(ImeField::default());
}

/// `ImeField::handle` on the one shared composition state (one field has focus at a time).
pub fn handle(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    text: Option<&mut String>,
    max: usize,
) -> Option<LRESULT> {
    SHARED.with(|s| s.borrow_mut().handle(hwnd, msg, wp, lp, text, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composing_text_shows_after_committed_text() {
        let mut f = ImeField::default();
        let mut t = String::from("ab");
        f.apply(&mut t, "", "x", 60);
        assert_eq!(t, "abx");
    }

    #[test]
    fn committed_syllable_is_kept() {
        let mut f = ImeField::default();
        let mut t = String::from("ab");
        f.apply(&mut t, "à", "m", 60);
        assert_eq!(t, "abàm");
        f.end(&mut t);
        assert_eq!(t, "abà");
    }

    #[test]
    fn cancelled_composition_reverts_the_field() {
        let mut f = ImeField::default();
        let mut t = String::from("ab");
        f.apply(&mut t, "", "xyz", 60);
        f.end(&mut t);
        assert_eq!(t, "ab");
    }

    #[test]
    fn composition_never_leaks_into_another_field() {
        let mut f = ImeField::default();
        let mut a = String::from("aa");
        let mut b = String::from("bb");
        f.apply(&mut a, "", "x", 60);
        f.end(&mut b);
        assert_eq!(b, "bb");
        f.apply(&mut a, "", "y", 60);
        f.apply(&mut b, "", "z", 60);
        assert_eq!(b, "bbz");
        f.end(&mut b);
        assert_eq!(b, "bb");
    }

    #[test]
    fn committed_text_respects_the_cap_after_end() {
        let mut f = ImeField::default();
        let mut t = String::from("abc");
        f.apply(&mut t, "defg", "", 5);
        f.end(&mut t);
        assert_eq!(t, "abcde");
    }

    #[test]
    fn field_text_is_capped() {
        let mut f = ImeField::default();
        let mut t = String::from("ab");
        f.apply(&mut t, "", "ộộộộ", 4);
        assert_eq!(t.chars().count(), 4);
    }

    #[test]
    fn no_focused_field_means_ime_messages_are_not_handled() {
        assert!(!takes_over(WM_IME_COMPOSITION, false));
        assert!(!takes_over(WM_IME_SETCONTEXT, false));
        assert!(takes_over(WM_IME_COMPOSITION, true));
        assert!(!takes_over(0x0100, true));
    }
}

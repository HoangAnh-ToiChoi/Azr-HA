use crate::page_draw::{self, Paint};
use crate::popup::Popup;
use crate::{controlcenter as cc, motion, prefs, services};
use azr_core::symbols::Sym;
use azr_platform::{audio, icons};
use azr_ui::gfx::Gfx;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows_numerics::Vector2;

const WM_SOUND_CLOSE: u32 = WM_APP + 160;
const WM_SOUND_UPDATE: u32 = WM_APP + 161;
const CLOSE_TIMER: usize = 2;
const PAD: f32 = 12.0;
const APP_LIST_TOP: f32 = 219.0;
const OUTPUT_LIST_TOP: f32 = 110.0;
const APP_ROW: f32 = 62.0;
const OUTPUT_ROW: f32 = 47.0;
const ROW_GAP: f32 = 6.0;
type Rect = (f32, f32, f32, f32);

fn content_height(rows: usize, row_height: f32, status_height: f32) -> f32 {
    status_height
        + if rows == 0 {
            38.0
        } else {
            rows as f32 * row_height - ROW_GAP
        }
}

fn hit(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

fn scroll_offset(current: f32, delta: f32, content: f32, viewport: f32) -> f32 {
    (current + delta).clamp(0.0, (content - viewport).max(0.0))
}

#[derive(Clone, Copy, PartialEq)]
enum VolumeTarget {
    Device,
    App(u32),
}

struct Slider {
    target: VolumeTarget,
    track: Rect,
    fill: SpriteVisual,
    fill_clip: CompositionRoundedRectangleGeometry,
    thumb: Vec<SpriteVisual>,
    label: Option<Label>,
}

/// The percent text beside a slider, redrawn while it is dragged.
struct Label {
    parent: ContainerVisual,
    rect: Rect,
    size: f32,
    sprite: SpriteVisual,
    text: String,
}

enum Action {
    Back,
    Outputs,
    SelectOutput(String),
    Mute(VolumeTarget),
}

struct SoundMenu {
    comp: Compositor,
    gfx: Gfx,
    popup: Popup,
    mixer: Option<audio::Mixer>,
    snapshot: Option<audio::MixerSnapshot>,
    icons: HashMap<String, Option<CompositionDrawingSurface>>,
    actions: Vec<(Rect, Action)>,
    sliders: Vec<Slider>,
    active: Option<usize>,
    list_top: f32,
    scroll: f32,
    scroll_limit: f32,
    show_outputs: bool,
    pending_output: Option<String>,
    master: audio::Volume,
    ink: [u8; 3],
    dim_ink: [u8; 3],
    scale: f32,
    height_limit: i32,
    top: i32,
    closing: bool,
    returning: bool,
}

thread_local! {
    static SOUND: RefCell<Option<SoundMenu>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut SoundMenu) -> R) -> Option<R> {
    SOUND.with(|cell| cell.borrow_mut().as_mut().map(f))
}

fn output_symbol(name: &str) -> Sym {
    match azr_core::controls::output_icon(name) {
        azr_core::controls::OutputIcon::Headphones => Sym::Headphones,
        azr_core::controls::OutputIcon::Speaker => Sym::SpeakerWave,
    }
}

pub fn close(back_to_panel: bool) {
    let result = with(|s| {
        if s.closing || !s.popup.is_visible() {
            return None;
        }
        s.closing = true;
        s.returning = back_to_panel;
        let dragging = s.end_drag();
        let hwnd = s.popup.hwnd;
        azr_platform::input::end_dismiss_for(hwnd.0 as isize, WM_SOUND_CLOSE);
        s.mixer = None;
        services::unlisten(hwnd);
        crate::panel_shadow::fade(hwnd);
        let (center, small, _) = page_draw::motion_of(s.popup.rect.2 as f32, prefs::ui_scale());
        if motion::pop_out(&s.comp, s.popup.root(), center, small, motion::CC_CLOSE_MS).is_ok()
            && unsafe { SetTimer(Some(hwnd), CLOSE_TIMER, motion::CC_CLOSE_MS + 20, None) } != 0
        {
            return Some((None, dragging));
        }
        Some((Some(hwnd), dragging))
    })
    .flatten();
    let Some((immediate, dragging)) = result else {
        return;
    };
    if dragging {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    if let Some(hwnd) = immediate {
        finish_close(hwnd);
    }
}

fn finish_close(hwnd: HWND) {
    services::unlisten(hwnd);
    let back = with(|s| {
        s.popup.hide();
        s.closing = false;
        std::mem::take(&mut s.returning).then_some(s.top)
    })
    .flatten();
    unsafe {
        let _ = KillTimer(Some(hwnd), CLOSE_TIMER);
    }
    if let Some(top) = back {
        cc::toggle(top);
    }
}

pub fn show(comp: &Compositor, work: RECT, top: i32, dpi: f32) -> bool {
    if !SOUND.with(|cell| cell.borrow().is_some()) {
        let Ok(gfx) = Gfx::shared(comp) else {
            return false;
        };
        let Ok(popup) = Popup::new_with(
            comp,
            w!("AzrSoundMixer"),
            Some(proc),
            WINDOW_EX_STYLE(0),
            prefs::glass((10.0, 10.0), 28.0 * dpi, prefs::Role::Themed),
            true,
        ) else {
            return false;
        };
        SOUND.with(|cell| {
            *cell.borrow_mut() = Some(SoundMenu {
                gfx,
                popup,
                comp: comp.clone(),
                mixer: None,
                snapshot: None,
                icons: HashMap::new(),
                actions: Vec::new(),
                sliders: Vec::new(),
                active: None,
                master: audio::latest(),
                ink: [255, 255, 255],
                dim_ink: [201, 208, 219],
                list_top: 0.0,
                scroll: 0.0,
                scroll_limit: 0.0,
                show_outputs: false,
                pending_output: None,
                scale: 1.0,
                height_limit: 1,
                top,
                closing: false,
                returning: false,
            });
        });
    }
    with(|s| {
        let hwnd = s.popup.hwnd;
        unsafe {
            let _ = KillTimer(Some(hwnd), CLOSE_TIMER);
        }
        s.closing = false;
        s.returning = false;
        s.top = top;
        s.show_outputs = false;
        s.pending_output = None;
        s.snapshot = None;
        s.icons.clear();
        s.scroll = 0.0;
        s.master = audio::latest();
        let Some(f) = page_draw::place(&mut s.popup, work, top, dpi, (270.0, 315.0)) else {
            return false;
        };
        (s.scale, s.height_limit, s.ink, s.dim_ink) = (f.scale, f.height_limit, f.ink, f.dim_ink);
        let handle = hwnd.0 as isize;
        services::listen(hwnd);
        s.mixer = Some(audio::spawn_mixer(move || unsafe {
            let _ = PostMessageW(
                Some(HWND(handle as *mut _)),
                WM_SOUND_UPDATE,
                WPARAM(0),
                LPARAM(0),
            );
        }));
        s.render();
        page_draw::reveal(&s.comp, &s.popup, WM_SOUND_CLOSE);
        azr_platform::log::line("sound-mixer", "opened");
        true
    })
    .unwrap_or(false)
}

impl Paint for SoundMenu {
    fn comp(&self) -> &Compositor {
        &self.comp
    }
    fn gfx(&self) -> &Gfx {
        &self.gfx
    }
    fn scale(&self) -> f32 {
        self.scale
    }
    fn ink(&self) -> [u8; 3] {
        self.ink
    }
}

impl SoundMenu {
    fn slider(&mut self, parent: &ContainerVisual, target: VolumeTarget, track: Rect, level: f32) {
        let Some((fill, fill_clip, thumb)) = self.slider_parts(parent, track, level) else {
            return;
        };
        self.sliders.push(Slider {
            target,
            track,
            fill,
            fill_clip,
            thumb,
            label: None,
        });
    }

    /// Ties the percent text just drawn to the slider created last.
    fn attach_label(
        &mut self,
        parent: &ContainerVisual,
        rect: Rect,
        size: f32,
        sprite: Option<SpriteVisual>,
        text: String,
    ) {
        if let (Some(slider), Some(sprite)) = (self.sliders.last_mut(), sprite) {
            slider.label = Some(Label {
                parent: parent.clone(),
                rect,
                size,
                sprite,
                text,
            });
        }
    }

    /// Redraws a slider's percent text when the rounded value changed.
    fn refresh_label(&mut self, index: usize, level: f32) {
        let text = azr_core::controls::percent_label(level);
        let Some(label) = self.sliders[index].label.as_ref() else {
            return;
        };
        if label.text == text {
            return;
        }
        let (parent, rect, size, old) = (
            label.parent.clone(),
            label.rect,
            label.size,
            label.sprite.clone(),
        );
        let Some(sprite) = self.text(&parent, &text, size, 500, self.dim_ink, rect) else {
            return;
        };
        if let Ok(children) = parent.Children() {
            let _ = children.Remove(&old);
        }
        if let Some(label) = self.sliders[index].label.as_mut() {
            label.sprite = sprite;
            label.text = text;
        }
    }

    fn render(&mut self) {
        let s = self.scale;
        let (list_top, row_size, rows) = if self.show_outputs {
            (
                OUTPUT_LIST_TOP,
                OUTPUT_ROW,
                self.snapshot.as_ref().map_or(0, |snap| snap.outputs.len()),
            )
        } else {
            (
                APP_LIST_TOP,
                APP_ROW,
                self.snapshot.as_ref().map_or(0, |snap| snap.sessions.len()),
            )
        };
        let status_size = if self.show_outputs
            && (self.pending_output.is_some()
                || self
                    .snapshot
                    .as_ref()
                    .is_some_and(|snap| snap.switch_failed))
        {
            28.0
        } else {
            0.0
        };
        let body_height = content_height(rows, row_size, status_size) * s;
        let (x, y, width, old_height) = self.popup.rect;
        let height = (((list_top + PAD) * s + body_height).min(460.0 * s).ceil() as i32)
            .clamp(1, self.height_limit);
        if height != old_height {
            let _ = self.popup.set_rect(x, y, width, height);
            azr_platform::input::update_dismiss_for(
                (x, y, x + width, y + height),
                self.popup.hwnd.0 as isize,
                WM_SOUND_CLOSE,
            );
        }
        let root = self.popup.content.clone();
        let Ok(children) = root.Children() else {
            return;
        };
        let _ = children.RemoveAll();
        self.actions.clear();
        self.sliders.clear();
        let w = self.popup.rect.2 as f32;
        let h = self.popup.rect.3 as f32;
        let pad = PAD * s;
        let inner = w - 2.0 * pad;
        let back = (pad, 12.0 * s, 36.0 * s, 36.0 * s);
        self.button(&root, Sym::ChevronLeft, back);
        self.actions.push((back, Action::Back));
        self.text(
            &root,
            prefs::tr("Sound"),
            17.0,
            650,
            self.ink,
            (pad + 48.0 * s, 18.0 * s, inner - 48.0 * s, 27.0 * s),
        );
        let outputs = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.outputs.clone())
            .unwrap_or_default();
        let current = outputs
            .iter()
            .find(|output| output.selected)
            .map(|output| output.name.clone())
            .unwrap_or_else(audio::output_name);
        let output = if current.is_empty() {
            prefs::tr("Default output")
        } else {
            &current
        };
        let card = (pad, 51.0 * s, inner, 50.0 * s);
        let _ = self.shape(&root, card, 17.0 * s, 27, self.ink);
        self.symbol(
            &root,
            output_symbol(&current),
            (pad + 13.0 * s, 65.0 * s, 23.0 * s, 23.0 * s),
        );
        self.text(
            &root,
            prefs::tr("Output device"),
            11.0,
            500,
            self.dim_ink,
            (pad + 46.0 * s, 56.0 * s, inner - 82.0 * s, 18.0 * s),
        );
        self.text(
            &root,
            output,
            13.0,
            600,
            self.ink,
            (pad + 46.0 * s, 74.0 * s, inner - 82.0 * s, 22.0 * s),
        );
        let arrow = if self.show_outputs {
            Sym::ChevronUp
        } else {
            Sym::ChevronDown
        };
        self.symbol(
            &root,
            arrow,
            (w - pad - 29.0 * s, 69.0 * s, 14.0 * s, 14.0 * s),
        );
        self.actions.push((card, Action::Outputs));
        if !self.show_outputs {
            let _ = self.shape(
                &root,
                (pad, 110.0 * s, inner, 70.0 * s),
                17.0 * s,
                17,
                self.ink,
            );
            self.text(
                &root,
                prefs::tr("Device volume"),
                13.0,
                600,
                self.ink,
                (pad + 12.0 * s, 117.0 * s, inner - 82.0 * s, 20.0 * s),
            );
            let level = azr_core::controls::percent_label(self.master.level);
            let level_rect = (w - pad - 50.0 * s, 117.0 * s, 41.0 * s, 20.0 * s);
            let level_sprite = self.text(&root, &level, 12.0, 500, self.dim_ink, level_rect);
            let mute = (pad + 9.0 * s, 139.0 * s, 34.0 * s, 34.0 * s);
            self.button(
                &root,
                if self.master.muted {
                    Sym::SpeakerMute
                } else {
                    Sym::Speaker
                },
                mute,
            );
            self.actions
                .push((mute, Action::Mute(VolumeTarget::Device)));
            self.symbol(
                &root,
                Sym::SpeakerWave,
                (w - pad - 34.0 * s, 146.0 * s, 20.0 * s, 20.0 * s),
            );
            let before = self.sliders.len();
            self.slider(
                &root,
                VolumeTarget::Device,
                (pad + 52.0 * s, 141.0 * s, inner - 94.0 * s, 30.0 * s),
                self.master.level,
            );
            if self.sliders.len() > before {
                self.attach_label(&root, level_rect, 12.0, level_sprite, level);
            }
            self.text(
                &root,
                prefs::tr("Volume mixer"),
                14.0,
                650,
                self.ink,
                (pad + 4.0 * s, 191.0 * s, inner - 4.0 * s, 22.0 * s),
            );
        }
        self.list_top = list_top * s;
        let viewport = h - self.list_top - pad;
        if viewport <= 0.0 {
            return;
        }
        let list = match self.comp.CreateContainerVisual() {
            Ok(v) => v,
            Err(_) => return,
        };
        let _ = list.SetSize(Vector2 { X: w, Y: h });
        let Ok(clip) = self
            .comp
            .CreateInsetClipWithInsets(0.0, self.list_top, 0.0, pad)
        else {
            return;
        };
        let _ = list.SetClip(&clip);
        let _ = children.InsertAtTop(&list);
        let sessions = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.sessions.clone())
            .unwrap_or_default();
        let output_status = if self.pending_output.is_some() {
            Some(prefs::tr("Switching output…"))
        } else if self
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.switch_failed)
        {
            Some(prefs::tr("Could not switch output"))
        } else {
            None
        };
        let row_height = row_size * s;
        let status_height = status_size * s;
        self.scroll_limit = (body_height - viewport).max(0.0);
        self.scroll = scroll_offset(self.scroll, 0.0, body_height, viewport);
        let start = self.list_top - self.scroll;
        if self.show_outputs {
            if let Some(status) = output_status {
                self.text(
                    &list,
                    status,
                    12.0,
                    500,
                    self.dim_ink,
                    (pad + 6.0 * s, start, inner - 12.0 * s, 25.0 * s),
                );
            }
            for (i, output) in outputs.iter().enumerate() {
                let y = start + status_height + i as f32 * row_height;
                if y + row_height <= self.list_top || y >= h - pad {
                    continue;
                }
                let r = (pad, y, inner, 41.0 * s);
                let _ = self.shape(
                    &list,
                    r,
                    14.0 * s,
                    if output.selected { 55 } else { 27 },
                    self.ink,
                );
                self.symbol(
                    &list,
                    output_symbol(&output.name),
                    (pad + 12.0 * s, y + 11.0 * s, 19.0 * s, 19.0 * s),
                );
                self.text(
                    &list,
                    &output.name,
                    13.0,
                    550,
                    self.ink,
                    (pad + 41.0 * s, y + 10.0 * s, inner - 78.0 * s, 24.0 * s),
                );
                if output.selected {
                    self.symbol(
                        &list,
                        Sym::Check,
                        (w - pad - 30.0 * s, y + 12.0 * s, 17.0 * s, 17.0 * s),
                    );
                }
                let first = y.max(self.list_top);
                let last = (y + r.3).min(h - pad);
                if last > first {
                    self.actions.push((
                        (pad, first, inner, last - first),
                        Action::SelectOutput(output.id.clone()),
                    ));
                }
            }
        } else {
            for (i, session) in sessions.iter().enumerate() {
                let y = start + i as f32 * row_height;
                if y + row_height <= self.list_top || y >= h - pad {
                    continue;
                }
                let _ = self.shape(&list, (pad, y, inner, 56.0 * s), 16.0 * s, 17, self.ink);
                let icon = (pad + 8.0 * s, y + 11.0 * s, 34.0 * s, 34.0 * s);
                let _ = self.shape(&list, icon, 11.0 * s, 32, self.ink);
                let surface = session.image.as_ref().and_then(|path| {
                    self.icons
                        .entry(path.clone())
                        .or_insert_with(|| {
                            let bitmap = icons::load(path, 48)?;
                            self.gfx
                                .surface_from_bgra(bitmap.w, bitmap.h, &bitmap.bgra)
                                .ok()
                        })
                        .clone()
                });
                if let Some(surface) = surface {
                    self.image(
                        &list,
                        &surface,
                        (icon.0 + 5.0 * s, icon.1 + 5.0 * s, 24.0 * s, 24.0 * s),
                    );
                } else {
                    self.symbol(
                        &list,
                        Sym::Grid,
                        (icon.0 + 7.0 * s, icon.1 + 7.0 * s, 20.0 * s, 20.0 * s),
                    );
                }
                self.text(
                    &list,
                    &session.name,
                    13.0,
                    600,
                    self.ink,
                    (pad + 52.0 * s, y + 5.0 * s, inner - 114.0 * s, 22.0 * s),
                );
                let volume = azr_core::controls::percent_label(session.level);
                let volume_rect = (w - pad - 51.0 * s, y + 6.0 * s, 42.0 * s, 20.0 * s);
                let volume_sprite = self.text(&list, &volume, 11.0, 500, self.dim_ink, volume_rect);
                let mute = (w - pad - 41.0 * s, y + 23.0 * s, 30.0 * s, 30.0 * s);
                let target = VolumeTarget::App(session.pid);
                self.button(
                    &list,
                    if session.muted {
                        Sym::SpeakerMute
                    } else {
                        Sym::SpeakerWave
                    },
                    mute,
                );
                let first = mute.1.max(self.list_top);
                let last = (mute.1 + mute.3).min(h - pad);
                if last > first {
                    self.actions
                        .push(((mute.0, first, mute.2, last - first), Action::Mute(target)));
                }
                let before = self.sliders.len();
                self.slider(
                    &list,
                    target,
                    (pad + 52.0 * s, y + 23.0 * s, inner - 105.0 * s, 30.0 * s),
                    session.level,
                );
                if self.sliders.len() > before {
                    self.attach_label(&list, volume_rect, 11.0, volume_sprite, volume);
                }
            }
        }
        if rows == 0 {
            let key = if self.snapshot.is_none() {
                "Loading…"
            } else if self.show_outputs {
                "No output devices"
            } else {
                "No apps are playing sound"
            };
            self.text(
                &list,
                prefs::tr(key),
                13.0,
                500,
                self.dim_ink,
                (
                    pad + 8.0 * s,
                    start + status_height + 9.0 * s,
                    inner - 16.0 * s,
                    25.0 * s,
                ),
            );
        }
    }

    fn set_slider(&mut self, index: usize, x: f32) {
        let slider = &self.sliders[index];
        let half = cc::KNOB.0 * self.scale / 2.0;
        let travel = (slider.track.2 - half * 2.0).max(1.0);
        let level = ((x - slider.track.0 - half) / travel).clamp(0.0, 1.0);
        cc::place_slider(
            &slider.fill,
            &slider.fill_clip,
            &slider.thumb,
            slider.track,
            level,
            self.scale,
        );
        match slider.target {
            VolumeTarget::Device => {
                self.master.level = level;
                if level > 0.0 {
                    self.master.muted = false;
                }
                services::set_volume(level);
            }
            VolumeTarget::App(pid) => {
                if let Some(mixer) = &self.mixer {
                    let _ = mixer
                        .commands
                        .send(audio::MixerCmd::SetLevel { pid, level });
                }
                if let Some(session) = self
                    .snapshot
                    .as_mut()
                    .and_then(|snap| snap.sessions.iter_mut().find(|s| s.pid == pid))
                {
                    session.level = level;
                    if level > 0.0 {
                        session.muted = false;
                    }
                }
            }
        }
        self.refresh_label(index, level);
    }

    fn end_drag(&mut self) -> bool {
        if let Some(index) = self.active.take() {
            cc::raindrop(&self.comp, &self.sliders[index].thumb, false);
            return true;
        }
        false
    }

    fn click(&mut self, x: f32, y: f32) -> bool {
        if self.closing {
            return false;
        }
        if let Some((_, action)) = self.actions.iter().find(|(r, _)| hit(*r, x, y)) {
            match action {
                Action::Back if !self.show_outputs => return true,
                Action::Back => {
                    self.show_outputs = false;
                    self.scroll = 0.0;
                }
                Action::Outputs => {
                    self.show_outputs = !self.show_outputs;
                    self.scroll = 0.0;
                }
                Action::SelectOutput(id) => {
                    if self.pending_output.is_some() {
                        return false;
                    }
                    if let Some(mixer) = &self.mixer {
                        if mixer
                            .commands
                            .send(audio::MixerCmd::SetOutput(id.clone()))
                            .is_ok()
                        {
                            self.pending_output = Some(id.clone());
                        }
                    }
                }
                Action::Mute(VolumeTarget::Device) => {
                    services::toggle_mute();
                    self.master.muted = !self.master.muted;
                }
                Action::Mute(VolumeTarget::App(pid)) => {
                    if let Some(session) = self
                        .snapshot
                        .as_mut()
                        .and_then(|snap| snap.sessions.iter_mut().find(|s| s.pid == *pid))
                    {
                        session.muted = !session.muted;
                        if let Some(mixer) = &self.mixer {
                            let _ = mixer.commands.send(audio::MixerCmd::SetMuted {
                                pid: *pid,
                                muted: session.muted,
                            });
                        }
                    }
                }
            }
            self.render();
        } else if let Some(index) = self.sliders.iter().position(|slider| {
            hit(slider.track, x, y)
                && (slider.target == VolumeTarget::Device
                    || (y >= self.list_top && y < self.popup.rect.3 as f32 - PAD * self.scale))
        }) {
            self.active = Some(index);
            cc::raindrop(&self.comp, &self.sliders[index].thumb, true);
            self.set_slider(index, x);
        }
        false
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SOUND_CLOSE | WM_DISPLAYCHANGE => close(false),
        WM_TIMER if wp.0 == CLOSE_TIMER => finish_close(hwnd),
        WM_SOUND_UPDATE => {
            with(|s| {
                if s.active.is_some() {
                    return;
                }
                let Some(snapshot) = s.mixer.as_ref().and_then(|m| m.snapshots.try_iter().last())
                else {
                    return;
                };
                if let Some(id) = &s.pending_output {
                    if snapshot.switch_failed {
                        s.pending_output = None;
                    } else if snapshot
                        .outputs
                        .iter()
                        .any(|output| &output.id == id && output.selected)
                    {
                        s.pending_output = None;
                        s.show_outputs = false;
                        s.scroll = 0.0;
                    }
                }
                let master = audio::latest();
                if s.snapshot.as_ref() != Some(&snapshot) || s.master != master {
                    s.snapshot = Some(snapshot);
                    s.master = master;
                    s.render();
                }
            });
        }
        services::WM_VOLUME => {
            with(|s| {
                let master = audio::latest();
                if s.active.is_none() && !s.closing && s.master != master {
                    s.master = master;
                    s.render();
                }
            });
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
            let back = with(|s| s.click(x, y)).unwrap_or(false);
            if back {
                close(true);
            } else if with(|s| s.active.is_some()).unwrap_or(false) {
                let _ = SetCapture(hwnd);
            }
        }
        WM_MOUSEMOVE => {
            with(|s| {
                if let Some(index) = s.active {
                    s.set_slider(index, lp.0 as i16 as f32);
                }
            });
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            with(|s| {
                if s.end_drag() {
                    s.render();
                }
            });
            if msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL => {
            with(|s| {
                if s.active.is_some() || s.closing {
                    return;
                }
                let delta = (wp.0 >> 16) as i16 as f32 / -120.0 * 56.0 * s.scale;
                let next = (s.scroll + delta).clamp(0.0, s.scroll_limit);
                if next != s.scroll {
                    s.scroll = next;
                    s.render();
                }
            });
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => close(false),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::{content_height, scroll_offset, APP_LIST_TOP, APP_ROW, PAD};

    #[test]
    fn popup_touches_menu_bar_on_primary_and_secondary_displays() {
        use crate::page_draw::panel_top;
        assert_eq!(panel_top(0, 26, 26, 1080), 26);
        assert_eq!(panel_top(-900, 30, -870, 0), -870);
        assert_eq!(panel_top(0, 26, 40, 1080), 40);
        assert_eq!(panel_top(0, 0, 0, 1080), 0);
    }

    #[test]
    fn two_app_rows_fit_without_an_empty_tail() {
        assert_eq!(APP_LIST_TOP + content_height(2, APP_ROW, 0.0) + PAD, 349.0);
        assert_eq!(content_height(0, APP_ROW, 0.0), 38.0);
    }

    #[test]
    fn scroll_is_clamped_to_available_session_rows() {
        assert_eq!(scroll_offset(0.0, 50.0, 500.0, 200.0), 50.0);
        assert_eq!(scroll_offset(250.0, 100.0, 500.0, 200.0), 300.0);
        assert_eq!(scroll_offset(0.0, 100.0, 120.0, 200.0), 0.0);
    }
}

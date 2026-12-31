//! Stage swap choreography wiring (task H): which slides run when, delayed
//! slide animations, and keeping Windows' own window animations off.
//! The timing itself is decided in `azr_core::winrect::swap_schedule`.

use crate::{motion, prefs};
use azr_core::winrect::{
    hold_over_leaving, quick_leave_ms, room_lead_ms, swap_schedule, swap_total_ms, Flight, Leg,
    COVER_HOLD_MS, QUICK_HOLD_MS,
};
use azr_platform::wins::transitions;
use windows::core::{Interface, HSTRING};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionAnimation, CompositionObject, Compositor, KeyFrameAnimation,
};
use windows_numerics::Vector3;

/// Timing of the `n` slides of a swap; the last one is the arriving app when
/// `arriving` (the others are leaving apps).
pub(super) fn flights(n: usize, arriving: bool, quick: bool) -> Vec<Flight> {
    if quick && !arriving {
        let duration_ms = quick_leave_ms(motion::stage_ms(motion::STAGE_SWAP_MS));
        return vec![
            Flight {
                delay_ms: if duration_ms > 0 { QUICK_HOLD_MS } else { 0 },
                duration_ms,
            };
            n
        ];
    }
    let legs: Vec<Leg> = (0..n)
        .map(|i| {
            if arriving && i + 1 == n {
                Leg::In
            } else {
                Leg::Out
            }
        })
        .collect();
    let flights = swap_schedule(
        &legs,
        prefs::get().stage_sequential,
        motion::stage_ms(motion::STAGE_SWAP_MS),
    );
    hold_over_leaving(&legs, flights, COVER_HOLD_MS)
}

/// Time until the whole swap (`n` slides) has landed.
pub(super) fn total_ms(n: usize, arriving: bool, quick: bool) -> u32 {
    swap_total_ms(&flights(n, arriving, quick))
}

/// How long a window growing out of the Dock waits for the leaving app.
pub(super) fn room_lead() -> u32 {
    room_lead_ms(motion::stage_ms(motion::STAGE_SWAP_MS))
}

fn ts(ms: u32) -> TimeSpan {
    TimeSpan {
        Duration: ms as i64 * 10_000,
    }
}

/// Starts a vec3 or scalar slide animation that waits `f.delay_ms` holding its
/// first value, so a later slide sits at its start until its turn.
fn start(
    comp: &Compositor,
    obj: &impl Interface,
    prop: &str,
    f: Flight,
    key: impl FnOnce(&Compositor) -> windows_core::Result<KeyFrameAnimation>,
) -> windows_core::Result<()> {
    let a = key(comp)?;
    a.SetDuration(ts(f.duration_ms))?;
    if f.delay_ms > 0 {
        a.SetDelayTime(ts(f.delay_ms))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    obj.cast::<CompositionObject>()?
        .StartAnimation(&HSTRING::from(prop), &a.cast::<CompositionAnimation>()?)
}

/// Offset, tilt and scale of one sprite, from its start to where it lands.
#[allow(clippy::too_many_arguments)]
pub(super) fn animate(
    comp: &Compositor,
    v: &impl Interface,
    f: Flight,
    off: (Vector3, Vector3),
    tilt: (f32, f32),
    scale: (Vector3, Vector3),
) -> windows_core::Result<()> {
    if f.delay_ms == 0 {
        motion::vec3(comp, v, "Offset", off.0, off.1, f.duration_ms)?;
        motion::scalar(
            comp,
            v,
            "RotationAngleInDegrees",
            tilt.0,
            tilt.1,
            f.duration_ms,
        )?;
        return motion::vec3(comp, v, "Scale", scale.0, scale.1, f.duration_ms);
    }
    let vec = |p: (Vector3, Vector3)| {
        move |c: &Compositor| -> windows_core::Result<KeyFrameAnimation> {
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, p.0)?;
            a.InsertKeyFrameWithEasingFunction(1.0, p.1, &motion::ease(c)?)?;
            a.cast()
        }
    };
    start(comp, v, "Offset", f, vec(off))?;
    start(comp, v, "RotationAngleInDegrees", f, move |c| {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, tilt.0)?;
        a.InsertKeyFrameWithEasingFunction(1.0, tilt.1, &motion::ease(c)?)?;
        a.cast()
    })?;
    start(comp, v, "Scale", f, vec(scale))
}

/// Switches Windows' own animations off for every window Stage manages, so a
/// restored window does not rise from the bottom and a minimized one does not
/// drop to the taskbar on top of Stage's slide. `(hwnd, managed)`: a window no
/// longer managed (excluded app) gets its animations back.
pub(super) fn manage(wins: impl IntoIterator<Item = (isize, bool)>) {
    for (h, managed) in wins {
        if managed {
            transitions::disable(h);
        } else {
            transitions::restore(h);
        }
    }
}

/// Gives every window its Windows animations back (Stage off, shutdown).
pub(super) fn release_all() {
    transitions::restore_all();
}

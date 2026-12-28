//! Asks Windows on a worker whether a game or a presentation owns the screen,
//! see `azr_core::visibility::patience`.
use azr_core::visibility::patience::{patience, Front};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};

/// Fullscreen Direct3D, and fullscreen of any other kind.
type State = (bool, bool);

struct Desk {
    /// What was in front when the question now with Windows was asked.
    pending: Option<Front>,
    answer: Option<(Front, State)>,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    pending: None,
    answer: None,
});
static ASKED: Condvar = Condvar::new();
static ANSWERED: Condvar = Condvar::new();

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(|e| e.into_inner())
}

fn query() -> State {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(s) => (s == QUNS_RUNNING_D3D_FULL_SCREEN, s == QUNS_BUSY),
        Err(_) => (false, false),
    }
}

fn work() {
    loop {
        let front = {
            let d = ASKED
                .wait_while(desk(), |d| d.pending.is_none())
                .unwrap_or_else(|e| e.into_inner());
            d.pending.unwrap_or_default()
        };
        let state = query();
        let mut d = desk();
        d.answer = Some((front, state));
        d.pending = None;
        ANSWERED.notify_all();
    }
}

pub fn read(front: Front) -> State {
    static WORKER: OnceLock<bool> = OnceLock::new();
    let works = *WORKER.get_or_init(|| {
        std::thread::Builder::new()
            .name("azr-shell-state".into())
            .spawn(work)
            .is_ok()
    });
    if !works {
        return query();
    }
    let mut d = desk();
    if d.pending.is_some_and(|asked| asked != front) {
        // Asked about what was in front before: let it finish, ask anew.
        d = ANSWERED
            .wait_while(d, |d| d.pending.is_some())
            .unwrap_or_else(|e| e.into_inner());
    }
    let wait = patience(front, d.answer.map(|(asked, _)| asked));
    if d.pending.is_none() {
        d.pending = Some(front);
        ASKED.notify_one();
    }
    let d = match wait {
        None => ANSWERED
            .wait_while(d, |d| d.pending.is_some())
            .unwrap_or_else(|e| e.into_inner()),
        Some(most) => {
            ANSWERED
                .wait_timeout_while(d, most, |d| d.pending.is_some())
                .unwrap_or_else(|e| e.into_inner())
                .0
        }
    };
    d.answer.map_or((false, false), |(_, state)| state)
}

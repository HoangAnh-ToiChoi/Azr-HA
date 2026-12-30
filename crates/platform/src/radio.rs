use std::sync::mpsc::{channel, Receiver, Sender};
use windows::core::IInspectable;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub ssid: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Wifi,
    Bluetooth,
}

pub enum Cmd {
    Refresh,
    Set(Kind, bool),
    Stop,
}

pub struct Radios {
    pub commands: Sender<Cmd>,
    pub snapshots: Receiver<Snapshot>,
}

/// The worker holds a sender of its own (`watch`), so it has to be told.
impl Drop for Radios {
    fn drop(&mut self) {
        let _ = self.commands.send(Cmd::Stop);
    }
}

/// Reads again whenever Windows or another app switches a radio.
fn watch(radios: &[Radio], commands: &Sender<Cmd>) -> Vec<i64> {
    radios
        .iter()
        .map(|r| {
            let commands = commands.clone();
            r.StateChanged(&TypedEventHandler::<Radio, IInspectable>::new(
                move |_, _| {
                    let _ = commands.send(Cmd::Refresh);
                    Ok(())
                },
            ))
            .unwrap_or(0)
        })
        .collect()
}

fn read_all() -> Vec<Radio> {
    let Some(list) = Radio::GetRadiosAsync().ok().and_then(|o| o.join().ok()) else {
        return vec![];
    };
    (0..list.Size().unwrap_or(0))
        .filter_map(|i| list.GetAt(i).ok())
        .collect()
}

fn snapshot(radios: &[Radio], include_ssid: bool) -> Snapshot {
    let state = |k: RadioKind| {
        radios
            .iter()
            .find(|r| r.Kind().ok() == Some(k))
            .map(|r| r.State().ok() == Some(RadioState::On))
    };
    Snapshot {
        wifi: state(RadioKind::WiFi),
        bluetooth: state(RadioKind::Bluetooth),
        ssid: if include_ssid {
            crate::wifi::ssid()
        } else {
            None
        },
    }
}

pub fn spawn(notify: impl Fn() + Send + 'static) -> Radios {
    spawn_worker(false, notify)
}

pub fn spawn_with_ssid(notify: impl Fn() + Send + 'static) -> Radios {
    spawn_worker(true, notify)
}

fn spawn_worker(include_ssid: bool, notify: impl Fn() + Send + 'static) -> Radios {
    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let (snap_tx, snap_rx) = channel::<Snapshot>();
    let own = cmd_tx.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _ = Radio::RequestAccessAsync().ok().and_then(|o| o.join().ok());
        let watched = read_all();
        let tokens = watch(&watched, &own);
        let _ = snap_tx.send(snapshot(&watched, include_ssid));
        notify();
        while let Ok(cmd) = cmd_rx.recv() {
            if matches!(cmd, Cmd::Stop) {
                break;
            }
            if let Cmd::Set(kind, on) = cmd {
                let want = match kind {
                    Kind::Wifi => RadioKind::WiFi,
                    Kind::Bluetooth => RadioKind::Bluetooth,
                };
                for r in read_all() {
                    if r.Kind().ok() == Some(want) {
                        let st = if on { RadioState::On } else { RadioState::Off };
                        let res = r.SetStateAsync(st).ok().and_then(|o| o.join().ok());
                        crate::log::line("radio", &format!("{kind:?} -> {on}: {res:?}"));
                    }
                }
            }
            let _ = snap_tx.send(snapshot(&read_all(), include_ssid));
            notify();
        }
        for (radio, token) in watched.iter().zip(tokens) {
            let _ = radio.RemoveStateChanged(token);
        }
    });
    Radios {
        commands: cmd_tx,
        snapshots: snap_rx,
    }
}

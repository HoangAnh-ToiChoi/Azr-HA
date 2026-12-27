//! Which screens are connected and how they are used, like Windows' Win+P.
//! Both calls can take a while: never on the UI thread.

use azr_core::projection::{Mode, Screens};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::ERROR_SUCCESS;

type Paths = Vec<DISPLAYCONFIG_PATH_INFO>;

fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<(Paths, DISPLAYCONFIG_TOPOLOGY_ID)> {
    let database = flags == QDC_DATABASE_CURRENT;
    // The screens can change between the two calls: ask again.
    for _ in 0..3 {
        let (mut np, mut nm) = (0u32, 0u32);
        let mut topology = DISPLAYCONFIG_TOPOLOGY_ID::default();
        unsafe {
            if GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) != ERROR_SUCCESS {
                return None;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let result = QueryDisplayConfig(
                flags,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                database.then_some(&mut topology as *mut _),
            );
            if result == ERROR_SUCCESS {
                paths.truncate(np as usize);
                return Some((paths, topology));
            }
        }
    }
    None
}

pub fn screens() -> Screens {
    let mut seen: Vec<(i32, u32, u32)> = query(QDC_ALL_PATHS)
        .map(|(paths, _)| {
            paths
                .iter()
                .map(|p| &p.targetInfo)
                .filter(|t| t.targetAvailable.as_bool())
                .map(|t| (t.adapterId.HighPart, t.adapterId.LowPart, t.id))
                .collect()
        })
        .unwrap_or_default();
    seen.sort_unstable();
    seen.dedup();
    let mode = query(QDC_DATABASE_CURRENT).and_then(|(_, topology)| match topology {
        DISPLAYCONFIG_TOPOLOGY_INTERNAL => Some(Mode::PcOnly),
        DISPLAYCONFIG_TOPOLOGY_CLONE => Some(Mode::Duplicate),
        DISPLAYCONFIG_TOPOLOGY_EXTEND => Some(Mode::Extend),
        DISPLAYCONFIG_TOPOLOGY_EXTERNAL => Some(Mode::SecondOnly),
        _ => None,
    });
    Screens {
        connected: seen.len(),
        mode,
    }
}

/// Switches the screens; `Err` is the Windows error code.
pub fn switch(mode: Mode) -> Result<(), i32> {
    let topology = match mode {
        Mode::PcOnly => SDC_TOPOLOGY_INTERNAL,
        Mode::Duplicate => SDC_TOPOLOGY_CLONE,
        Mode::Extend => SDC_TOPOLOGY_EXTEND,
        Mode::SecondOnly => SDC_TOPOLOGY_EXTERNAL,
    };
    match unsafe { SetDisplayConfig(None, None, SDC_APPLY | topology) } {
        0 => Ok(()),
        code => Err(code),
    }
}

#[cfg(test)]
mod tests {
    /// Reads the real machine and changes nothing: run by hand.
    #[test]
    #[ignore]
    fn windows_reports_at_least_one_connected_screen() {
        let start = std::time::Instant::now();
        let screens = super::screens();
        println!("{screens:?} in {:?}", start.elapsed());
        assert!(screens.connected >= 1);
    }
}

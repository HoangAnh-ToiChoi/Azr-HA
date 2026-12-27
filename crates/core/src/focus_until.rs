//! When Do Not Disturb, turned on for a while, has to end. Wall-clock seconds,
//! so a PC that slept past the end still notices on wake.

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
const EVENING: u64 = 19 * HOUR;
const MORNING: u64 = 7 * HOUR;
/// Longest time between two looks at the clock while an end is set.
const MAX_WAIT_MS: u32 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    Hour,
    Evening,
    Morning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deadline {
    pub until: Until,
    /// Unix seconds.
    pub ends: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// Look again after this many milliseconds.
    Wait(u32),
    TurnOff,
    /// The user already turned it off: nothing left to end.
    Forget,
}

/// `now` is Unix seconds, `day_secs` the local seconds since midnight.
pub fn deadline(until: Until, now: u64, day_secs: u64) -> Deadline {
    // Seconds to the next time the local clock shows `t`.
    let next = |t: u64| match (t + DAY - day_secs % DAY) % DAY {
        0 => DAY,
        s => s,
    };
    let wait = match until {
        Until::Hour => HOUR,
        Until::Evening => next(EVENING),
        Until::Morning => next(MORNING),
    };
    Deadline {
        until,
        ends: now + wait,
    }
}

pub fn tick(d: Deadline, now: u64, on: bool) -> Tick {
    if !on {
        return Tick::Forget;
    }
    match d.ends.saturating_sub(now) {
        0 => Tick::TurnOff,
        left => Tick::Wait((left * 1000).min(MAX_WAIT_MS as u64) as u32),
    }
}

/// Same question right after Windows answered a switch. When it refused, wait
/// before asking again instead of asking in a loop.
pub fn after_answer(d: Deadline, now: u64, on: bool, accepted: bool) -> Tick {
    match tick(d, now, on) {
        Tick::TurnOff if !accepted => Tick::Wait(MAX_WAIT_MS),
        next => next,
    }
}

/// "19:05", the local time at which `d` ends.
pub fn clock(d: Deadline, now: u64, day_secs: u64) -> String {
    let t = (day_secs + d.ends.saturating_sub(now)) % DAY;
    format!("{:02}:{:02}", t / HOUR, t % HOUR / 60)
}

pub fn to_text(d: Option<Deadline>) -> String {
    d.map_or(String::new(), |d| {
        let k = match d.until {
            Until::Hour => "hour",
            Until::Evening => "evening",
            Until::Morning => "morning",
        };
        format!("{k},{}", d.ends)
    })
}

pub fn from_text(s: &str) -> Option<Deadline> {
    let (k, ends) = s.trim().split_once(',')?;
    let until = match k {
        "hour" => Until::Hour,
        "evening" => Until::Evening,
        "morning" => Until::Morning,
        _ => return None,
    };
    Some(Deadline {
        until,
        ends: ends.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_000_000;

    #[test]
    fn one_hour_ends_an_hour_from_now() {
        assert_eq!(
            deadline(Until::Hour, NOW, 23 * HOUR + 1800).ends,
            NOW + HOUR
        );
    }

    #[test]
    fn until_tonight_asked_in_the_afternoon_ends_at_seven() {
        let d = deadline(Until::Evening, NOW, 16 * HOUR);
        assert_eq!(d.ends, NOW + 3 * HOUR);
        assert_eq!(clock(d, NOW, 16 * HOUR), "19:00");
    }

    #[test]
    fn until_tonight_asked_at_night_means_tomorrow_evening() {
        assert_eq!(
            deadline(Until::Evening, NOW, 22 * HOUR).ends,
            NOW + 21 * HOUR
        );
        assert_eq!(deadline(Until::Evening, NOW, EVENING).ends, NOW + DAY);
    }

    #[test]
    fn until_morning_asked_after_midnight_means_this_coming_morning() {
        assert_eq!(deadline(Until::Morning, NOW, 2 * HOUR).ends, NOW + 5 * HOUR);
        assert_eq!(
            deadline(Until::Morning, NOW, 16 * HOUR).ends,
            NOW + 15 * HOUR
        );
    }

    #[test]
    fn do_not_disturb_ends_even_if_the_pc_slept_past_the_time() {
        let d = deadline(Until::Hour, NOW, 0);
        assert_eq!(tick(d, NOW + 9 * HOUR, true), Tick::TurnOff);
        assert_eq!(tick(d, d.ends, true), Tick::TurnOff);
    }

    #[test]
    fn while_waiting_the_clock_is_checked_at_most_once_a_minute() {
        let d = deadline(Until::Hour, NOW, 0);
        assert_eq!(tick(d, NOW, true), Tick::Wait(60_000));
        assert_eq!(tick(d, d.ends - 5, true), Tick::Wait(5_000));
    }

    #[test]
    fn when_windows_refuses_to_end_it_azr_waits_a_minute_before_trying_again() {
        let d = deadline(Until::Hour, NOW, 0);
        assert_eq!(after_answer(d, d.ends, true, false), Tick::Wait(60_000));
        assert_eq!(after_answer(d, d.ends, true, true), Tick::TurnOff);
        assert_eq!(after_answer(d, d.ends, false, false), Tick::Forget);
        assert_eq!(after_answer(d, d.ends - 5, true, false), Tick::Wait(5_000));
    }

    #[test]
    fn turning_it_off_by_hand_cancels_the_end_time() {
        let d = deadline(Until::Hour, NOW, 0);
        assert_eq!(tick(d, NOW + 10, false), Tick::Forget);
        assert_eq!(tick(d, NOW + 9 * HOUR, false), Tick::Forget);
    }

    #[test]
    fn the_end_time_survives_a_restart_and_junk_is_ignored() {
        for until in [Until::Hour, Until::Evening, Until::Morning] {
            let d = deadline(until, NOW, 100);
            assert_eq!(from_text(&to_text(Some(d))), Some(d));
        }
        for junk in ["", "hour", "hour,x", "week,5"] {
            assert_eq!(from_text(junk), None);
        }
        assert_eq!(from_text(&to_text(None)), None);
    }
}

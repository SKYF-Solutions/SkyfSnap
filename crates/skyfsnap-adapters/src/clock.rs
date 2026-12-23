//! Zero-dependency civil calendar clock adapter (Howard Hinnant's algorithm) implementing `ClockPort`.

use std::time::{SystemTime, UNIX_EPOCH};

use skyfsnap_application::ports::capture::{ClockPort, LocalTimestamp};

#[derive(Default)]
pub struct SystemClockAdapter;

impl SystemClockAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ClockPort for SystemClockAdapter {
    fn now_local(&self) -> LocalTimestamp {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        unix_secs_to_utc_timestamp(secs)
    }
}

/// Convert Unix epoch seconds to civil calendar fields without pulling external date crates.
pub fn unix_secs_to_utc_timestamp(unix_secs: i64) -> LocalTimestamp {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400) as u32;

    let hour = (secs_of_day / 3600) as u8;
    let minute = ((secs_of_day % 3600) / 60) as u8;
    let second = (secs_of_day % 60) as u8;

    // Howard Hinnant's `civil_from_days`
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;

    LocalTimestamp {
        year,
        month: m as u8,
        day: d as u8,
        hour,
        minute,
        second,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_unix_timestamps_accurately() {
        // 2026-12-23 00:00:00 UTC = 1798070400? Let's verify 2024-02-29 12:34:56 UTC (leap day)
        // 2024-02-29T12:34:56Z = 1709210096
        let ts = unix_secs_to_utc_timestamp(1_709_210_096);
        assert_eq!(
            ts,
            LocalTimestamp {
                year: 2024,
                month: 2,
                day: 29,
                hour: 12,
                minute: 34,
                second: 56
            }
        );
    }
}

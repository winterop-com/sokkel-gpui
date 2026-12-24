//! How the watch writes bytes, rates, ends of a connection and times.

use gpui::SharedString;
use sokkel_gpui::numbers::to_fixed;
use sokkel_gpui::{Zone, dates};

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// Bytes in decimal units: 950 B, 12.4 KB, 3.1 MB.
pub fn bytes(bytes: f64) -> String {
    let (mut value, mut unit) = (bytes, 0);
    while value.abs() >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && value < 100.0);
    format!("{} {}", to_fixed(value, digits), UNITS[unit])
}

/// Bytes a second: 12.4 KB/s.
pub fn rate(bytes_a_second: f64) -> String {
    format!("{}/s", bytes(bytes_a_second))
}

/// One end of a connection: 203.0.113.10:443, [2001:db8::5]:443.
pub fn endpoint((address, port): &(SharedString, u16)) -> String {
    if address.contains(':') {
        format!("[{address}]:{port}")
    } else {
        format!("{address}:{port}")
    }
}

/// A time of day with its seconds.
pub fn clock(at: i64, zone: &Zone) -> String {
    let second = (at + zone.offset_at(at)).div_euclid(1000).rem_euclid(60);
    format!("{}:{second:02}", dates::clock_time(at, zone))
}

/// A time of day, or the day with it where that is not today.
pub fn moment(at: i64, now: i64, zone: &Zone) -> String {
    let (day, _) = dates::on_clock(at, zone);
    if day == dates::on_clock(now, zone).0 {
        clock(at, zone)
    } else {
        format!("{}, {}", dates::short_day(day, "en-GB"), dates::clock_time(at, zone))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the web's `format.ts` gives.
    #[test]
    fn figures_are_written_as_the_webs_are() {
        let written = [
            0.0, 950.0, 999.4, 1000.0, 6250.0, 99_950.0, 99_960.0, 123_456.0, 3.14e6, 2.5e13,
        ]
        .map(bytes);
        assert_eq!(
            written,
            [
                "0 B", "950 B", "999 B", "1.0 KB", "6.3 KB", "100.0 KB", "100.0 KB", "123 KB", "3.1 MB", "25.0 TB"
            ]
        );
        assert_eq!(rate(12_400.0), "12.4 KB/s");
        assert_eq!(endpoint(&("203.0.113.10".into(), 443)), "203.0.113.10:443");
        assert_eq!(endpoint(&("2001:db8::5".into(), 443)), "[2001:db8::5]:443");
    }

    #[test]
    fn a_time_names_its_day_only_when_it_is_another() {
        let now = 1_794_992_400_000;
        assert_eq!(moment(now - 61_000, now, &Zone::utc()), "08:58:59");
        assert_eq!(moment(now - 10 * 3_600_000, now, &Zone::utc()), "17 Nov, 23:00");
    }
}

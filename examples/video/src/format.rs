//! How the site writes its numbers and ages.

use sokkel_gpui::numbers::{compact_number, locale_number, to_fixed};

/// A count and what it counts: `1 video`, `1,204 videos`.
pub fn plural(count: usize, one: &str) -> String {
    let many = if count == 1 { "" } else { "s" };
    format!("{} {one}{many}", locale_number(count as f64))
}

/// A count written short: `48.2K`.
pub fn short(count: u32) -> String {
    compact_number(f64::from(count))
}

/// How many watched it, written short: `52.4K views`.
pub fn views_of(count: u32) -> String {
    let word = if count == 1 { "view" } else { "views" };
    format!("{} {word}", short(count))
}

/// How long ago something was put up, from the days since: `3 days ago`, `2 months ago`.
pub fn days_ago(days: i64) -> String {
    match days {
        ..1 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        2..14 => format!("{days} days ago"),
        14..60 => format!("{} weeks ago", days / 7),
        60..365 => format!("{} months ago", days / 30),
        365..730 => "1 year ago".to_owned(),
        _ => format!("{} years ago", days / 365),
    }
}

/// A size in bytes, written short: `4.8 MB`.
pub fn bytes_of(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let size = bytes as f64;
    if size < KB {
        format!("{bytes} B")
    } else if size < KB * KB {
        format!("{} kB", to_fixed(size / KB, 0))
    } else {
        format!("{} MB", to_fixed(size / (KB * KB), 1))
    }
}

/// A bitrate, written short: `850 kbps`, `1.6 Mbps`.
pub fn bitrate_of(bits: u32) -> String {
    if bits >= 1_000_000 {
        format!("{} Mbps", to_fixed(f64::from(bits) / 1_000_000.0, 1))
    } else {
        format!("{} kbps", (f64::from(bits) / 1000.0).round())
    }
}

/// A second of a video as a site writes it: `1:05`.
pub fn clock_of(seconds: f64) -> String {
    let whole = seconds.floor() as i64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_go_by_whole_steps() {
        let ages = [0, 1, 2, 13, 14, 59, 60, 364, 365, 729, 730, 3105].map(days_ago);
        let web = [
            "today",
            "yesterday",
            "2 days ago",
            "13 days ago",
            "2 weeks ago",
            "8 weeks ago",
            "2 months ago",
            "12 months ago",
            "1 year ago",
            "1 year ago",
            "2 years ago",
            "8 years ago",
        ];
        assert_eq!(ages, web);
    }

    #[test]
    fn sizes_and_rates_are_short() {
        assert_eq!(
            [0, 1023, 1024, 4_675_000].map(bytes_of),
            ["0 B", "1023 B", "1 kB", "4.5 MB"]
        );
        assert_eq!(
            [220_000, 850_000, 1_600_000].map(bitrate_of),
            ["220 kbps", "850 kbps", "1.6 Mbps"]
        );
        assert_eq!([0.0, 9.9, 65.2].map(clock_of), ["0:00", "0:09", "1:05"]);
    }
}

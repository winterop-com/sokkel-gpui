//! Seconds, in the format of a player.

/// A length: `0:40`, `12:05`, `1:02:09`.
pub fn format_length(seconds: f64) -> String {
    let whole = if seconds.is_finite() {
        seconds.max(0.0) as u64
    } else {
        0
    };
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The time left, `\u{2212}2:44`.
pub fn format_remaining(position: f64, duration: f64) -> String {
    let at = if position.is_finite() { position.max(0.0) } else { 0.0 };
    format!("\u{2212}{}", format_length(duration - at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_show_only_when_there_are_some() {
        assert_eq!(format_length(40.9), "0:40");
        assert_eq!(format_length(725.0), "12:05");
        assert_eq!(format_length(3729.0), "1:02:09");
        assert_eq!(format_length(f64::NAN), "0:00");
    }
}

//! Times, sizes and messages' text as the chat says them.

use sokkel_gpui::Zone;
use sokkel_gpui::dates::clock_time;

/// Now, on the reader's own clock.
#[derive(Clone)]
pub struct Clock {
    pub now: i64,
    pub zone: Zone,
}

impl Clock {
    /// How many days before today `at` falls.
    fn days_ago(&self, at: i64) -> i32 {
        self.zone.day_at(self.now).0 - self.zone.day_at(at).0
    }

    /// `09:42`.
    pub fn time(&self, at: i64) -> String {
        clock_time(at, &self.zone)
    }

    /// `Monday, November 30 at 09:42`, for a time's tooltip.
    pub fn full(&self, at: i64) -> String {
        format!("{} at {}", self.zone.day_at(at).full(), self.time(at))
    }

    /// The day a message was sent, as a conversation heads it: Today, Yesterday, or the date.
    pub fn day(&self, at: i64) -> String {
        match self.days_ago(at) {
            0 => "Today".to_owned(),
            1 => "Yesterday".to_owned(),
            _ => self.zone.day_at(at).full(),
        }
    }

    /// `today at 09:42`, `yesterday at 16:05`, `Nov 27 at 10:00`.
    pub fn when(&self, at: i64) -> String {
        let day = match self.days_ago(at) {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            _ => self.zone.day_at(at).short(),
        };
        format!("{day} at {}", self.time(at))
    }

    /// `09:42` today, `Yesterday`, or `Nov 27`, for a list row.
    pub fn listed(&self, at: i64) -> String {
        match self.days_ago(at) {
            0 => self.time(at),
            1 => "Yesterday".to_owned(),
            _ => self.zone.day_at(at).short(),
        }
    }
}

/// A message's text without its marks, each block of code as `[code]`, cut to `length` characters
/// on one line.
pub fn excerpt(text: &str, length: usize) -> String {
    const FENCE: &str = "```";
    let mut flat = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(FENCE) {
        let Some(end) = rest[start + FENCE.len()..].find(FENCE) else {
            break;
        };
        flat.push_str(&rest[..start]);
        flat.push_str("[code]");
        rest = &rest[start + end + 2 * FENCE.len()..];
    }
    flat.push_str(rest);
    let flat = flat.replace(['*', '_', '`'], "");
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= length {
        return flat;
    }
    let cut: String = flat.chars().take(length - 1).collect();
    format!("{cut}…")
}

/// A file's size as a message says it.
pub fn size_of(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", (bytes + 512) / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// Who is typing, said as a conversation says it.
pub fn typing(names: &[&str]) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(format!("{one} is typing")),
        [some @ .., last] => Some(format!("{} and {last} are typing", some.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    fn clock() -> Clock {
        Clock {
            now: 1_794_992_400_000,
            zone: Zone::fixed("CET", 60),
        }
    }

    #[test]
    fn a_time_is_told_by_how_near_its_day_is() {
        let clock = clock();
        let ago = |minutes: i64| clock.now - minutes * MINUTE;
        let (today, yesterday, before) = (ago(12), ago(24 * 60), ago(72 * 60));
        assert_eq!(
            [today, yesterday, before].map(|at| clock.listed(at)),
            ["09:48", "Yesterday", "Nov 15"]
        );
        assert_eq!(clock.when(today), "today at 09:48");
        assert_eq!(clock.when(yesterday), "yesterday at 10:00");
        assert_eq!(clock.when(before), "Nov 15 at 10:00");
        assert_eq!(clock.day(ago(10 * 60)), "Today", "at the reader's midnight");
        assert_eq!(clock.day(ago(10 * 60 + 1)), "Yesterday");
        assert_eq!(clock.day(before), "Sunday, November 15");
        assert_eq!(clock.full(before), "Sunday, November 15 at 10:00");
    }

    #[test]
    fn a_text_is_cut_to_a_line_without_its_marks() {
        assert_eq!(excerpt("The **api** is `up`\n\nagain", 90), "The api is up again");
        assert_eq!(
            excerpt("See:\n```\nrow 1\n```\nand ```x``` too", 90),
            "See: [code] and [code] too"
        );
        assert_eq!(excerpt("open ``` fence", 90), "open fence");
        assert_eq!(excerpt("blåbær og rømme", 8), "blåbær …");
        assert_eq!(excerpt("åtte tegn", 9), "åtte tegn");
    }

    #[test]
    fn sizes_and_typing_read_as_the_webs() {
        assert_eq!([812, 4096, 1_600_000].map(size_of), ["812 B", "4 KB", "1.5 MB"]);
        assert_eq!(typing(&[]), None);
        assert_eq!(typing(&["grace"]).as_deref(), Some("grace is typing"));
        let three = typing(&["ada", "grace", "linus"]);
        assert_eq!(three.as_deref(), Some("ada, grace and linus are typing"));
    }
}

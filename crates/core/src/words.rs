//! The words the parts say, by their id in sokkel-design's `messages/en.json` (`filterBar.add`):
//! the app's own catalog first, then English. A part never writes its English itself.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui::{App, Global, SharedString};

use crate::Day;

pub(crate) fn english() -> &'static HashMap<String, SharedString> {
    static ENGLISH: OnceLock<HashMap<String, SharedString>> = OnceLock::new();
    ENGLISH.get_or_init(|| read(include_str!("../tokens/messages-en.json")).expect("the English messages are valid"))
}

fn read(json: &str) -> Result<HashMap<String, SharedString>, serde_json::Error> {
    let messages: HashMap<String, String> = serde_json::from_str(json)?;
    Ok(messages.into_iter().map(|(id, text)| (id, text.into())).collect())
}

/// An app's own messages by id, and the locale it writes sums and moments in. Numbers and the days
/// inside a message are written as American English writes them, and a plural knows `=n`, `one` and
/// `other`.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    messages: HashMap<String, SharedString>,
    locale: Option<String>,
}

impl Global for Catalog {}

impl Catalog {
    pub fn new(messages: impl IntoIterator<Item = (impl Into<String>, impl Into<SharedString>)>) -> Self {
        let messages = messages
            .into_iter()
            .map(|(id, text)| (id.into(), text.into()))
            .collect();
        Self { messages, locale: None }
    }

    /// A catalog as sokkel-design's `messages/<locale>.json` writes one.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        Ok(Self {
            messages: read(json)?,
            locale: None,
        })
    }

    /// The locale as BCP 47 writes it, `nb-NO`; `en-US` without one.
    pub fn locale(mut self, tag: impl Into<String>) -> Self {
        self.locale = Some(tag.into());
        self
    }

    /// Makes this the catalog every part reads.
    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }
}

/// The app's locale, `en-US` until a catalog names one.
pub fn locale(cx: &App) -> &str {
    cx.try_global::<Catalog>()
        .and_then(|c| c.locale.as_deref())
        .unwrap_or("en-US")
}

/// The message under `id`, as it stands.
#[track_caller]
pub fn word(cx: &App, id: &str) -> SharedString {
    let own = cx.try_global::<Catalog>().and_then(|c| c.messages.get(id));
    match own.or_else(|| english().get(id)) {
        Some(message) => message.clone(),
        None => panic!("no message `{id}` in sokkel-design's messages/en.json"),
    }
}

/// The English message under `id`, for what has words before an app's catalog is at hand.
#[track_caller]
pub fn english_word(id: &str) -> SharedString {
    match english().get(id) {
        Some(message) => message.clone(),
        None => panic!("no message `{id}` in sokkel-design's messages/en.json"),
    }
}

/// What a message's `{name}` is filled with.
#[derive(Clone, Debug)]
pub enum Arg {
    Text(String),
    Number(f64),
    Day(Day),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&SharedString> for Arg {
    fn from(text: &SharedString) -> Self {
        Self::Text(text.to_string())
    }
}

impl From<SharedString> for Arg {
    fn from(text: SharedString) -> Self {
        Self::Text(text.to_string())
    }
}

impl From<usize> for Arg {
    fn from(count: usize) -> Self {
        Self::Number(count as f64)
    }
}

impl From<f64> for Arg {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<Day> for Arg {
    fn from(day: Day) -> Self {
        Self::Day(day)
    }
}

impl Arg {
    fn write(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(n) => crate::numbers::locale_number(*n),
            Self::Day(day) => day.short(),
        }
    }
}

/// The message under `id` with its arguments filled in: `phrase(cx, "issueCount.errors", &[("count", 2.into())])`.
#[track_caller]
pub fn phrase(cx: &App, id: &str, args: &[(&str, Arg)]) -> SharedString {
    fill(&word(cx, id), args).into()
}

/// Fills a message as ICU writes one: `{name}`, `{count, plural, one {..} other {.. # ..}}`,
/// `{kind, select, a {..} other {..}}`, `{n, number}` and `{day, date, ::MMMd}`.
pub fn fill(message: &str, args: &[(&str, Arg)]) -> String {
    filled(message, args, None)
}

fn filled(message: &str, args: &[(&str, Arg)], count: Option<&str>) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find(['{', '#']) {
        out.push_str(&rest[..at]);
        if rest.as_bytes()[at] == b'#' {
            out.push_str(count.unwrap_or("#"));
            rest = &rest[at + 1..];
            continue;
        }
        let end = closing(rest, at);
        out.push_str(&argument(&rest[at + 1..end], args));
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out + rest
}

fn argument(body: &str, args: &[(&str, Arg)]) -> String {
    let mut parts = body.splitn(3, ',');
    let name = parts.next().unwrap_or("").trim();
    let kind = parts.next().map(str::trim);
    let forms = parts.next().unwrap_or("");
    let Some((_, arg)) = args.iter().find(|(n, _)| *n == name) else {
        return format!("{{{body}}}");
    };
    match (kind, arg) {
        (Some("plural"), Arg::Number(n)) => {
            let exact = form(forms, &format!("={n}"));
            let named = exact
                .or_else(|| form(forms, "one").filter(|_| *n == 1.0))
                .or_else(|| form(forms, "other"));
            filled(named.unwrap_or(""), args, Some(&arg.write()))
        }
        (Some("selectordinal"), Arg::Number(n)) => {
            let named = form(forms, ordinal(*n as u64)).or_else(|| form(forms, "other"));
            filled(named.unwrap_or(""), args, Some(&arg.write()))
        }
        (Some("select"), _) => {
            let picked = form(forms, &arg.write()).or_else(|| form(forms, "other"));
            filled(picked.unwrap_or(""), args, None)
        }
        (Some("number"), Arg::Number(n)) => match forms.trim().trim_start_matches("::") {
            "group-off" => n.to_string(),
            "integer" => crate::numbers::locale_number(n.trunc()),
            "percent" => format!("{}%", crate::numbers::locale_number((n * 100.0).round())),
            "compact-short .#" => crate::numbers::compact_number(*n),
            _ => arg.write(),
        },
        (Some("date"), Arg::Day(day)) => dated(*day, forms.trim().trim_start_matches("::")),
        _ => arg.write(),
    }
}

/// A day with the parts ICU's `skeleton` names, as English writes them: `EEEMMMd` is `Thu, Dec 3`.
fn dated(day: Day, skeleton: &str) -> String {
    let long = |letter: char| skeleton.matches(letter).count();
    let first = |text: &str, letters: usize| text.chars().take(letters).collect::<String>();
    let (year, _, date) = day.ymd();
    let (full, named) = (day.full(), day.long());
    let weekday = full.split(',').next().unwrap_or("");
    let weekday = match long('E') {
        0 => None,
        4 => Some(weekday.to_owned()),
        5 => Some(first(weekday, 1)),
        _ => Some(first(weekday, 3)),
    };
    let month = named.split(' ').next().unwrap_or("");
    let month = match long('M') {
        0 => None,
        4 => Some(month.to_owned()),
        _ => Some(first(month, 3)),
    };
    let date = (long('d') > 0).then(|| date.to_string());
    let comma = if date.is_some() { ", " } else { " " };
    let within = month.into_iter().chain(date).collect::<Vec<_>>().join(" ");
    let year = (long('y') > 0).then(|| year.to_string());
    let of_year = Some(within).filter(|within| !within.is_empty());
    let of_year = of_year.into_iter().chain(year).collect::<Vec<_>>().join(comma);
    let of_year = Some(of_year).filter(|of_year| !of_year.is_empty());
    weekday.into_iter().chain(of_year).collect::<Vec<_>>().join(", ")
}

/// English's ordinal form of a number: the `one` of 1st, 21st and 31st.
fn ordinal(n: u64) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=13) => "other",
        (1, _) => "one",
        (2, _) => "two",
        (3, _) => "few",
        _ => "other",
    }
}

/// The words of the branch named `key` in `one {..} other {..}`.
fn form<'a>(forms: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = forms;
    while let Some(open) = rest.find('{') {
        let close = closing(rest, open);
        if rest[..open].trim() == key {
            return rest.get(open + 1..close);
        }
        rest = rest.get(close + 1..)?;
    }
    None
}

/// Where the brace opened at `start` closes, or the text's end.
fn closing(text: &str, start: usize) -> usize {
    let mut depth = 0;
    for (at, c) in text[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return start + at;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// A phrase given as it stands, each `{name}` by its value.
pub fn say(message: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let named = rest.find('}').and_then(|end| {
            let (_, value) = args.iter().find(|(name, _)| *name == &rest[1..end])?;
            Some((end + 1, *value))
        });
        // a brace that names nothing stands as it is
        let (taken, value) = named.unwrap_or((1, "{"));
        out.push_str(value);
        rest = &rest[taken..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_filled_as_icu_writes_them() {
        let count = "{count, plural, one {# error} other {# errors}} in {form}";
        assert_eq!(
            fill(count, &[("count", 1usize.into()), ("form", "Export".into())]),
            "1 error in Export"
        );
        assert_eq!(
            fill(count, &[("count", 1200usize.into()), ("form", "Export".into())]),
            "1,200 errors in Export"
        );
        let due = "{overdue, select, true {Overdue} other {Due}} {day, date, ::MMMd}";
        let day = Day::from_ymd(2026, 12, 3);
        assert_eq!(
            fill(due, &[("overdue", "true".into()), ("day", day.into())]),
            "Overdue Dec 3"
        );
        assert_eq!(
            fill(due, &[("overdue", "false".into()), ("day", day.into())]),
            "Due Dec 3"
        );
        assert_eq!(fill("Remove {field}", &[]), "Remove {field}");
        let nth = "{day, selectordinal, one {#st} two {#nd} few {#rd} other {#th}}";
        let said = |n: usize| fill(nth, &[("day", n.into())]);
        assert_eq!(
            [1, 2, 3, 4, 11, 22].map(said),
            ["1st", "2nd", "3rd", "4th", "11th", "22nd"]
        );
        assert_eq!(
            fill("{day, date, ::EEEEMMMMdyyyy}", &[("day", day.into())]),
            "Thursday, December 3, 2026"
        );
        assert_eq!(fill("{day, date, ::MMMMyyyy}", &[("day", day.into())]), "December 2026");
        assert_eq!(fill("{day, date, ::MMMdyyyy}", &[("day", day.into())]), "Dec 3, 2026");
    }

    #[test]
    fn a_day_is_written_with_the_parts_a_message_asks_for() {
        let day = Day::from_ymd(2026, 12, 3);
        for (skeleton, said) in [
            ("d", "3"),
            ("EEE", "Thu"),
            ("EEEE", "Thursday"),
            ("EEEEE", "T"),
            ("EEEEMMMMd", "Thursday, December 3"),
            ("EEEEMMMMdyyyy", "Thursday, December 3, 2026"),
            ("EEEMMMd", "Thu, Dec 3"),
            ("MMMd", "Dec 3"),
            ("MMMdyyyy", "Dec 3, 2026"),
            ("MMMMd", "December 3"),
            ("MMMMdyyyy", "December 3, 2026"),
            ("MMMMyyyy", "December 2026"),
        ] {
            assert_eq!(
                fill(&format!("{{day, date, ::{skeleton}}}"), &[("day", day.into())]),
                said
            );
        }
        let moved = fill(
            english()["calendar.changed"].as_ref(),
            &[
                ("allDay", "false".into()),
                ("title", "Low water".into()),
                ("start", day.into()),
                ("end", day.into()),
            ],
        );
        assert!(moved.starts_with("Low water: Thu, Dec 3, "), "{moved}");
    }

    #[test]
    fn a_number_is_written_as_a_message_asks_for_it() {
        let said = |style: &str, n: f64| fill(&format!("{{n, number, ::{style}}}"), &[("n", n.into())]);
        assert_eq!(said("compact-short .#", 52_400.0), "52.4K");
        assert_eq!(said("percent", 0.42), "42%");
        assert_eq!(said("group-off", 2026.0), "2026");
        assert_eq!(said("integer", 1200.4), "1,200");
    }

    #[test]
    fn a_value_is_never_read_as_a_message() {
        let said = say("{id} is a {its} period", &[("id", "{its}"), ("its", "monthly")]);
        assert_eq!(said, "{its} is a monthly period");
        assert_eq!(say("a { b {c} {d}", &[("d", "e")]), "a { b {c} e");
    }

    #[test]
    fn every_english_message_reads() {
        assert!(english().len() > 500, "{}", english().len());
    }
}

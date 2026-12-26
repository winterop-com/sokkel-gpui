//! The words of the parts, by their id in `messages/en.json` of sokkel-design (`filterBar.add`).
//! The catalog of the app is first, then English. The code of a part never contains English text.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui::{App, Global, SharedString};

use crate::tongue::tongue;
use crate::{Day, numbers};

pub(crate) fn english() -> &'static HashMap<String, SharedString> {
    static ENGLISH: OnceLock<HashMap<String, SharedString>> = OnceLock::new();
    ENGLISH.get_or_init(|| read(include_str!("../tokens/messages-en.json")).expect("the English messages are valid"))
}

fn read(json: &str) -> Result<HashMap<String, SharedString>, serde_json::Error> {
    let messages: HashMap<String, String> = serde_json::from_str(json)?;
    Ok(messages.into_iter().map(|(id, text)| (id, text.into())).collect())
}

/// The app's own messages by id, and the locale for its numbers, days, moments, sums and plurals.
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

    /// A catalog from JSON: one object with the message of each id. The file `messages/en.json` of
    /// sokkel-design has this form, and so do the catalogs of sokkel-ui (`messages/nb.json`).
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        Ok(Self {
            messages: read(json)?,
            locale: None,
        })
    }

    /// Sets the locale as a BCP 47 tag, `nb-NO`. The default is `en-US`.
    pub fn locale(mut self, tag: impl Into<String>) -> Self {
        self.locale = Some(tag.into());
        self
    }

    /// Makes this the catalog for every part.
    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }
}

/// The locale of the app. It is `en-US` until a catalog sets one.
pub fn locale(cx: &App) -> &str {
    cx.try_global::<Catalog>()
        .and_then(|c| c.locale.as_deref())
        .unwrap_or("en-US")
}

/// The message with the id `id`, without changes.
#[track_caller]
pub fn word(cx: &App, id: &str) -> SharedString {
    let own = cx.try_global::<Catalog>().and_then(|c| c.messages.get(id));
    match own.or_else(|| english().get(id)) {
        Some(message) => message.clone(),
        None => panic!("no message `{id}` in sokkel-design's messages/en.json"),
    }
}

/// The English message with the id `id`, for code that needs words before the catalog of the app is
/// available.
#[track_caller]
pub fn english_word(id: &str) -> SharedString {
    match english().get(id) {
        Some(message) => message.clone(),
        None => panic!("no message `{id}` in sokkel-design's messages/en.json"),
    }
}

/// The value for a `{name}` in a message.
#[derive(Clone, Debug)]
pub enum Arg {
    Text(String),
    Number(f64),
    Day(Day),
    /// A moment on the wall clock: its day, and the number of minutes since midnight.
    Clock(Day, i64),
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

/// A moment as [`dates::on_clock`](crate::dates::on_clock) reads one.
impl From<(Day, i64)> for Arg {
    fn from((day, minutes): (Day, i64)) -> Self {
        Self::Clock(day, minutes)
    }
}

impl Arg {
    fn write(&self, locale: &str) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(n) => numbers::number_in(*n, locale),
            Self::Day(day) | Self::Clock(day, _) => tongue(locale).day(*day, "MMMd"),
        }
    }
}

/// The message with the id `id`, filled with its arguments:
/// `phrase(cx, "issueCount.errors", &[("count", 2.into())])`.
#[track_caller]
pub fn phrase(cx: &App, id: &str, args: &[(&str, Arg)]) -> SharedString {
    // the English a catalog has no message for is written as English is
    let own = cx.try_global::<Catalog>().is_none_or(|c| c.messages.contains_key(id));
    fill_in(&word(cx, id), args, if own { locale(cx) } else { "en-US" }).into()
}

/// Fills a message in the ICU format: `{name}`, `{count, plural, one {..} other {.. # ..}}`,
/// `{kind, select, a {..} other {..}}`, `{n, number}`, `{day, date, ::MMMd}` and `{at, time, ::HHmm}`. Its numbers,
/// days and plurals are in American English.
pub fn fill(message: &str, args: &[(&str, Arg)]) -> String {
    fill_in(message, args, "en-US")
}

/// [`fill`] in the locale of a BCP 47 tag.
pub fn fill_in(message: &str, args: &[(&str, Arg)], locale: &str) -> String {
    filled(message, args, None, locale)
}

fn filled(message: &str, args: &[(&str, Arg)], count: Option<&str>, locale: &str) -> String {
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
        out.push_str(&argument(&rest[at + 1..end], args, locale));
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out + rest
}

fn argument(body: &str, args: &[(&str, Arg)], locale: &str) -> String {
    let mut parts = body.splitn(3, ',');
    let name = parts.next().unwrap_or("").trim();
    let kind = parts.next().map(str::trim);
    let forms = parts.next().unwrap_or("");
    let Some((_, arg)) = args.iter().find(|(n, _)| *n == name) else {
        return format!("{{{body}}}");
    };
    match (kind, arg) {
        (Some(kind @ ("plural" | "selectordinal")), Arg::Number(n)) => {
            let own = tongue(locale).plural(&numbers::plain(*n), kind == "selectordinal");
            let named = form(forms, &format!("={n}"))
                .or_else(|| form(forms, own))
                .or_else(|| form(forms, "other"));
            filled(named.unwrap_or(""), args, Some(&arg.write(locale)), locale)
        }
        (Some("select"), _) => {
            let picked = form(forms, &arg.write(locale)).or_else(|| form(forms, "other"));
            filled(picked.unwrap_or(""), args, None, locale)
        }
        (Some("number"), Arg::Number(n)) => match forms.trim().trim_start_matches("::") {
            "group-off" => n.to_string(),
            "integer" => numbers::number_in(n.trunc(), locale),
            "percent" => numbers::percent_in(*n, locale),
            "compact-short .#" => numbers::compact_in(*n, locale),
            _ => arg.write(locale),
        },
        (Some("date"), Arg::Day(day) | Arg::Clock(day, _)) => {
            tongue(locale).day(*day, forms.trim().trim_start_matches("::"))
        }
        (Some("time"), Arg::Clock(_, minutes)) => format!("{:02}:{:02}", minutes / 60, minutes % 60),
        _ => arg.write(locale),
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

/// Fills a phrase without a catalog. The value of each argument replaces its `{name}`.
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
                ("start", (day, 545).into()),
                ("end", (day, 660).into()),
            ],
        );
        assert_eq!(moved, "Low water: Thu, Dec 3, 09:05 to 11:00");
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
    fn a_message_follows_its_locale() {
        let files = "{count, plural, one {# plik} few {# pliki} many {# plik\u{f3}w} other {# pliku}}";
        let said = |n: f64| fill_in(files, &[("count", n.into())], "pl-PL");
        assert_eq!(
            [1.0, 3.0, 5.0, 1200.0, 1.5].map(said),
            ["1 plik", "3 pliki", "5 plik\u{f3}w", "1200 plik\u{f3}w", "1,5 pliku"]
        );
        let due = fill_in(
            "Forfaller {day, date, ::EEEEMMMMdyyyy} ({share, number, ::percent})",
            &[("day", Day::from_ymd(2026, 12, 3).into()), ("share", 0.4.into())],
            "nb-NO",
        );
        assert_eq!(due, "Forfaller torsdag 3. desember 2026 (40\u{a0}%)");
    }

    #[gpui::test]
    fn the_catalogs_words_follow_its_locale_and_the_english_ones_english(cx: &mut gpui::TestAppContext) {
        let id = "issueCount.errors";
        let args = [("count", 1200usize.into()), ("form", "Eksport".into())];
        cx.update(|cx| {
            let english = phrase(cx, id, &args);
            assert!(english.contains("1,200"), "{english}");
            let own = [(id, "{count, plural, one {# feil} other {# feil}} i {form}")];
            Catalog::new(own).locale("nb-NO").install(cx);
            assert_eq!(phrase(cx, id, &args), "1\u{a0}200 feil i Eksport");
            assert_eq!(numbers::number(1200.5, cx), "1\u{a0}200,5");
            Catalog::new([("a.b", "c")]).locale("nb-NO").install(cx);
            assert_eq!(phrase(cx, id, &args), english);
        });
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

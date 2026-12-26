//! Reporting periods by their ids, after sokkel-ui's `lib/periods`. The module gives the recent
//! periods of a type, with the newest first, and reads an id into its period.
//!
//! ```text
//! daily       20261108     weekly      2026W45     monthly     202611
//! bimonthly   202611B      quarterly   2026Q4      sixmonthly  2026S2
//! yearly      2026
//! ```
//!
//! A week is an ISO week. It starts on a Monday, and its year is the year of its Thursday. The name
//! of a two-month period is its first month, which is an odd number. Days are [`Day`]s and never
//! moments, so a time zone never moves a period.

use crate::Day;

/// The types of period for a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PeriodType {
    Daily,
    Weekly,
    Monthly,
    Bimonthly,
    Quarterly,
    Sixmonthly,
    Yearly,
}

pub const PERIOD_TYPES: [PeriodType; 7] = [
    PeriodType::Daily,
    PeriodType::Weekly,
    PeriodType::Monthly,
    PeriodType::Bimonthly,
    PeriodType::Quarterly,
    PeriodType::Sixmonthly,
    PeriodType::Yearly,
];

impl PeriodType {
    /// The number of recent periods of the type in a list.
    pub fn recent(self) -> usize {
        match self {
            PeriodType::Daily | PeriodType::Weekly | PeriodType::Monthly => 13,
            PeriodType::Bimonthly | PeriodType::Quarterly | PeriodType::Sixmonthly => 9,
            PeriodType::Yearly => 6,
        }
    }

    /// An example of an id of the type.
    pub fn example(self) -> &'static str {
        match self {
            PeriodType::Daily => "20261108",
            PeriodType::Weekly => "2026W45",
            PeriodType::Monthly => "202611",
            PeriodType::Bimonthly => "202611B",
            PeriodType::Quarterly => "2026Q4",
            PeriodType::Sixmonthly => "2026S2",
            PeriodType::Yearly => "2026",
        }
    }
}

/// One period: its id, and its first and last days. [`PeriodWords::label`] gives its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    pub id: String,
    pub kind: PeriodType,
    pub start: Day,
    pub end: Day,
}

/// The Monday that starts ISO week 1 of `year`: the week that holds the year's first Thursday.
fn week_one(year: i32) -> Day {
    let fourth = Day::from_ymd(year, 1, 4);
    fourth.plus(-(fourth.weekday() as i32))
}

fn weeks_in(year: i32) -> i32 {
    (week_one(year + 1).0 - week_one(year).0) / 7
}

/// The ISO year and week a day falls in.
fn week_of(at: Day) -> (i32, i32) {
    let thursday = at.plus(3 - at.weekday() as i32);
    let year = thursday.ymd().0;
    (year, (thursday.0 - week_one(year).0).div_euclid(7) + 1)
}

fn daily(year: i32, month: u32, date: u32) -> Period {
    let at = Day::from_ymd(year, month, date);
    Period {
        id: format!("{year:04}{month:02}{date:02}"),
        kind: PeriodType::Daily,
        start: at,
        end: at,
    }
}

fn weekly(year: i32, week: i32) -> Period {
    let start = week_one(year).plus((week - 1) * 7);
    Period {
        id: format!("{year}W{week}"),
        kind: PeriodType::Weekly,
        start,
        end: start.plus(6),
    }
}

fn monthly(year: i32, month: u32) -> Period {
    Period {
        id: format!("{year}{month:02}"),
        kind: PeriodType::Monthly,
        start: Day::from_ymd(year, month, 1),
        end: Day::from_ymd(year, month, Day::days_in(year, month)),
    }
}

/// A run of months from `first`: two, three or six of them.
fn span(kind: PeriodType, year: i32, first: u32, months: u32) -> Period {
    let last = first + months - 1;
    let id = match kind {
        PeriodType::Bimonthly => format!("{year}{first:02}B"),
        PeriodType::Quarterly => format!("{year}Q{}", (first - 1) / 3 + 1),
        _ => format!("{year}S{}", (first - 1) / 6 + 1),
    };
    Period {
        id,
        kind,
        start: Day::from_ymd(year, first, 1),
        end: Day::from_ymd(year, last, Day::days_in(year, last)),
    }
}

fn yearly(year: i32) -> Period {
    Period {
        id: year.to_string(),
        kind: PeriodType::Yearly,
        start: Day::from_ymd(year, 1, 1),
        end: Day::from_ymd(year, 12, 31),
    }
}

/// The period of a type that contains a day.
pub fn period_of(kind: PeriodType, at: Day) -> Period {
    let (year, month, date) = at.ymd();
    match kind {
        PeriodType::Daily => daily(year, month, date),
        PeriodType::Weekly => {
            let (year, week) = week_of(at);
            weekly(year, week)
        }
        PeriodType::Monthly => monthly(year, month),
        PeriodType::Bimonthly => span(kind, year, month - (month - 1) % 2, 2),
        PeriodType::Quarterly => span(kind, year, month - (month - 1) % 3, 3),
        PeriodType::Sixmonthly => span(kind, year, if month <= 6 { 1 } else { 7 }, 6),
        PeriodType::Yearly => yearly(year),
    }
}

/// The recent periods of a type, with the newest first. The first one contains `today`, and there
/// are `count` in total.
pub fn recent_periods(kind: PeriodType, today: Day, count: usize) -> Vec<Period> {
    let mut periods: Vec<Period> = Vec::with_capacity(count);
    if count == 0 {
        return periods;
    }
    periods.push(period_of(kind, today));
    while periods.len() < count {
        let start = periods[periods.len() - 1].start;
        periods.push(period_of(kind, start.plus(-1)));
    }
    periods
}

fn digits(text: &str, count: usize) -> Option<u32> {
    (text.len() == count && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok())?
}

/// The period of an id, from the shape of the id. It is `None` when the id is not a period.
/// Examples are a month above 12, a day after the end of the month, and a week after the last of
/// the year. A two-month period on an even month is also `None`. With `kind`, an id of any other
/// type is also `None`.
pub fn parse_period(id: &str, kind: Option<PeriodType>) -> Option<Period> {
    let text = id.trim();
    // cut by bytes below
    if !text.is_ascii() {
        return None;
    }
    let read = || -> Option<Period> {
        if let Some(rest) = text.strip_suffix('B') {
            let (year, month) = (digits(rest.get(..4)?, 4)?, digits(rest.get(4..)?, 2)?);
            return ((1..=11).contains(&month) && month % 2 == 1)
                .then(|| span(PeriodType::Bimonthly, year as i32, month, 2));
        }
        if let Some((year, week)) = text.split_once('W') {
            let (year, number) = (digits(year, 4)? as i32, week.parse::<i32>().ok()?);
            let fine = !week.is_empty() && week.len() <= 2 && week.bytes().all(|b| b.is_ascii_digit());
            return (fine && !week.starts_with('0') && number >= 1 && number <= weeks_in(year))
                .then(|| weekly(year, number));
        }
        if let Some((year, quarter)) = text.split_once('Q') {
            let (year, quarter) = (digits(year, 4)? as i32, digits(quarter, 1)?);
            return (1..=4)
                .contains(&quarter)
                .then(|| span(PeriodType::Quarterly, year, (quarter - 1) * 3 + 1, 3));
        }
        if let Some((year, half)) = text.split_once('S') {
            let (year, half) = (digits(year, 4)? as i32, digits(half, 1)?);
            return (1..=2)
                .contains(&half)
                .then(|| span(PeriodType::Sixmonthly, year, if half == 1 { 1 } else { 7 }, 6));
        }
        match text.len() {
            8 => {
                let (year, month, date) = (
                    digits(&text[..4], 4)? as i32,
                    digits(&text[4..6], 2)?,
                    digits(&text[6..], 2)?,
                );
                ((1..=12).contains(&month) && date >= 1 && date <= Day::days_in(year, month))
                    .then(|| daily(year, month, date))
            }
            6 => {
                let (year, month) = (digits(&text[..4], 4)? as i32, digits(&text[4..], 2)?);
                (1..=12).contains(&month).then(|| monthly(year, month))
            }
            4 => Some(yearly(digits(text, 4)? as i32)),
            _ => None,
        }
    };
    read().filter(|period| kind.is_none_or(|kind| period.kind == kind))
}

/// The words for periods, by their message ids. Each phrase has its arguments in braces.
///
/// - The names of the months (`periodLabel.monthNames.*`, `periodLabel.shortMonthNames.*`) and of
///   the types (`periodLabel.types.*`).
/// - The phrase of each label (`periodLabel.day`, `.week`, `.month`, `.months`, `.year`).
/// - The problems with a typed id (`periodIssue.empty`, `.otherType`, `.notPeriod`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeriodWords {
    pub months: [String; 12],
    pub short_months: [String; 12],
    /// The names from daily to yearly, in the order of [`PERIOD_TYPES`].
    pub types: [String; 7],
    pub day: String,
    pub week: String,
    pub month: String,
    pub span: String,
    pub year: String,
    pub empty: String,
    pub other_type: String,
    pub not_period: String,
}

impl Default for PeriodWords {
    /// The English words.
    fn default() -> Self {
        Self::read(crate::words::english_word)
    }
}

/// A phrase from a catalog with its numbers' skeletons left out (`{year, number, ::group-off}` as
/// `{year}`): the years are written without grouping either way.
fn plain_phrase(message: &str) -> String {
    message.replace(", number, ::group-off}", "}").replace(", number}", "}")
}

impl PeriodWords {
    /// The words from the catalog of the app, or in English when the catalog does not have them.
    pub fn from_catalog(cx: &gpui::App) -> Self {
        Self::read(|id| crate::word(cx, id))
    }

    fn read(word: impl Fn(&str) -> gpui::SharedString) -> Self {
        let word = |id: &str| plain_phrase(&word(id));
        Self {
            months: std::array::from_fn(|i| word(&format!("periodLabel.monthNames.{i}"))),
            short_months: std::array::from_fn(|i| word(&format!("periodLabel.shortMonthNames.{i}"))),
            types: PERIOD_TYPES.map(|kind| word(&format!("periodLabel.types.{}", kind.key()))),
            day: word("periodLabel.day"),
            week: word("periodLabel.week"),
            month: word("periodLabel.month"),
            span: word("periodLabel.months"),
            year: word("periodLabel.year"),
            empty: word("periodIssue.empty"),
            other_type: word("periodIssue.otherType"),
            not_period: word("periodIssue.notPeriod"),
        }
    }

    /// The name of a type in these words.
    pub fn type_label(&self, kind: PeriodType) -> &str {
        &self.types[PERIOD_TYPES.iter().position(|k| *k == kind).unwrap_or(0)]
    }

    /// The name of a period in these words: "November 2026", "Week 47, 2026 (from Mon, Nov 16)".
    pub fn label(&self, period: &Period) -> String {
        use crate::words::say;
        let (year, month, date) = period.start.ymd();
        let (_, last, _) = period.end.ymd();
        let month_name = |m: u32| self.months[(m - 1) as usize].as_str();
        let year_text = year.to_string();
        match period.kind {
            PeriodType::Daily => say(
                &self.day,
                &[
                    ("month", month_name(month)),
                    ("date", &date.to_string()),
                    ("year", &year_text),
                ],
            ),
            PeriodType::Weekly => {
                let (week_year, week) = week_of(period.start);
                say(
                    &self.week,
                    &[
                        ("week", &week.to_string()),
                        ("year", &week_year.to_string()),
                        ("startMonth", &self.short_months[(month - 1) as usize]),
                        ("startDate", &date.to_string()),
                    ],
                )
            }
            PeriodType::Monthly => say(&self.month, &[("month", month_name(month)), ("year", &year_text)]),
            PeriodType::Yearly => say(&self.year, &[("year", &year_text)]),
            _ => say(
                &self.span,
                &[
                    ("first", month_name(month)),
                    ("last", month_name(last)),
                    ("year", &year_text),
                ],
            ),
        }
    }

    /// The problem with a typed id for a type, in these words. It is `None` when the id is a period
    /// of that type.
    pub fn issue(&self, id: &str, kind: PeriodType) -> Option<String> {
        use crate::words::say;
        let text = id.trim();
        if text.is_empty() {
            return Some(self.empty.clone());
        }
        if parse_period(text, Some(kind)).is_some() {
            return None;
        }
        let wanted = self.type_label(kind).to_lowercase();
        Some(match parse_period(text, None) {
            Some(other) => say(
                &self.other_type,
                &[
                    ("id", text),
                    ("its", &self.type_label(other.kind).to_lowercase()),
                    ("wanted", &wanted),
                    ("example", kind.example()),
                ],
            ),
            None => say(
                &self.not_period,
                &[("text", text), ("wanted", &wanted), ("example", kind.example())],
            ),
        })
    }
}

impl PeriodType {
    /// The key of the type in the catalog (`daily`, `sixmonthly`).
    pub fn key(self) -> &'static str {
        match self {
            PeriodType::Daily => "daily",
            PeriodType::Weekly => "weekly",
            PeriodType::Monthly => "monthly",
            PeriodType::Bimonthly => "bimonthly",
            PeriodType::Quarterly => "quarterly",
            PeriodType::Sixmonthly => "sixmonthly",
            PeriodType::Yearly => "yearly",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_read_as_sokkel_ui_reads_them() {
        let today = Day::from_ymd(2026, 11, 18);
        let months = recent_periods(PeriodType::Monthly, today, 3);
        assert_eq!(
            months.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["202611", "202610", "202609"]
        );
        let week = period_of(PeriodType::Weekly, today);
        assert_eq!(week.id, "2026W47");
        assert_eq!(period_of(PeriodType::Quarterly, today).id, "2026Q4");
        assert_eq!(period_of(PeriodType::Bimonthly, today).id, "202611B");
        assert_eq!(parse_period("202612B", None), None);
        assert_eq!(parse_period("2025W53", None), None);
        assert_eq!(parse_period("2026W53", None).map(|p| p.id), Some("2026W53".into()));
        assert_eq!(parse_period("2020W53", None).map(|p| p.id), Some("2020W53".into()));
        assert_eq!(parse_period("20260231", None), None);
        for text in [
            "\u{4e00}\u{4e8c}",
            "\u{4e00}\u{4e8c}\u{e5}",
            "2026\u{e5}",
            "\u{e5}\u{e5}B",
        ] {
            assert_eq!(parse_period(text, None), None, "{text}");
        }
    }

    #[test]
    fn the_words_say_what_the_english_says() {
        let words = PeriodWords::default();
        let today = Day::from_ymd(2026, 11, 18);
        let said = PERIOD_TYPES.map(|kind| words.label(&period_of(kind, today)));
        assert_eq!(
            said,
            [
                "November 18, 2026",
                "Week 47, 2026 (from Mon, Nov 16)",
                "November 2026",
                "November to December 2026",
                "October to December 2026",
                "July to December 2026",
                "2026"
            ]
        );
        assert_eq!(
            words.issue("2026Q4", PeriodType::Monthly).as_deref(),
            Some("2026Q4 is a quarterly period. This one is monthly, such as 202611.")
        );
        let unread = words.issue("nope", PeriodType::Weekly);
        assert!(unread.is_some_and(|said| said.starts_with("nope is not a period id. A weekly period")));
        assert_eq!(plain_phrase("{month} {year, number, ::group-off}"), "{month} {year}");
    }
}

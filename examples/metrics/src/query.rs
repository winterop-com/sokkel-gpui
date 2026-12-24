//! Reading the source over a range: the ranges a dashboard offers, the steps a range is read at, a
//! query's series grouped by a label, and a series read as one value.

use serde::{Deserialize, Serialize};
use sokkel_gpui::dates::{at_clock, clock_time, on_clock, short_day};
use sokkel_gpui::{DayTime, TimeRange, Zone};

use crate::choice::Choice;
use crate::source::{
    ALL, Aggregation, Filter, HOSTS, JOBS, Label, MetricId, PROJECTS, SERVICES, SeriesLabels, Variables, combine,
    matches, metric_of, series_of, value,
};

/// A range a dashboard offers, by how far back it reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    FiveMinutes,
    #[default]
    QuarterHour,
    Hour,
    SixHours,
    Day,
}

impl Choice for Preset {
    const ALL: &'static [Self] = &[
        Self::FiveMinutes,
        Self::QuarterHour,
        Self::Hour,
        Self::SixHours,
        Self::Day,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::FiveMinutes => "Last 5 minutes",
            Self::QuarterHour => "Last 15 minutes",
            Self::Hour => "Last hour",
            Self::SixHours => "Last 6 hours",
            Self::Day => "Last 24 hours",
        }
    }
}

impl Preset {
    /// As an address names it.
    pub fn id(self) -> &'static str {
        match self {
            Self::FiveMinutes => "5m",
            Self::QuarterHour => "15m",
            Self::Hour => "1h",
            Self::SixHours => "6h",
            Self::Day => "24h",
        }
    }

    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.id() == id)
    }

    fn seconds(self) -> f64 {
        match self {
            Self::FiveMinutes => 300.0,
            Self::QuarterHour => 900.0,
            Self::Hour => 3600.0,
            Self::SixHours => 6.0 * 3600.0,
            Self::Day => DAY,
        }
    }
}

/// The intervals a dashboard refreshes by itself at, in seconds; 0 is never.
pub const INTERVALS: [u32; 4] = [0, 5, 10, 30];

const DAY: f64 = 86_400.0;

/// A dashboard's range: a preset reaching back from now, or the seconds from one moment to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Range {
    Last(Preset),
    Between { from: f64, to: f64 },
}

impl Range {
    /// From one moment to another as a person picks them on `zone`'s clock: a last day picked
    /// whole, which is its midnight, runs to its end.
    pub fn between(from: f64, to: f64, zone: &Zone) -> Self {
        let whole = to % 60.0 == 0.0 && on_clock(ms(to), zone).1 == 0;
        let to = if whole { to + DAY - 1.0 } else { to };
        Self::Between { from, to }
    }

    /// What the picker chose.
    pub fn picked(range: &TimeRange, zone: &Zone) -> Self {
        let second = |at: &DayTime| {
            let (hours, minutes) = at.time.split_once(':').unwrap_or_default();
            let minutes = hours.parse().unwrap_or(0) * 60 + minutes.parse().unwrap_or(0);
            at_clock(at.day, minutes, zone) as f64 / 1000.0
        };
        match range {
            TimeRange::Preset(id) => Self::Last(Preset::of_id(id).unwrap_or_default()),
            TimeRange::Span { from, to } => Self::between(second(from), second(to), zone),
        }
    }

    /// The range as the picker shows it.
    pub fn shown(&self, zone: &Zone) -> TimeRange {
        let at = |second: f64| DayTime::new(zone.day_at(ms(second)), clock_time(ms(second), zone));
        match *self {
            Self::Last(preset) => TimeRange::preset(preset.id()),
            Self::Between { from, to } => {
                let whole = on_clock(ms(to + 1.0), zone).1 == 0 && (to + 1.0) % 60.0 == 0.0;
                let to = if whole {
                    DayTime::new(zone.day_at(ms(to)), "00:00")
                } else {
                    at(to)
                };
                TimeRange::Span { from: at(from), to }
            }
        }
    }
}

/// The seconds a dashboard covers and the steps it reads them at.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub step: f64,
    pub times: Vec<f64>,
}

const NICE: [f64; 18] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10_800.0, 21_600.0,
    43_200.0, DAY,
];

/// The seconds a range covers at a moment: a preset reaches back from it, a custom range runs from
/// its start to its end, never past now.
pub fn bounds(range: &Range, now: f64) -> (f64, f64) {
    match *range {
        Range::Last(preset) => (now - preset.seconds(), now),
        Range::Between { from, to } => {
            let start = from.floor();
            (start, (start + 60.0).max(now.min(to.floor())))
        }
    }
}

fn steps(start: f64, end: f64, points: f64) -> (f64, Vec<f64>) {
    let raw = (end - start) / points;
    let step = NICE.iter().copied().find(|nice| *nice >= raw).unwrap_or(DAY);
    let mut times = Vec::new();
    let mut time = (start / step).ceil() * step;
    while time <= end {
        times.push(time);
        time += step;
    }
    (step, times)
}

/// The span of a range at a moment, read in about `points` steps of a round length, each on a
/// multiple of it so a moving range keeps its steps.
pub fn span_of(range: &Range, now: f64, points: f64) -> Span {
    let (start, end) = bounds(range, now);
    let (step, times) = steps(start, end, points);
    Span {
        start,
        end,
        step,
        times,
    }
}

/// The same span read in fewer, wider steps, for bars and heatmap cells.
pub fn coarse(span: &Span, points: f64) -> Span {
    let (step, times) = steps(span.start, span.end, points);
    Span {
        step,
        times,
        ..span.clone()
    }
}

fn ms(second: f64) -> i64 {
    (second * 1000.0) as i64
}

/// A second written for an axis: with seconds for a short range, the day for one past two days.
pub fn time_label(second: f64, span: &Span, zone: &Zone) -> String {
    let covers = span.end - span.start;
    if covers > 2.0 * DAY {
        let day = short_day(zone.day_at(ms(second)), "en-US");
        format!("{day}, {}", clock_time(ms(second), zone))
    } else if covers <= 600.0 {
        clock_of(second, zone)
    } else {
        clock_time(ms(second), zone)
    }
}

/// A moment written for a reader, with its seconds.
pub fn clock_of(second: f64, zone: &Zone) -> String {
    format!("{}:{:02}", clock_time(ms(second), zone), second.rem_euclid(60.0) as u32)
}

/// What a group of series is split by, or none for one series.
pub type GroupBy = Option<Label>;

/// What a panel or a rule asks the source for.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub metric: MetricId,
    pub aggregation: Aggregation,
    pub group_by: GroupBy,
    /// Filters a series must pass, each: the panel's own, the dashboard's variables.
    pub filters: Vec<Filter>,
}

/// One series of a query: its name and its value at each step.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesData {
    pub name: String,
    pub values: Vec<f64>,
}

fn order(label: Label) -> Vec<&'static str> {
    match label {
        Label::Service => SERVICES.to_vec(),
        Label::Host => HOSTS.iter().map(|h| h.id).collect(),
        Label::Project => PROJECTS.to_vec(),
        Label::Job => JOBS.to_vec(),
    }
}

/// A series' value over one step, the mean of three readings across it so a wide step is not one
/// second's flicker.
fn sample(metric: MetricId, labels: &SeriesLabels, time: f64, step: f64) -> f64 {
    if step <= 10.0 {
        return value(metric, labels, time);
    }
    let third = step / 3.0;
    (value(metric, labels, time) + value(metric, labels, time - third) + value(metric, labels, time - 2.0 * third))
        / 3.0
}

/// The groups of series a query reads, by name, in the order the labels are known in.
pub fn groups_of(query: &Query) -> Vec<(String, Vec<SeriesLabels>)> {
    let kept: Vec<SeriesLabels> = series_of(query.metric)
        .into_iter()
        .filter(|s| query.filters.iter().all(|f| matches(s, f)))
        .collect();
    let Some(label) = query.group_by else {
        if kept.is_empty() {
            return Vec::new();
        }
        return vec![(metric_of(query.metric).label.to_owned(), kept)];
    };
    let mut names: Vec<&str> = Vec::new();
    for s in &kept {
        let name = s.get(label).unwrap_or("-");
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let known = order(label);
    let rank = |name: &str| known.iter().position(|k| *k == name).map_or(-1, |i| i as i64);
    names.sort_by_key(|name| rank(name));
    names
        .into_iter()
        .map(|name| {
            let members = kept
                .iter()
                .filter(|s| s.get(label).unwrap_or("-") == name)
                .copied()
                .collect();
            (name.to_owned(), members)
        })
        .collect()
}

/// A query's series over a span: one per group, each step combining the group's series.
pub fn read_series(query: &Query, span: &Span) -> Vec<SeriesData> {
    groups_of(query)
        .into_iter()
        .map(|(name, members)| SeriesData {
            name,
            values: span
                .times
                .iter()
                .map(|time| {
                    let values: Vec<f64> = members
                        .iter()
                        .map(|m| sample(query.metric, m, *time, span.step))
                        .collect();
                    combine(&values, query.aggregation).unwrap_or(0.0)
                })
                .collect(),
        })
        .collect()
}

/// A query's one value at a second, as an alert rule reads it.
pub fn read_now(query: &Query, second: f64) -> Option<f64> {
    let values: Vec<f64> = series_of(query.metric)
        .iter()
        .filter(|s| query.filters.iter().all(|f| matches(s, f)))
        .map(|s| value(query.metric, s, second))
        .collect();
    combine(&values, query.aggregation)
}

/// How a series over the range is read as one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reduce {
    Last,
    Mean,
    Max,
    Min,
}

impl Choice for Reduce {
    const ALL: &'static [Self] = &[Self::Last, Self::Mean, Self::Max, Self::Min];

    fn word(self) -> &'static str {
        match self {
            Self::Last => "Last",
            Self::Mean => "Mean",
            Self::Max => "Max",
            Self::Min => "Min",
        }
    }
}

/// A series read as one value.
pub fn reduce(values: &[f64], how: Reduce) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(match how {
        Reduce::Last => values[values.len() - 1],
        Reduce::Max => values.iter().copied().fold(f64::MIN, f64::max),
        Reduce::Min => values.iter().copied().fold(f64::MAX, f64::min),
        Reduce::Mean => values.iter().sum::<f64>() / values.len() as f64,
    })
}

/// The change from one value to another, written for a reader: `+4.2%`.
pub fn change(now: Option<f64>, before: Option<f64>) -> Option<String> {
    let (now, before) = (now?, before?);
    if before == 0.0 {
        return None;
    }
    let share = (now - before) / before.abs() * 100.0;
    if share.abs() < 0.05 {
        return Some("0.0%".into());
    }
    Some(format!("{}{:.1}%", if share > 0.0 { "+" } else { "" }, share))
}

/// The span just before another, as long as it, for a change against the range before.
pub fn before(span: &Span) -> Span {
    let length = span.end - span.start;
    Span {
        start: span.start - length,
        end: span.end - length,
        step: span.step,
        times: span.times.iter().map(|t| t - length).collect(),
    }
}

/// A dashboard's variables as a filter.
pub fn variables_filter(variables: &Variables) -> Filter {
    [
        (Label::Service, &variables.service),
        (Label::Host, &variables.host),
        (Label::Project, &variables.project),
    ]
    .into_iter()
    .filter(|(_, value)| *value != ALL)
    .map(|(label, value)| (label, value.clone()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 09:00:05 UTC on 2026-11-18.
    const AT: f64 = 1_794_992_405.0;

    fn by_service() -> Query {
        Query {
            metric: MetricId::Requests,
            aggregation: Aggregation::Sum,
            group_by: Some(Label::Service),
            filters: Vec::new(),
        }
    }

    #[test]
    fn a_quarter_hour_reads_ninety_steps_of_ten_seconds() {
        let span = span_of(&Range::Last(Preset::QuarterHour), AT, 150.0);
        assert_eq!((span.step, span.times.len()), (10.0, 90));
        assert_eq!(time_label(AT, &span, &Zone::utc()), "09:00");
        assert_eq!(time_label(AT, &span, &Zone::fixed("Oslo", 60)), "10:00");
        assert_eq!(coarse(&span, 24.0).step, 60.0);
        let short = span_of(&Range::Last(Preset::FiveMinutes), AT, 150.0);
        assert_eq!(time_label(AT, &short, &Zone::utc()), "09:00:05");
    }

    /// `readSeries` of the web's `query.ts` under bun.
    #[test]
    fn requests_by_service_are_the_web_s() {
        let series = read_series(&by_service(), &span_of(&Range::Last(Preset::QuarterHour), AT, 150.0));
        let names: Vec<&str> = series.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["api", "worker", "scheduler"]);
        let last = series[0].values.last().copied().unwrap_or_default();
        assert!((last - 333.9608450423496).abs() < 1e-9, "{last}");
    }

    #[test]
    fn whole_days_run_to_the_end_of_the_last() {
        let zone = Zone::fixed("Oslo", 60);
        let day = |days: i32| zone.day_at(ms(AT)).plus(days);
        let picked = Range::picked(&TimeRange::days(day(-4), day(-3)), &zone);
        assert_eq!(picked.shown(&zone), TimeRange::days(day(-4), day(-3)));
        let (from, to) = bounds(&picked, AT);
        assert_eq!(to - from, 2.0 * DAY - 1.0);
        let span = span_of(&picked, AT, 150.0);
        assert_eq!(
            time_label(
                from,
                &Span {
                    end: from + 3.0 * DAY,
                    ..span
                },
                &zone
            ),
            "Nov 14, 00:00"
        );

        let hours = TimeRange::Span {
            from: DayTime::new(day(-1), "08:30"),
            to: DayTime::new(day(0), "23:15"),
        };
        let picked = Range::picked(&hours, &zone);
        assert_eq!(picked.shown(&zone), hours);
        assert_eq!(bounds(&picked, AT).1, AT, "never past now");
    }

    #[test]
    fn a_change_is_a_share_of_what_it_was() {
        assert_eq!(change(Some(110.0), Some(100.0)).as_deref(), Some("+10.0%"));
        assert_eq!(change(Some(99.0), Some(100.0)).as_deref(), Some("-1.0%"));
        assert_eq!(change(Some(100.01), Some(100.0)).as_deref(), Some("0.0%"));
        assert_eq!(change(Some(1.0), Some(0.0)), None);
    }
}

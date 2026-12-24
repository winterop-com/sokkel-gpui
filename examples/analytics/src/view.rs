//! What the pages show, as the web's `view.ts`: the range, the comparison and the segment, and the
//! span a range covers, cut into the steps its charts draw.

use sokkel_gpui::{TimeRange, Zone};

use crate::days::{DAY, HOUR, civil, day_from, day_of, named, short_day, start_of};
use crate::metrics::Segment;

pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
}

pub const PRESETS: [Preset; 7] = [
    Preset {
        id: "today",
        label: "Today",
    },
    Preset {
        id: "7d",
        label: "Last 7 days",
    },
    Preset {
        id: "30d",
        label: "Last 30 days",
    },
    Preset {
        id: "90d",
        label: "Last 90 days",
    },
    Preset {
        id: "mtd",
        label: "Month to date",
    },
    Preset {
        id: "ytd",
        label: "Year to date",
    },
    Preset {
        id: "12m",
        label: "Last 12 months",
    },
];

/// A range: a preset's id, or a span of days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Preset(&'static str),
    Days { from: i64, to: i64 },
}

impl Range {
    /// The preset `id` names, or the last 30 days when it names none.
    pub fn preset(id: &str) -> Self {
        Self::Preset(
            PRESETS
                .iter()
                .find(|preset| preset.id == id)
                .map_or("30d", |preset| preset.id),
        )
    }

    /// The range as the picker holds it.
    pub fn picked(self) -> TimeRange {
        match self {
            Self::Preset(id) => TimeRange::preset(id),
            Self::Days { from, to } => TimeRange::days(named(from), named(to)),
        }
    }

    pub fn of_picked(range: &TimeRange) -> Self {
        match range {
            TimeRange::Preset(id) => Self::preset(id),
            TimeRange::Span { from, to } => Self::Days {
                from: from.day.0.into(),
                to: to.day.0.into(),
            },
        }
    }

    /// The range said for a reader: `Last 30 days`, `Oct 3 to Oct 17`.
    pub fn name(self) -> String {
        match self {
            Self::Preset(id) => {
                let preset = PRESETS.iter().find(|preset| preset.id == id);
                preset.map_or(id, |preset| preset.label).to_owned()
            }
            Self::Days { from, to } => format!("{} to {}", short_day(from), short_day(to)),
        }
    }

    /// The same inside a sentence: `last 30 days`.
    pub fn said(self) -> String {
        self.name().to_lowercase()
    }
}

/// What every page reads its figures over: the range, whether the period before stands beside it,
/// and the segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub range: Range,
    pub compare: bool,
    pub segment: Segment,
}

/// One step along a chart's time axis: from and to in milliseconds, and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    pub from: i64,
    pub to: i64,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Hour,
    Day,
    Week,
    Month,
}

/// A stretch of time the figures are read over, cut into the steps its charts draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
    /// Its first and last day.
    pub first: i64,
    pub last: i64,
    /// How many days it covers.
    pub days: i64,
    pub buckets: Vec<Bucket>,
    pub step: Step,
}

fn cut(from: i64, to: i64, first: i64, days: i64, zone: &Zone) -> (Vec<Bucket>, Step) {
    if days <= 1 {
        let buckets = (0..24)
            .map(|hour| {
                let start = from + hour * HOUR;
                Bucket {
                    from: start,
                    to: start + HOUR,
                    label: format!("{hour:02}:00"),
                }
            })
            .collect();
        return (buckets, Step::Hour);
    }
    let width = if days <= 92 {
        1
    } else if days <= 400 {
        7
    } else {
        30
    };
    let mut buckets = Vec::new();
    let mut day = first;
    while start_of(day, zone) < to {
        buckets.push(Bucket {
            from: start_of(day, zone),
            to: start_of(day + width, zone).min(to),
            label: short_day(day),
        });
        day += width;
    }
    let step = match width {
        1 => Step::Day,
        7 => Step::Week,
        _ => Step::Month,
    };
    (buckets, step)
}

/// The span a range covers at `now`; a range that reaches today ends at the moment.
pub fn span_of(range: Range, now: i64, zone: &Zone) -> Span {
    let today = day_of(now, zone);
    let (first, last) = match range {
        Range::Days { from, to } => (from, to.min(today)),
        Range::Preset(id) => {
            let (year, month, _) = civil(today);
            let first = match id {
                "today" => today,
                "7d" => today - 6,
                "90d" => today - 89,
                "12m" => today - 364,
                "mtd" => day_from(year, month, 1),
                "ytd" => day_from(year, 1, 1),
                _ => today - 29,
            };
            (first, today)
        }
    };
    let days = last - first + 1;
    let from = start_of(first, zone);
    let to = if last >= today { now } else { start_of(last + 1, zone) };
    let (buckets, step) = cut(from, start_of(last + 1, zone), first, days, zone);
    Span {
        from,
        to,
        first,
        last,
        days,
        buckets,
        step,
    }
}

/// The span just before, as long, ending at the same moment of its day, for comparing with.
pub fn previous_of(span: &Span, zone: &Zone) -> Span {
    let shift = span.days * DAY;
    let first = span.first - span.days;
    Span {
        from: start_of(first, zone),
        to: span.to - shift,
        first,
        last: span.last - span.days,
        days: span.days,
        buckets: span
            .buckets
            .iter()
            .map(|bucket| Bucket {
                from: bucket.from - shift,
                to: bucket.to - shift,
                label: bucket.label.clone(),
            })
            .collect(),
        step: span.step,
    }
}

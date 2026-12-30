//! The kinds with lines and bands along categories, after the `range`, `fan`, `stream` and `dual`
//! kinds of sokkel-ui, with their legends. The `step` kind is the line chart with steps.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{Hsla, transparent_black};
use sokkel_gpui::Tokens;

use crate::axis::{self, Layout, Plot, Scale, fill_between, smooth};
use crate::data::{PivotSpec, Series, aggregate_at, extent, places, quantile};
use crate::flows::day_of;
use crate::kept::{Shelf, kept, kept_pivot, labels, numbers};
use crate::legend::LegendItem;
use crate::look::{
    Blur, SERIES_ORDER, axis_font, draw_across, draw_down, grid_color, lone_point, mark_corner, mark_room, mix_oklab,
    token_color,
};
use crate::pen::{Corner, Painter, Pos2, Rect, Stroke, pos2, vec2};
use crate::sheet::{Sheet, TipRow};
use crate::spec::{AxisSide, ChartAxis, ChartBand, ChartSpec, ChartWords, Format, LayerMark};
use crate::ticks::{compact_written, steps_for};

type Figures = Vec<Option<f64>>;

/// A run of points with gaps as the runs between them: nothing is drawn or joined across a gap.
fn runs(points: impl IntoIterator<Item = Option<Pos2>>) -> Vec<Vec<Pos2>> {
    let mut out = vec![Vec::new()];
    for point in points {
        match point {
            Some(p) => out.last_mut().expect("a run").push(p),
            None => {
                if out.last().is_some_and(|run| !run.is_empty()) {
                    out.push(Vec::new());
                }
            }
        }
    }
    out.retain(|run| !run.is_empty());
    out
}

/// A line through each run of points, smooth where the spec asks.
pub(crate) fn draw_line(painter: &Painter, points: Vec<Option<Pos2>>, curved: bool, stroke: Stroke, dashed: bool) {
    for run in runs(points) {
        if let [alone] = run[..] {
            lone_point(painter, alone, stroke.color);
            continue;
        }
        let run = if curved { smooth(&run) } else { run };
        if dashed {
            painter.dashed(&run, stroke, 5.0, 2.5);
        } else {
            painter.line(run, stroke);
        }
    }
}

/// A band from `low` to `high` along the categories, filled wherever both ends have a figure.
fn draw_band(painter: &Painter, plot: &Plot, low: &Figures, high: &Figures, curved: bool, color: Hsla) {
    let both: Vec<Option<(Pos2, Pos2)>> = low
        .iter()
        .zip(high)
        .enumerate()
        .map(|(i, (a, b))| Some((plot.point(i, (*a)?), plot.point(i, (*b)?))))
        .collect();
    let mut run: Vec<(Pos2, Pos2)> = Vec::new();
    let flush = |run: &mut Vec<(Pos2, Pos2)>| {
        if run.len() > 1 {
            let (lower, upper): (Vec<Pos2>, Vec<Pos2>) = run.iter().copied().unzip();
            let (lower, upper) = if curved {
                (smooth(&lower), smooth(&upper))
            } else {
                (lower, upper)
            };
            fill_between(painter, &upper, &lower, color);
        }
        run.clear();
    };
    for pair in both {
        match pair {
            Some(pair) => run.push(pair),
            None => flush(&mut run),
        }
    }
    flush(&mut run);
}

/// A figure as a range's ends write it: the spec's way, with no unit.
fn bare(spec: &ChartSpec, value: Option<f64>) -> String {
    value.map_or_else(|| "\u{2014}".to_owned(), |v| spec.written_bare(v))
}

/// One range: its name and each category's low, middle and high.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RangeSeries {
    pub name: String,
    pub low: Figures,
    pub middle: Figures,
    pub high: Figures,
}

/// The spread a range chart draws, as the web's `spread`: with three `y` fields, each combined by
/// `aggregate` (the mean by default), the first the low, the middle the line and the last the
/// high; with one, the 10th, 50th and 90th percentile of its figures in each category.
pub(crate) fn spread(spec: &ChartSpec) -> (Vec<String>, Vec<RangeSeries>) {
    let Some(x) = spec.x.as_deref() else {
        return (Vec::new(), Vec::new());
    };
    let categories = spec.distinct(x, spec.order.as_deref());
    if spec.y.len() == 3 {
        let of = |index: usize| {
            let how = if spec.aggregate.is_empty() {
                crate::data::Aggregate::Avg
            } else {
                aggregate_at(&spec.aggregate, index)
            };
            kept_pivot(
                &spec.rows,
                &PivotSpec {
                    rows: &spec.rows,
                    x,
                    y: std::slice::from_ref(&spec.y[index]),
                    series: spec.series.as_deref(),
                    aggregate: &[how],
                    order: Some(&categories),
                    series_order: spec.series_order.as_deref(),
                    count: None,
                },
            )
            .series
        };
        let (low, middle, high) = (of(0), of(1), of(2));
        let series = middle
            .into_iter()
            .enumerate()
            .map(|(index, entry)| RangeSeries {
                name: if spec.series.is_none() {
                    spec.y[1].clone()
                } else {
                    entry.name
                },
                low: low[index].values.clone(),
                middle: entry.values,
                high: high[index].values.clone(),
            })
            .collect();
        return (categories, series);
    }
    let Some(field) = spec.y.first() else {
        return (categories, Vec::new());
    };
    let series = percentiles(spec, x, field, &categories);
    (categories, series)
}

/// What a spread by percentiles is read by, beside the rows.
#[derive(PartialEq)]
struct SpreadBy {
    x: String,
    field: String,
    series: Option<String>,
    order: Option<Vec<String>>,
    series_order: Option<Vec<String>>,
}

thread_local! {
    static SPREADS: Shelf<SpreadBy, Vec<RangeSeries>> = const { RefCell::new(Vec::new()) };
}

/// The 10th, 50th and 90th percentile of `field` in each of `categories`, for each label of the
/// spec's `series`.
fn percentiles(spec: &ChartSpec, x: &str, field: &str, categories: &[String]) -> Vec<RangeSeries> {
    let by = || SpreadBy {
        x: x.to_owned(),
        field: field.to_owned(),
        series: spec.series.clone(),
        order: spec.order.clone(),
        series_order: spec.series_order.clone(),
    };
    let now = by();
    let read = || {
        let split = spec.series.as_ref().map(|series| {
            let names = spec.distinct(series, spec.series_order.as_deref());
            (names, labels(&spec.rows, series))
        });
        let count = split.as_ref().map_or(1, |(names, _)| names.len());
        let along = labels(&spec.rows, x);
        let place_of = |names: &[String], all: &[String]| -> Vec<Option<usize>> {
            let at = places(all);
            names.iter().map(|name| at.get(name.as_str()).copied()).collect()
        };
        let columns = place_of(&along.names, categories);
        let groups = split.as_ref().map(|(names, of)| place_of(&of.names, names));
        let mut buckets = vec![vec![Vec::new(); categories.len()]; count];
        for (row, value) in numbers(&spec.rows, field).iter().enumerate() {
            let group = match (&split, &groups) {
                (Some((_, of)), Some(groups)) => groups[of.of[row] as usize],
                _ => Some(0),
            };
            if let (Some(group), Some(column), false) = (group, columns[along.of[row] as usize], value.is_nan()) {
                buckets[group][column].push(*value);
            }
        }
        let names = split.map_or_else(|| vec![field.to_owned()], |(names, _)| names);
        let series = names.into_iter().zip(buckets).map(|(name, mut buckets)| {
            for bucket in &mut buckets {
                bucket.sort_by(f64::total_cmp);
            }
            let at = |share: f64| buckets.iter().map(|bucket| quantile(bucket, share)).collect();
            RangeSeries {
                name,
                low: at(0.1),
                middle: at(0.5),
                high: at(0.9),
            }
        });
        (by(), series.collect())
    };
    kept(&SPREADS, &spec.rows, |by| *by == now, read).as_ref().clone()
}

/// A range chart's legend: its series, each with its middle line's figures.
pub(crate) fn range_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    spread(spec)
        .1
        .into_iter()
        .enumerate()
        .map(|(index, entry)| LegendItem {
            key: entry.name.clone(),
            color: spec.color_of(t, &entry.name, index),
            label: entry.name,
            values: entry.middle,
        })
        .collect()
}

/// The values a value axis fitted to the figures reaches, its step at least `least`.
fn fitted(values: impl Iterator<Item = f64>, height: f32, least: Option<f64>) -> Scale {
    let values: Vec<f64> = values.collect();
    let (low, high) = extent(&values).unwrap_or((0.0, 1.0));
    Scale::new(low, high, true, steps_for(height), (None, None), least)
}

/// An area's opacity while `blur` holds: its own, or 4% where another series is emphasized, as the
/// theme's `blur.areaStyle`.
fn area_alpha(own: f32, blur: Blur) -> f32 {
    if blur == Blur::NONE { own } else { blur.area }
}

/// The series emphasized: the one with a point at the hovered category within 6 of the pointer,
/// else the legend's hovered entry where it is shown.
fn emphasized_of<'a>(
    spec: &ChartSpec,
    pointer: Option<Pos2>,
    points: impl Iterator<Item = (&'a str, Option<Pos2>)>,
) -> Option<String> {
    pointer
        .and_then(|p| {
            points
                .filter_map(|(name, point)| Some((p.distance(point?), name)))
                .filter(|(d, _)| *d <= 6.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, name)| name.to_owned())
        })
        .or_else(|| spec.hovered.clone().filter(|name| spec.shown(name)))
}

/// A band with a line through it per category along `x`, as the web's `range` kind: the band at
/// 18% of its series' color from its low to its high, the line 1.5 wide through its middle, on a
/// value axis fitted to the figures.
pub(crate) fn range(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let (categories, series) = spread(spec);
    if categories.is_empty() {
        return;
    }
    let words = spec.wording();
    // a series the legend hides is left out, band and line, the others keeping their colors and
    // the value axis fitting them
    let shown: Vec<usize> = (0..series.len())
        .filter(|index| spec.shown(&series[*index].name))
        .collect();
    let scale = fitted(
        shown.iter().flat_map(|index| {
            let s = &series[*index];
            s.low.iter().chain(&s.middle).chain(&s.high).flatten().copied()
        }),
        height,
        spec.value_step(),
    );
    let tick = |v: f64| spec.tick(v, &spec.unit);
    let layout = Layout {
        edge: true,
        every: spec.label_every,
        ..Layout::new(&categories, scale, &tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    if let Some(i) = hovered {
        plot.guide(painter, t, i);
    }
    let near: Vec<(&str, Option<Pos2>)> = hovered.map_or_else(Vec::new, |i| {
        shown
            .iter()
            .map(|index| {
                let entry = &series[*index];
                (entry.name.as_str(), entry.middle[i].map(|v| plot.point(i, v)))
            })
            .collect()
    });
    let emphasized = emphasized_of(spec, s.pointer, near.into_iter());
    for &index in &shown {
        let entry = &series[index];
        let color = spec.color_of(t, &entry.name, index);
        let blur = Blur::of(&entry.name, emphasized.as_deref());
        draw_band(
            painter,
            &plot,
            &entry.low,
            &entry.high,
            spec.smooth,
            color.opacity(area_alpha(0.18, blur)),
        );
        let points = entry
            .middle
            .iter()
            .enumerate()
            .map(|(i, v)| v.map(|v| plot.point(i, v)))
            .collect();
        draw_line(
            painter,
            points,
            spec.smooth,
            Stroke::new(1.5, color.opacity(blur.line)),
            false,
        );
    }
    if let Some(i) = hovered {
        let rows: Vec<(Hsla, String, String)> = series
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.middle[i].is_some() && spec.shown(&entry.name))
            .map(|(index, entry)| {
                let value = format!(
                    "{} ({} {} {})",
                    spec.written(entry.middle[i]),
                    bare(spec, entry.low[i]),
                    words.to,
                    bare(spec, entry.high[i]),
                );
                (spec.color_of(t, &entry.name, index), entry.name.clone(), value)
            })
            .collect();
        s.tip(&categories[i], rows.into_iter().map(TipRow::from).collect());
    }
}

/// One fan, as the web's `Fan`.
pub(crate) struct Fan {
    pub name: String,
    pub median: Figures,
    /// The median as drawn: from the last history figure before the forecast where it is bridged.
    pub line: Figures,
    pub bands: Vec<(String, Figures, Figures)>,
    pub history: Figures,
    pub points: Figures,
}

/// A band's name, as the web's `bandLabel`: its own label, or its fields' figures, `10-90` for `q10`
/// and `q90`, or the fields where they have none.
pub(crate) fn band_label(band: &ChartBand) -> String {
    if let Some(label) = &band.label {
        return label.clone();
    }
    // the run of digits (with a fraction) the field ends in
    let figure = |field: &str| {
        let digits = field.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        let tail = &field[digits.len()..];
        let tail = tail.trim_start_matches('.');
        (!tail.is_empty() && tail.chars().next().is_some_and(|c| c.is_ascii_digit())).then(|| tail.to_owned())
    };
    match (figure(&band.low), figure(&band.high)) {
        (Some(low), Some(high)) => format!("{low}-{high}"),
        _ => format!("{}-{}", band.low, band.high),
    }
}

/// The rows shaped as fans along `x`, as the web's `fanShape`: one per label of `series`, or one.
pub(crate) fn fan_shape(spec: &ChartSpec) -> (Vec<String>, Vec<Fan>) {
    let (Some(x), Some(median)) = (spec.x.as_deref(), spec.y.first()) else {
        return (Vec::new(), Vec::new());
    };
    let categories = spec.distinct(x, spec.order.as_deref());
    let names: Vec<String> = match &spec.series {
        None => vec![median.clone()],
        Some(series) => spec.distinct(series, spec.series_order.as_deref()),
    };
    let nothing = || vec![None; categories.len()];
    let read = |field: Option<&String>| -> Vec<Figures> {
        let Some(field) = field else {
            return names.iter().map(|_| nothing()).collect();
        };
        let data = kept_pivot(
            &spec.rows,
            &PivotSpec {
                rows: &spec.rows,
                x,
                y: std::slice::from_ref(field),
                series: spec.series.as_deref(),
                aggregate: &spec.aggregate,
                order: spec.order.as_deref(),
                series_order: spec.series_order.as_deref(),
                count: None,
            },
        );
        (0..names.len())
            .map(|index| data.series.get(index).map_or_else(nothing, |s| s.values.clone()))
            .collect()
    };
    let medians = read(Some(median));
    let bands: Vec<(String, Vec<Figures>, Vec<Figures>)> = spec
        .bands
        .iter()
        .map(|band| (band_label(band), read(Some(&band.low)), read(Some(&band.high))))
        .collect();
    let histories = read(spec.history.as_ref());
    let points = read(spec.points.as_ref());
    let fans = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let forecast = |at: usize| {
                medians[index][at].is_some()
                    || bands
                        .iter()
                        .any(|(_, low, high)| low[index][at].is_some() || high[index][at].is_some())
            };
            let start = (0..categories.len()).find(|at| forecast(*at));
            let before = |at: usize| start.is_none_or(|start| at < start);
            let joint = match start {
                Some(start) if spec.history.is_some() && spec.bridge != Some(false) && start >= 1 => {
                    histories[index][start - 1]
                }
                _ => None,
            };
            let line = medians[index]
                .iter()
                .enumerate()
                .map(|(at, value)| match (start, joint) {
                    (Some(start), Some(joint)) if at + 1 == start && medians[index][start].is_some() => Some(joint),
                    _ => *value,
                })
                .collect();
            Fan {
                name: name.clone(),
                median: medians[index].clone(),
                line,
                bands: bands
                    .iter()
                    .map(|(label, low, high)| (label.clone(), low[index].clone(), high[index].clone()))
                    .collect(),
                history: if spec.history.is_none() {
                    nothing()
                } else {
                    histories[index]
                        .iter()
                        .enumerate()
                        .map(|(at, v)| if before(at) { *v } else { None })
                        .collect()
                },
                points: if spec.history.is_none() {
                    points[index].clone()
                } else {
                    points[index]
                        .iter()
                        .enumerate()
                        .map(|(at, v)| if before(at) { None } else { *v })
                        .collect()
                },
            }
        })
        .collect();
    (categories, fans)
}

/// A fan's band's opacity: deeper inward.
fn band_opacity(index: usize, count: usize) -> f32 {
    0.12 + 0.1 * index as f32 / count.saturating_sub(1).max(1) as f32
}

/// The color a single fan is drawn in: `colors`' token for it, the palette's first or the theme's.
fn fan_token<'a>(spec: &'a ChartSpec, name: &str) -> &'a str {
    spec.colors
        .iter()
        .find(|(one, _)| one == name)
        .map(|(_, token)| token.as_str())
        .or_else(|| spec.palette_token(0))
        .unwrap_or(SERIES_ORDER[0])
}

/// The names a fan's parts go by in the legend, as the web's `partNames`: one fan's median and
/// bands by their words and labels, or each fan's by its series; the truth by its word.
struct PartNames<'a> {
    median: &'a str,
    several: bool,
    fan: &'a str,
    observed: &'a str,
}

impl<'a> PartNames<'a> {
    fn of(spec: &'a ChartSpec, fan: &'a Fan) -> Self {
        Self {
            median: &spec.wording().median,
            several: spec.series.is_some(),
            fan: &fan.name,
            observed: &spec.wording().observed,
        }
    }

    fn median(&self) -> &'a str {
        if self.several { self.fan } else { self.median }
    }

    fn band(&self, label: &'a str) -> &'a str {
        if self.several { self.fan } else { label }
    }
}

/// A fan chart's legend, as the web's `fanLegend`: one fan's median, bands and truth, or each fan
/// by its series and the truth once.
pub(crate) fn fan_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    let words = spec.wording();
    let (_, fans) = fan_shape(spec);
    let observed = (spec.points.is_some() || spec.history.is_some()).then(|| LegendItem {
        key: words.observed.clone(),
        label: words.observed.clone(),
        color: t.color("foreground"),
        values: Vec::new(),
    });
    if spec.series.is_some() {
        let mut items: Vec<LegendItem> = fans
            .iter()
            .enumerate()
            .map(|(index, fan)| LegendItem {
                key: fan.name.clone(),
                label: fan.name.clone(),
                color: spec.color_of(t, &fan.name, index),
                values: fan.median.clone(),
            })
            .collect();
        items.extend(observed);
        return items;
    }
    let Some(fan) = fans.first() else {
        return observed.into_iter().collect();
    };
    let color = token_color(t, fan_token(spec, &fan.name));
    let count = fan.bands.len();
    let mut items = vec![LegendItem {
        key: words.median.clone(),
        label: words.median.clone(),
        color,
        values: fan.median.clone(),
    }];
    for (at, (label, _, _)) in fan.bands.iter().enumerate() {
        let mix = (24.0 + 24.0 * at as f32 / count.saturating_sub(1).max(1) as f32).round() / 100.0;
        items.push(LegendItem {
            key: label.clone(),
            label: label.clone(),
            color: mix_oklab(color, t.color("card"), mix),
            values: Vec::new(),
        });
    }
    if let Some(mut truth) = observed {
        truth.values = fan.history.iter().zip(&fan.points).map(|(h, p)| h.or(*p)).collect();
        items.push(truth);
    }
    items
}

/// A fan chart's tooltip rows at one category, as the web's `fanTooltip`.
fn fan_rows(
    t: &Tokens,
    spec: &ChartSpec,
    words: &ChartWords,
    fans: &[Fan],
    index: usize,
) -> Vec<(Hsla, String, String)> {
    let several = spec.series.is_some();
    let none = transparent_black();
    let mut rows = Vec::new();
    for (at, fan) in fans.iter().enumerate() {
        // what the legend hides is left out, as the web's `fanTooltip`
        let names = PartNames::of(spec, fan);
        let color = if several {
            spec.color_of(t, &fan.name, at)
        } else {
            token_color(t, fan_token(spec, &fan.name))
        };
        let median = fan.median[index];
        let truth = fan.history[index].or(fan.points[index]);
        if several && spec.shown(&fan.name) && (median.is_some() || truth.is_some()) {
            rows.push((color, fan.name.clone(), spec.written(median)));
        }
        if !several && spec.shown(names.median()) && median.is_some() {
            rows.push((color, words.median.clone(), spec.written(median)));
        }
        for (label, low, high) in &fan.bands {
            if !spec.shown(names.band(label)) {
                continue;
            }
            if let (Some(low), Some(high)) = (low[index], high[index]) {
                let value = format!("{} {} {}", bare(spec, Some(low)), words.to, spec.written(Some(high)));
                rows.push((none, label.clone(), value));
            }
        }
        if let Some(truth) = truth.filter(|_| spec.shown(names.observed)) {
            let swatch = if several { none } else { t.color("foreground") };
            rows.push((swatch, words.observed.clone(), spec.written(Some(truth))));
        }
    }
    rows
}

/// A forecast against the truth along `x`, as the web's `fan` kind: per fan, `bands` from the
/// outermost in as nested bands deepening inward in its color (12% to 22%), the median 2 wide
/// through them, `history` a solid line 1.5 wide in the foreground before the forecast starts,
/// the median bridged from its last figure, and `points` as dots 7 across in the foreground; on a
/// value axis fitted to the figures.
pub(crate) fn fan(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let (categories, fans) = fan_shape(spec);
    if categories.is_empty() {
        return;
    }
    let words = spec.wording();
    // a part the legend hides is left out, the value axis fitting what is left
    let figures = fans.iter().flat_map(|fan| {
        let names = PartNames::of(spec, fan);
        let line = spec.shown(names.median()).then_some(&fan.line);
        let truth = spec
            .shown(names.observed)
            .then(|| fan.history.iter().chain(&fan.points));
        let bands = fan
            .bands
            .iter()
            .filter(move |(label, _, _)| spec.shown(names.band(label)))
            .flat_map(|(_, low, high)| low.iter().chain(high));
        line.into_iter()
            .flatten()
            .chain(truth.into_iter().flatten())
            .chain(bands)
            .flatten()
            .copied()
    });
    let targets = spec.targets.iter().map(|target| target.value);
    let scale = fitted(figures.chain(targets), height, spec.value_step());
    let tick = |v: f64| spec.tick(v, &spec.unit);
    let downs = spec.downs(t, &categories);
    let layout = Layout {
        edge: true,
        top: mark_room(t, &downs),
        every: spec.label_every,
        ..Layout::new(&categories, scale, &tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    if let Some(i) = hovered {
        plot.guide(painter, t, i);
    }
    let several = spec.series.is_some();
    let foreground = t.color("foreground");
    let line_of = |values: &Figures| -> Vec<Option<Pos2>> {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| v.map(|v| plot.point(i, v)))
            .collect()
    };
    // a median's point near the pointer emphasizes its part, else the legend's hovered entry does
    let near: Vec<(&str, Option<Pos2>)> = hovered.map_or_else(Vec::new, |i| {
        fans.iter()
            .map(|fan| (PartNames::of(spec, fan).median(), fan.line[i].map(|v| plot.point(i, v))))
            .filter(|(name, _)| spec.shown(name))
            .collect()
    });
    let emphasized = emphasized_of(spec, s.pointer, near.into_iter());
    let blur = |name: &str| Blur::of(name, emphasized.as_deref());
    for (index, fan) in fans.iter().enumerate() {
        let names = PartNames::of(spec, fan);
        let color = if several {
            spec.color_of(t, &fan.name, index)
        } else {
            token_color(t, fan_token(spec, &fan.name))
        };
        let count = fan.bands.len();
        for (at, (label, low, high)) in fan.bands.iter().enumerate() {
            let name = names.band(label);
            if !spec.shown(name) {
                continue;
            }
            draw_band(
                painter,
                &plot,
                low,
                high,
                spec.smooth,
                color.opacity(area_alpha(band_opacity(at, count), blur(name))),
            );
        }
        if spec.shown(names.median()) {
            let stroke = Stroke::new(2.0, color.opacity(blur(names.median()).line));
            draw_line(painter, line_of(&fan.line), spec.smooth, stroke, false);
        }
        if !spec.shown(names.observed) {
            continue;
        }
        let truth = blur(names.observed);
        if spec.history.is_some() {
            draw_line(
                painter,
                line_of(&fan.history),
                spec.smooth,
                Stroke::new(1.5, foreground.opacity(truth.line)),
                false,
            );
        }
        let edge = if several {
            Stroke::new(2.0, color.opacity(truth.mark))
        } else {
            Stroke::new(1.0, t.color("card").opacity(truth.mark))
        };
        for (i, value) in fan.points.iter().enumerate() {
            if let Some(value) = value {
                painter.circle(plot.point(i, *value), 3.5, foreground.opacity(truth.mark), edge);
            }
        }
    }
    draw_across(painter, t, plot.rect, &spec.across(t), |v| Some(plot.value(v)), tick);
    draw_down(painter, t, plot.rect, &downs, |i| plot.at(i));
    if let Some(i) = hovered {
        s.tip(
            &categories[i],
            fan_rows(t, spec, words, &fans, i)
                .into_iter()
                .map(TipRow::from)
                .collect(),
        );
    }
}

/// A label's time in seconds, where it starts with a day, and has perhaps a time of the day after it.
fn moment_of(label: &str) -> Option<f64> {
    let day = f64::from(day_of(label)?.0) * 86_400.0;
    let clock = label.get(11..).unwrap_or_default();
    let mut parts = clock.split(|c: char| !c.is_ascii_digit()).map(str::parse::<u32>);
    let mut next = |most: u32| parts.next().and_then(Result::ok).filter(|part| *part <= most);
    let (hour, minute) = (next(24), next(59));
    let (Some(hour), Some(minute)) = (hour, minute) else {
        return Some(day);
    };
    let second = if clock.get(5..6) == Some(":") { next(60) } else { None };
    Some(day + f64::from(hour * 3600 + minute * 60 + second.unwrap_or(0)))
}

/// The times of a stream's categories, when each one is a time. The categories are then put in the
/// order of time, as a time axis has them.
fn in_time(data: &mut crate::data::Pivot) -> Option<Vec<f64>> {
    let times: Vec<f64> = data.categories.iter().map(|c| moment_of(c)).collect::<Option<_>>()?;
    let mut order: Vec<usize> = (0..times.len()).collect();
    order.sort_by(|a, b| times[*a].total_cmp(&times[*b]));
    data.categories = order.iter().map(|i| data.categories[*i].clone()).collect();
    for series in &mut data.series {
        series.values = order.iter().map(|i| series.values.get(*i).copied().flatten()).collect();
    }
    Some(order.into_iter().map(|i| times[i]).collect())
}

/// The rows as a stream's categories and series, as the web's `stream` pivots them.
fn stream_data(spec: &ChartSpec) -> Option<crate::data::Pivot> {
    let x = spec.x.as_deref()?;
    Some(kept_pivot(
        &spec.rows,
        &PivotSpec {
            rows: &spec.rows,
            x,
            y: &spec.y,
            series: spec.series.as_deref(),
            aggregate: &spec.aggregate,
            order: spec.order.as_deref(),
            series_order: spec.series_order.as_deref(),
            count: Some(&spec.wording().count),
        },
    ))
}

/// A stream, as the web's `stream` kind (ECharts' theme river): each series a band flowing along
/// `x`, stacked about a middle line so the whole swells and thins with the total, 4% clear of the
/// room's top and foot, smooth through each category; `x` along an axis 8 in at the start and 12
/// at the end with 22 under it for its labels, its days placed by their dates when every category
/// is one. Under the pointer the band there is emphasized and the others faded to a quarter.
pub(crate) fn stream(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let Some(mut data) = stream_data(spec) else {
        return;
    };
    let times = in_time(&mut data);
    let count = data.categories.len();
    if count == 0 {
        return;
    }
    let painter = &s.painter;
    let font = axis_font(t);
    let ink = t.color("muted-foreground");
    let axis = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top() + 8.0),
        pos2(rect.right() - 12.0, rect.bottom() - 22.0),
    );
    let xs: Vec<f32> = match &times {
        Some(times) if times[count - 1] > times[0] => {
            let (first, span) = (times[0], times[count - 1] - times[0]);
            times
                .iter()
                .map(|time| axis.left() + ((time - first) / span) as f32 * axis.width())
                .collect()
        }
        _ => (0..count)
            .map(|i| axis.left() + axis.width() * i as f32 / count.saturating_sub(1).max(1) as f32)
            .collect(),
    };
    for x in &xs {
        s.stop(pos2(*x, axis.center().y));
    }
    let grid = Stroke::new(1.0, grid_color(t));
    // the labels as many as fit, a split line at each
    let mut last_end = f32::NEG_INFINITY;
    for (i, name) in data.categories.iter().enumerate() {
        let galley = painter.layout(name.clone(), &font);
        // a label wider than the axis starts at its start
        let left = (xs[i] - galley.size().x / 2.0)
            .min(axis.right() - galley.size().x)
            .max(axis.left());
        if left > last_end + 8.0 {
            painter.vline(xs[i], axis.y_range(), grid);
            painter.galley(pos2(left, axis.bottom() + 6.0), galley.clone(), ink);
            last_end = left + galley.size().x;
        }
    }
    painter.hline(axis.x_range(), axis.bottom(), Stroke::new(1.0, t.color("border")));
    // the river 4% clear of the axis' top and foot, each category's stack centered on the middle
    let river = axis.shrink2(vec2(0.0, axis.height() * 0.04));
    let value = |s: &Series, i: usize| s.values.get(i).copied().flatten().unwrap_or(0.0).max(0.0);
    // a series the legend hides is left out and the river flows without it, the others keeping
    // their colors
    let shown: Vec<usize> = (0..data.series.len())
        .filter(|index| spec.shown(&data.series[*index].name))
        .collect();
    let sums: Vec<f64> = (0..count)
        .map(|i| shown.iter().map(|index| value(&data.series[*index], i)).sum())
        .collect();
    let most = sums.iter().copied().fold(0.0, f64::max);
    if most <= 0.0 {
        return;
    }
    let ky = river.height() as f64 / most;
    let mut floors: Vec<f64> = sums.iter().map(|sum| (most - sum) / 2.0).collect();
    let mut layers: Vec<(Vec<Pos2>, Vec<Pos2>)> = Vec::new();
    for series in shown.iter().map(|index| &data.series[*index]) {
        let mut lower = Vec::with_capacity(count);
        let mut upper = Vec::with_capacity(count);
        for i in 0..count {
            let from = floors[i];
            let to = from + value(series, i);
            floors[i] = to;
            lower.push(pos2(xs[i], river.top() + (from * ky) as f32));
            upper.push(pos2(xs[i], river.top() + (to * ky) as f32));
        }
        layers.push((smooth(&lower), smooth(&upper)));
    }
    let pointer = s.pointer.filter(|p| axis.expand2(vec2(4.0, 0.0)).contains(*p));
    let nearest = pointer.map(|p| {
        (0..count)
            .min_by(|a, b| (xs[*a] - p.x).abs().total_cmp(&(xs[*b] - p.x).abs()))
            .unwrap_or(0)
    });
    // the band under the pointer: the one whose edges hold it where it is across
    let over = pointer.and_then(|p| {
        layers.iter().position(|(lower, upper)| {
            let at = lower.iter().position(|q| q.x >= p.x).unwrap_or(lower.len() - 1);
            let (a, b) = (lower[at].y, upper[at].y);
            p.y >= a.min(b) && p.y <= a.max(b)
        })
    });
    // the band under the pointer is emphasized, else the legend's hovered entry, the others faded
    let emphasized = over
        .map(|at| data.series[shown[at]].name.clone())
        .or_else(|| spec.hovered.clone().filter(|name| spec.shown(name)));
    for (&index, (lower, upper)) in shown.iter().zip(&layers) {
        let name = &data.series[index].name;
        let color = spec
            .color_of(t, name, index)
            .opacity(Blur::of(name, emphasized.as_deref()).mark);
        fill_between(painter, upper, lower, color);
    }
    if let Some(i) = nearest {
        painter.dashed(
            &[pos2(xs[i], axis.top()), pos2(xs[i], axis.bottom())],
            Stroke::new(1.0, ink),
            4.0,
            4.0,
        );
        let rows: Vec<(Hsla, String, String)> = data
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| spec.shown(&s.name))
            .map(|(index, s)| {
                (
                    spec.color_of(t, &s.name, index),
                    s.name.clone(),
                    spec.written(Some(s.values.get(i).copied().flatten().unwrap_or(0.0))),
                )
            })
            .collect();
        s.tip(&data.categories[i], rows.into_iter().map(TipRow::from).collect());
    }
}

/// How a two-axis chart draws the `index`th series: as `layers` names it, or the first as bars on
/// the left and the rest as a line on the right.
fn layer_of(spec: &ChartSpec, name: &str, index: usize) -> (LayerMark, AxisSide) {
    let own = spec.layers.iter().find(|(one, _)| one == name).map(|(_, layer)| *layer);
    let first = index == 0;
    (
        own.and_then(|l| l.mark)
            .unwrap_or(if first { LayerMark::Bar } else { LayerMark::Line }),
        own.and_then(|l| l.axis)
            .unwrap_or(if first { AxisSide::Left } else { AxisSide::Right }),
    )
}

/// A two-axis chart's series: with `series`, each label of it a series of the first `y`; else a
/// series per `y` field.
fn dual_data(spec: &ChartSpec) -> Option<crate::data::Pivot> {
    let x = spec.x.as_deref()?;
    Some(kept_pivot(
        &spec.rows,
        &PivotSpec {
            rows: &spec.rows,
            x,
            y: &spec.y,
            series: spec.series.as_deref(),
            aggregate: &spec.aggregate,
            order: spec.order.as_deref(),
            series_order: spec.series_order.as_deref(),
            count: Some(&spec.wording().count),
        },
    ))
}

/// One value axis of a two-axis chart as it writes its figures.
struct Side {
    name: Option<String>,
    unit: String,
    format: Option<Format>,
}

impl Side {
    fn of(spec: &ChartSpec, own: Option<&ChartAxis>, name: Option<String>) -> Self {
        Self {
            name: own.and_then(|a| a.name.clone()).or(name),
            unit: own.and_then(|a| a.unit.clone()).unwrap_or_else(|| spec.unit.clone()),
            format: own.and_then(|a| a.format.clone()),
        }
    }

    fn tick(&self, spec: &ChartSpec, value: f64) -> String {
        match &self.format {
            Some(format) => compact_written(&format(value), value, spec.tongue()),
            None => spec.tick(value, &self.unit),
        }
    }

    fn write(&self, spec: &ChartSpec, value: f64) -> String {
        match &self.format {
            Some(format) => format(value),
            None => format!("{}{}", spec.written_bare(value), self.unit),
        }
    }
}

/// Bars and lines over the same categories on a value axis each side, as the web's `dual` kind:
/// with two `y` fields the first as bars on the left and the second as a line on the right, or as
/// `layers` says; each axis named, written and ranged by its `ChartAxis`, the right one's ticks
/// lined up with the left's and drawing no lines across. Bars stack by `stack`, 28% of the band
/// apart and at most 32 wide; a line is 2 wide with its points 5 across edged in the card, or a
/// thin dashed reference with none.
pub(crate) fn dual(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let Some(data) = dual_data(spec) else {
        return;
    };
    if data.categories.is_empty() || data.series.is_empty() {
        return;
    }
    let by_series = spec.series.is_some();
    let layers: Vec<(LayerMark, AxisSide)> = data
        .series
        .iter()
        .enumerate()
        .map(|(index, s)| layer_of(spec, &s.name, index))
        .collect();
    let two = layers.iter().any(|l| l.1 == AxisSide::Right);
    let right_of = |index: usize| two && layers[index].1 == AxisSide::Right;
    let first_on = |side: AxisSide| layers.iter().position(|l| l.1 == side);
    let named = |side: AxisSide| {
        (!by_series)
            .then(|| first_on(side).map(|at| data.series[at].name.clone()))
            .flatten()
    };
    let sides = [
        Side::of(spec, spec.left_axis.as_ref(), named(AxisSide::Left)),
        Side::of(spec, spec.right_axis.as_ref(), named(AxisSide::Right)),
    ];
    let side_of = |index: usize| &sides[usize::from(right_of(index))];
    let groups: Vec<Option<&str>> = (data.series.iter().zip(&layers))
        .map(|(s, layer)| (layer.0 == LayerMark::Bar).then(|| spec.stack_of(&s.name)).flatten())
        .collect();
    let stacked = groups.iter().any(Option::is_some);
    let count = data.categories.len();
    // a series the legend hides is left out, the others keeping their colors, layers and sides,
    // and each axis fitting what is left on it
    let shown = |index: usize| spec.shown(&data.series[index].name);
    // each axis' figures: bars stacked where they stack, so its range holds every stack
    let reach = |right: bool| -> Vec<f64> {
        let mut out = Vec::new();
        for i in 0..count {
            let mut tops: HashMap<&str, (f64, f64)> = HashMap::new();
            for (index, s) in data.series.iter().enumerate() {
                if right_of(index) != right || !shown(index) {
                    continue;
                }
                let Some(v) = s.values[i] else { continue };
                if let Some(group) = groups[index] {
                    let (up, down) = tops.entry(group).or_default();
                    let end = if v >= 0.0 { up } else { down };
                    *end += v;
                    out.push(*end);
                } else {
                    out.push(v);
                }
            }
        }
        out
    };
    let own_range = |axis: Option<&ChartAxis>| (axis.and_then(|a| a.min), axis.and_then(|a| a.max));
    let (left_min, left_max) = own_range(spec.left_axis.as_ref());
    let (low, high) = extent(&reach(false)).unwrap_or((0.0, 1.0));
    // each axis' least step its own, else the spec's
    let left = Scale::new(
        low,
        high,
        false,
        4,
        (left_min, left_max),
        spec.least_step(spec.left_axis.as_ref()),
    );
    let right = two.then(|| {
        let (min, max) = own_range(spec.right_axis.as_ref());
        let (low, high) = extent(&reach(true)).unwrap_or((0.0, 1.0));
        let least = spec.least_step(spec.right_axis.as_ref());
        if min.is_none() && max.is_none() {
            Scale::aligned(low, high, left.ticks().len().saturating_sub(1), least)
        } else {
            Scale::new(low, high, false, 4, (min, max), least)
        }
    });
    let left_tick = |v: f64| sides[0].tick(spec, v);
    let right_tick = |v: f64| sides[1].tick(spec, v);
    let layout = Layout {
        right: right.map(|scale| (scale, &right_tick as &dyn Fn(f64) -> String)),
        names: (
            sides[0].name.as_deref(),
            if two { sides[1].name.as_deref() } else { None },
        ),
        every: spec.label_every,
        ..Layout::new(&data.categories, left, &left_tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    let any_bar = layers.iter().any(|l| l.0 == LayerMark::Bar);
    if let Some(i) = hovered {
        if any_bar {
            plot.shade(painter, t, i);
        } else {
            plot.guide(painter, t, i);
        }
    }
    let value_at = |index: usize, v: f64| {
        if right_of(index) {
            plot.right_value(v)
        } else {
            plot.value(v)
        }
    };
    // the bars: side by side 30% of a bar apart, each stack one bar, in 72% of the band
    let bars: Vec<usize> = (0..data.series.len())
        .filter(|index| layers[*index].0 == LayerMark::Bar && shown(*index))
        .collect();
    let mut places: Vec<usize> = Vec::with_capacity(bars.len());
    let mut columns = 0;
    for (at, index) in bars.iter().enumerate() {
        let group = groups[*index];
        let first = group.and_then(|_| bars[..at].iter().position(|earlier| groups[*earlier] == group));
        places.push(first.map_or(columns, |first| places[first]));
        columns += usize::from(first.is_none());
    }
    let columns = columns.max(1);
    let room = plot.band() * 0.72;
    let width = (room / (columns as f32 + 0.3 * (columns as f32 - 1.0))).min(32.0);
    let corner = mark_corner(t);
    let card = t.color("card");
    let mut drawn: Vec<(Rect, Corner, usize)> = Vec::new();
    for i in 0..count {
        let mut tops: HashMap<&str, (f64, f64)> = HashMap::new();
        for (order, index) in bars.iter().copied().enumerate() {
            let Some(v) = data.series[index].values[i] else {
                continue;
            };
            let group = groups[index];
            let (from, to) = if let Some(group) = group {
                let (up, down) = tops.entry(group).or_default();
                let base = if v >= 0.0 { up } else { down };
                let from = *base;
                *base += v;
                (from, *base)
            } else {
                (0.0, v)
            };
            let total = columns as f32 * width + (columns as f32 - 1.0) * 0.3 * width;
            let shift = -total / 2.0 + width / 2.0 + places[order] as f32 * width * 1.3;
            let rect = plot.bar(i, shift, width, value_at(index, from), value_at(index, to));
            // a bar ends its stack where no later bar of the stack lies past it on its side
            let ends = group.is_none()
                || !bars[order + 1..].iter().any(|later| {
                    groups[*later] == group
                        && data.series[*later].values[i].is_some_and(|w| w != 0.0 && (w >= 0.0) == (v >= 0.0))
                });
            let round = if ends && v != 0.0 {
                if v >= 0.0 { corner.top() } else { corner.bottom() }
            } else {
                Corner::ZERO
            };
            drawn.push((rect, round, index));
        }
    }
    let line_points = |index: usize| -> Vec<Option<Pos2>> {
        data.series[index]
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| v.map(|v| pos2(plot.at(i), value_at(index, v))))
            .collect()
    };
    // the bar under the pointer, or a line's point near it, emphasizes its series, else the
    // legend's hovered entry does
    let pointer = s.pointer;
    let near: Vec<(&str, Option<Pos2>)> = hovered.map_or_else(Vec::new, |i| {
        (0..data.series.len())
            .filter(|index| layers[*index].0 == LayerMark::Line && shown(*index))
            .map(|index| (data.series[index].name.as_str(), line_points(index)[i]))
            .collect()
    });
    let emphasized = pointer
        .and_then(|p| drawn.iter().find(|(rect, _, _)| rect.contains(p)))
        .map(|(_, _, index)| data.series[*index].name.clone())
        .or_else(|| emphasized_of(spec, pointer, near.into_iter()));
    let blur = |index: usize| Blur::of(&data.series[index].name, emphasized.as_deref());
    for (rect, round, index) in drawn {
        let color = spec
            .color_of(t, &data.series[index].name, index)
            .opacity(blur(index).mark);
        let edge = if stacked {
            Stroke::new(1.0, card)
        } else {
            Stroke::none()
        };
        painter.rect(rect, round, color, edge);
    }
    for (index, s) in data.series.iter().enumerate() {
        if layers[index].0 != LayerMark::Line || !shown(index) {
            continue;
        }
        let color = spec.color_of(t, &s.name, index);
        let blur = blur(index);
        let dashed = spec.dashed.contains(&s.name);
        let points = line_points(index);
        let stroke = Stroke::new(if dashed { 1.25 } else { 2.0 }, color.opacity(blur.line));
        draw_line(painter, points.clone(), spec.smooth, stroke, dashed);
        if !dashed {
            // a point 5 across in its color, edged 1 wide in the card
            for point in points.into_iter().flatten() {
                painter.circle_filled(point, 3.0, card.opacity(blur.mark));
                painter.circle_filled(point, 2.0, color.opacity(blur.mark));
            }
        }
    }
    if let Some(i) = hovered {
        let rows: Vec<(Hsla, String, String)> = data
            .series
            .iter()
            .enumerate()
            .filter(|(index, _)| shown(*index))
            .filter_map(|(index, s)| {
                let v = s.values[i]?;
                Some((
                    spec.color_of(t, &s.name, index),
                    s.name.clone(),
                    side_of(index).write(spec, v),
                ))
            })
            .collect();
        s.tip(&data.categories[i], rows.into_iter().map(TipRow::from).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Cell, Row};

    #[test]
    fn a_band_is_named_by_its_fields_figures() {
        assert_eq!(band_label(&ChartBand::new("q10", "q90")), "10-90");
        assert_eq!(band_label(&ChartBand::new("p2.5", "p97.5")), "2.5-97.5");
        assert_eq!(band_label(&ChartBand::new("low", "high")), "low-high");
        assert_eq!(band_label(&ChartBand::new("q10", "q90").label("Likely")), "Likely");
    }

    #[test]
    fn a_fans_parts_go_by_their_words_or_by_its_series() {
        let fan = Fan {
            name: "harbor".to_owned(),
            median: Vec::new(),
            line: Vec::new(),
            bands: Vec::new(),
            history: Vec::new(),
            points: Vec::new(),
        };
        let one = ChartSpec::new(Vec::new());
        let names = PartNames::of(&one, &fan);
        assert_eq!(names.median(), "Median");
        assert_eq!(names.band("Likely"), "Likely");
        let several = ChartSpec::new(Vec::new()).series("project");
        let names = PartNames::of(&several, &fan);
        assert_eq!(names.median(), "harbor");
        assert_eq!(names.band("Likely"), "harbor");
        assert_eq!(names.observed, "Observed");
        assert_eq!(area_alpha(0.18, Blur::NONE), 0.18);
        assert_eq!(area_alpha(0.18, Blur::BLURRED), 0.04);
    }

    #[test]
    fn percentiles_of_many_rows_are_read_once() {
        let row = |at: usize| {
            let (day, project) = (["Mon", "Tue"][at % 2], ["harbor", "juniper"][at / 2 % 2]);
            let took = if at == 0 {
                Cell::Null
            } else {
                Cell::Number((at / 4) as f64)
            };
            Row::of([("day", day.into()), ("project", project.into()), ("took", took)])
        };
        let of = |count: usize| {
            let rows: Vec<Row> = (0..count).map(row).collect();
            ChartSpec::new(rows).x("day").y("took").series("project")
        };
        let spec = of(4004);
        let (days, series) = spread(&spec);
        assert_eq!(days, ["Mon", "Tue"]);
        assert_eq!(
            (series[0].name.as_str(), series[1].name.as_str()),
            ("harbor", "juniper")
        );
        // from 0 to 1000, but the first of harbor's Mondays, which has no figure
        assert_eq!(series[0].low, [Some(100.9), Some(100.0)]);
        assert_eq!(series[1].middle, [Some(500.0), Some(500.0)]);
        assert_eq!(spread(&spec).1, series);
        assert_eq!(SPREADS.with_borrow(Vec::len), 1);
        // few rows are read each time, and alike
        let few = spread(&of(44)).1;
        assert_eq!(few[1].high, [Some(9.0), Some(9.0)]);
        assert_eq!(SPREADS.with_borrow(Vec::len), 1);
    }

    #[test]
    fn gaps_part_the_runs() {
        let p = Some(pos2(0.0, 0.0));
        assert_eq!(runs([p, p, None, None, p]).len(), 2);
        assert!(runs([None]).is_empty());
    }

    #[test]
    fn a_stream_puts_its_times_in_order() {
        let row = |(at, day): (usize, &&str)| Row::of([("day", (*day).into()), ("runs", Cell::Number(at as f64))]);
        let of = |days: &[&str]| {
            let rows: Vec<Row> = days.iter().enumerate().map(row).collect();
            let mut data = stream_data(&ChartSpec::new(rows).x("day").y("runs")).expect("a stream");
            let times = in_time(&mut data);
            (times, data)
        };
        let (times, data) = of(&["2026-01-10", "2026-01-01", "2026-01-03"]);
        let times = times.expect("times");
        assert_eq!(data.categories, ["2026-01-01", "2026-01-03", "2026-01-10"]);
        assert_eq!(data.series[0].values, [Some(1.0), Some(2.0), Some(0.0)]);
        assert_eq!((times[1] - times[0], times[2] - times[0]), (172_800.0, 777_600.0));
        // the times of one day are apart too
        let (times, _) = of(&["2026-01-01T06:00", "2026-01-01 12:30:15", "2026-01-01T18:00Z"]);
        let times = times.expect("times");
        assert_eq!((times[1] - times[0], times[2] - times[0]), (23_415.0, 43_200.0));
        assert!(of(&["2026-01-01", "later"]).0.is_none());
    }
}

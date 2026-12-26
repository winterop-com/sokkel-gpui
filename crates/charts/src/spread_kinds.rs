//! The kinds for a distribution, a running total, stages, or a figure against its bands. They
//! follow the `histogram`, `boxplot`, `waterfall`, `funnel` and `bullet` kinds of sokkel-ui, with
//! their legends. Each reads its rows through [`crate::data`] and draws on the shared axes of
//! [`crate::axis`].

use gpui::{Hsla, transparent_black};
use sokkel_gpui::Tokens;
use sokkel_gpui::numbers::number_to;

use crate::axis::{self, Layout, Scale, nice_ceil, nice_step};
use crate::data::{
    PivotSpec, Series, as_shares, extent, format_number_in, format_tick_in, format_value_in, places, quantile,
};
use crate::kept::{kept_pivot, labels, numbers};
use crate::legend::LegendItem;
use crate::look::{Blur, ChartStep, SERIES_ORDER, axis_font, mark_corner, mix_oklab, token_color};
use crate::pen::{Corner, Face, Rect, Stroke, pos2};
use crate::sheet::{Sheet, TipRow};
use crate::spec::{ChartSpec, HistogramBins, Stack};
use crate::ticks::steps_for;

/// The distribution of some values, as `spreadOf` on the web. It has the quartiles, the median, the
/// farthest values within one and a half box heights, the values outside them, and the count.
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    pub low: f64,
    pub lower: f64,
    pub median: f64,
    pub upper: f64,
    pub high: f64,
    pub outliers: Vec<f64>,
    pub count: usize,
}

/// The distribution of the finite numbers in `values`, or `None` when there are none, as `spreadOf`
/// on the web.
pub fn spread_of(values: &[f64]) -> Option<Spread> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    let lower = quantile(&sorted, 0.25)?;
    let median = quantile(&sorted, 0.5)?;
    let upper = quantile(&sorted, 0.75)?;
    let reach = (upper - lower) * 1.5;
    let inside: Vec<f64> = sorted
        .iter()
        .copied()
        .filter(|v| *v >= lower - reach && *v <= upper + reach)
        .collect();
    Some(Spread {
        low: inside[0],
        lower,
        median,
        upper,
        high: inside[inside.len() - 1],
        outliers: sorted
            .iter()
            .copied()
            .filter(|v| *v < lower - reach || *v > upper + reach)
            .collect(),
        count: sorted.len(),
    })
}

/// The most bins a histogram cuts, however narrow a width asks them, as the web's `MOST_BINS`.
const MOST_BINS: f64 = 1000.0;

/// Equal bins over a range of numbers, as the web's `Bins`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bins {
    pub start: f64,
    pub width: f64,
    pub count: usize,
}

/// Bins for `values` on nice edges, as the web's `binsFor`: about `how`'s count (one more than the
/// base-2 log of how many values there are, from 5 to 30, by default), or each `how`'s width.
pub(crate) fn bins_for(values: &[f64], how: Option<HistogramBins>) -> Bins {
    if let Some(HistogramBins::Width {
        width,
        start: Some(start),
        count: Some(count),
    }) = how
        && width > 0.0
    {
        return Bins {
            start,
            width,
            count: count.min(MOST_BINS as usize),
        };
    }
    let Some((low, high)) = extent(values) else {
        return Bins {
            start: 0.0,
            width: 1.0,
            count: 0,
        };
    };
    let wanted = match how {
        Some(HistogramBins::Count(count)) => count as f64,
        _ => ((values.len() as f64).log2() + 1.0).ceil().clamp(5.0, 30.0),
    };
    let asked = match how {
        Some(HistogramBins::Width { width, .. }) if width > 0.0 => width,
        _ => {
            let span = if high - low != 0.0 {
                high - low
            } else if high.abs() != 0.0 {
                high.abs()
            } else {
                1.0
            };
            nice_step(span / wanted.max(1.0))
        }
    };
    let given = match how {
        Some(HistogramBins::Width { start, .. }) => start,
        _ => None,
    };
    let mut width = asked;
    while (high - given.unwrap_or(low)) / width >= MOST_BINS && (width * 2.0).is_finite() {
        width = nice_step(width * 2.0);
    }
    let start = given.unwrap_or_else(|| (low / width + 1e-9).floor() * width);
    Bins {
        start,
        width,
        // figures near the largest there are part no further
        count: ((high - start) / width - 1e-9).ceil().clamp(1.0, MOST_BINS) as usize,
    }
}

/// How many decimals the edges of bins this wide need to read apart, as the web's `edgeDecimals`.
pub(crate) fn edge_decimals(width: f64) -> usize {
    for decimals in 0..12 {
        let scaled = width * 10f64.powi(decimals);
        if (scaled - scaled.round()).abs() < 1e-6 * scaled.max(1.0) {
            return decimals as usize;
        }
    }
    12
}

/// How many values fall in each bin: a bin holds its start and not its end, the last its end too.
pub(crate) fn bin_counts(values: &[f64], bins: Bins) -> Vec<f64> {
    let mut counts = vec![0.0; bins.count];
    if bins.count == 0 {
        return counts;
    }
    for value in values {
        let at = ((value - bins.start) / bins.width + 1e-9).floor().max(0.0) as usize;
        counts[at.min(bins.count - 1)] += 1.0;
    }
    counts
}

/// A histogram's bins' labels and its groups' counts (as shares with `Stack::Percent`), as the
/// web's `binned`.
pub(crate) fn binned(spec: &ChartSpec, count_word: &str) -> (Vec<String>, Vec<(String, Vec<f64>)>) {
    let Some(x) = spec.x.as_deref() else {
        return (Vec::new(), Vec::new());
    };
    let figures = numbers(&spec.rows, x);
    let every: Vec<f64> = figures.iter().copied().filter(|value| !value.is_nan()).collect();
    let bins = bins_for(&every, spec.bins);
    let decimals = edge_decimals(bins.width);
    let write = |value: f64| match &spec.format {
        Some(format) => format(value),
        None => number_to(value, 0..=decimals, spec.tongue()),
    };
    let labels = (0..bins.count)
        .map(|i| {
            let from = bins.start + i as f64 * bins.width;
            format!("{}\u{2013}{}{}", write(from), write(from + bins.width), spec.unit)
        })
        .collect();
    let groups: Vec<(String, Vec<f64>)> = match &spec.series {
        None => vec![(count_word.to_owned(), bin_counts(&every, bins))],
        Some(field) => {
            let names = spec.distinct(field, spec.series_order.as_deref());
            let counts = by_label(spec, field, &names, &figures);
            let counts = counts.iter().map(|values| bin_counts(values, bins)).collect::<Vec<_>>();
            names.into_iter().zip(counts).collect()
        }
    };
    if spec.stack == Some(Stack::Percent) {
        let series: Vec<Series> = groups
            .iter()
            .map(|(name, values)| Series::new(name.clone(), values.iter().copied()))
            .collect();
        let shares = as_shares(&series);
        return (
            labels,
            shares
                .into_iter()
                .map(|s| (s.name, s.values.into_iter().map(|v| v.unwrap_or(0.0)).collect()))
                .collect(),
        );
    }
    (labels, groups)
}

/// A histogram's legend: its groups, each with its counts.
pub(crate) fn histogram_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    binned(spec, &spec.wording().count)
        .1
        .into_iter()
        .enumerate()
        .map(|(index, (name, values))| LegendItem {
            key: name.clone(),
            color: spec.color_of(t, &name, index),
            label: name,
            values: values.into_iter().map(Some).collect(),
        })
        .collect()
}

/// The value axis' ticks, written as the spec writes them short with its unit.
fn ticks_of(spec: &ChartSpec) -> impl Fn(f64) -> String + '_ {
    move |value| spec.tick(value, &spec.unit)
}

/// The spread of one number, as the web's `histogram` kind: `x` cut into bins on round edges, each
/// bar the rows in it, nearly touching; the groups of `series` laid over each other see-through,
/// or stacked with `stack`, or as shares of each bin.
pub(crate) fn histogram(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let words = spec.wording();
    let (labels, series) = binned(spec, &words.count);
    if labels.is_empty() {
        return;
    }
    let percent = spec.stack == Some(Stack::Percent);
    let stacked = spec.stack.is_some();
    // laid over each other by how many groups there are, hidden or not, as the web's builder
    let overlaid = !stacked && series.len() > 1;
    // a group the legend hides is left out, the others keeping their colors, the axis fitting them
    let shown = |index: &usize| spec.shown(&series[*index].0);
    let top = if stacked {
        (0..labels.len())
            .map(|i| {
                (0..series.len())
                    .filter(shown)
                    .map(|index| series[index].1[i])
                    .sum::<f64>()
            })
            .fold(0.0, f64::max)
    } else {
        (0..series.len())
            .filter(shown)
            .flat_map(|index| series[index].1.iter().copied())
            .fold(0.0, f64::max)
    };
    let steps = steps_for(height);
    let scale = if percent {
        Scale::new(0.0, 100.0, false, steps, (Some(0.0), Some(100.0)), spec.value_step())
    } else {
        // counts are whole: a step of one at least, as `minInterval: 1`, or the spec's if larger
        let least = spec.value_step().map_or(1.0, |least| least.max(1.0));
        Scale::new(0.0, top, false, steps, (None, None), Some(least))
    };
    let tick = |value: f64| format_tick_in(value, spec.tongue());
    let layout = Layout::new(&labels, scale, &tick);
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    if let Some(i) = hovered {
        plot.shade(painter, t, i);
    }
    let width = plot.band() * 0.94;
    let corner = mark_corner(t);
    let card = t.color("card");
    let mut bars = Vec::new();
    for i in 0..labels.len() {
        let mut base = 0.0;
        // the last with a figure ends the stack
        let last = (0..series.len())
            .filter(shown)
            .rfind(|index| series[*index].1[i] != 0.0);
        for index in (0..series.len()).filter(shown) {
            let value = series[index].1[i];
            let from = if stacked { base } else { 0.0 };
            let to = from + value;
            base = to;
            // an empty bin draws nothing
            if value == 0.0 {
                continue;
            }
            let ends = !stacked || Some(index) == last;
            bars.push((plot.bar(i, 0.0, width, plot.value(from), plot.value(to)), index, ends));
        }
    }
    // the bar under the pointer emphasizes its group, else the legend's hovered entry does
    let emphasized = s
        .pointer
        .and_then(|p| bars.iter().rev().find(|(bar, ..)| bar.contains(p)))
        .map(|(_, index, _)| series[*index].0.clone())
        .or_else(|| spec.hovered.clone().filter(|name| spec.shown(name)));
    for (bar, index, ends) in bars {
        let name = &series[index].0;
        let color = spec.color_of(t, name, index);
        let blur = Blur::of(name, emphasized.as_deref()).mark;
        let round = if ends { corner.top() } else { Corner::ZERO };
        let (fill, edge) = if overlaid {
            (color.opacity(0.45 * blur), Stroke::new(1.0, color.opacity(blur)))
        } else if stacked {
            (color.opacity(blur), Stroke::new(1.0, card))
        } else {
            (color.opacity(blur), Stroke::none())
        };
        painter.rect(bar, round, fill, edge);
    }
    if let Some(i) = hovered {
        let rows: Vec<(Hsla, String, String)> = series
            .iter()
            .enumerate()
            .filter(|(index, _)| shown(index))
            .map(|(index, (name, values))| {
                let value = if percent {
                    spec.share(tenths(values[i]))
                } else {
                    format_number_in(values[i], spec.tongue())
                };
                (spec.color_of(t, name, index), name.clone(), value)
            })
            .collect();
        s.tip(&labels[i], rows.into_iter().map(TipRow::from).collect());
    }
}

/// The figures of the rows with each of these labels in `field`.
fn by_label(spec: &ChartSpec, field: &str, names: &[String], figures: &[f64]) -> Vec<Vec<f64>> {
    let read = labels(&spec.rows, field);
    let at = places(names);
    let at: Vec<Option<usize>> = read.names.iter().map(|name| at.get(name.as_str()).copied()).collect();
    let mut out = vec![Vec::new(); names.len()];
    for (label, value) in read.of.iter().zip(figures) {
        if let Some(at) = at[*label as usize].filter(|_| !value.is_nan()) {
            out[at].push(*value);
        }
    }
    out
}

/// The spreads of `y` in each category of `x`, as the web's `boxplot` builder reads them.
fn spreads(spec: &ChartSpec) -> Option<(Vec<String>, Vec<Option<Spread>>)> {
    let (x, y) = (spec.x.as_deref()?, spec.y.first()?);
    let categories = spec.distinct(x, spec.order.as_deref());
    let buckets = by_label(spec, x, &categories, &numbers(&spec.rows, y));
    Some((categories, buckets.iter().map(|b| spread_of(b)).collect()))
}

/// The spread of `y` in each category of `x`, as the web's `boxplot` kind: a box from the lower to
/// the upper quartile in the color 22% into the card inside its 1.25 edge, the median across it,
/// whiskers capped out to the furthest values within one and a half box heights, and the values
/// beyond as hollow points, on a value axis fitted to the figures; sideways with `horizontal`.
pub(crate) fn boxplot(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let Some((categories, spreads)) = spreads(spec) else {
        return;
    };
    let words = spec.wording();
    let figures: Vec<f64> = spreads
        .iter()
        .flatten()
        .flat_map(|s| s.outliers.iter().copied().chain([s.low, s.high]))
        .collect();
    let (low, high) = extent(&figures).unwrap_or((0.0, 1.0));
    let sideways = spec.horizontal == Some(true);
    let scale = Scale::new(low, high, true, steps_for(height), (None, None), spec.value_step());
    let tick = ticks_of(spec);
    let layout = Layout {
        sideways,
        every: spec.label_every,
        ..Layout::new(&categories, scale, &tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let color = spec
        .y
        .first()
        .and_then(|y| spec.colors.iter().find(|(name, _)| name == y))
        .map_or_else(|| t.color(SERIES_ORDER[0]), |(_, token)| token_color(t, token));
    let card = t.color("card");
    let pointer = s.pointer;
    let thick = (plot.band() / 2.0).clamp(8.0, 40.0);
    let mut over_box = None;
    let mut over_point = None;
    s.stops.take();
    for (index, spread) in spreads.iter().enumerate() {
        let Some(one) = spread else { continue };
        let body = plot.bar(index, 0.0, thick, plot.value(one.lower), plot.value(one.upper));
        s.stop(plot.point(index, one.median));
        let reach = plot.bar(index, 0.0, thick, plot.value(one.low), plot.value(one.high));
        let hot = pointer.is_some_and(|p| reach.contains(p));
        if hot {
            over_box = Some(index);
        }
        let (fill, edge) = if hot {
            (mix_oklab(color, card, 0.36), Stroke::new(1.5, color))
        } else {
            (mix_oklab(color, card, 0.22), Stroke::new(1.25, color))
        };
        let middle = plot.at(index);
        let (half, a, b) = (thick / 2.0, plot.value(one.low), plot.value(one.high));
        let (lower, upper) = (plot.value(one.lower), plot.value(one.upper));
        let median = plot.value(one.median);
        if sideways {
            painter.hline((a, lower), middle, edge);
            painter.hline((upper, b), middle, edge);
            painter.vline(a, (middle - half, middle + half), edge);
            painter.vline(b, (middle - half, middle + half), edge);
            painter.rect(body.expand(edge.width / 2.0), 0.0, fill, edge);
            painter.vline(median, body.y_range(), edge);
        } else {
            painter.vline(middle, (lower, a), edge);
            painter.vline(middle, (b, upper), edge);
            painter.hline((middle - half, middle + half), a, edge);
            painter.hline((middle - half, middle + half), b, edge);
            painter.rect(body.expand(edge.width / 2.0), 0.0, fill, edge);
            painter.hline(body.x_range(), median, edge);
        }
        for out in &one.outliers {
            let at = plot.point(index, *out);
            s.stop(at);
            painter.circle(at, 2.5, card, Stroke::new(1.25, color));
            if pointer.is_some_and(|p| p.distance(at) <= 5.0) {
                over_point = Some((index, *out));
            }
        }
    }
    if let Some((index, value)) = over_point {
        let rows = vec![(transparent_black(), words.outlier.clone(), spec.written(Some(value)))];
        s.tip(&categories[index], rows.into_iter().map(TipRow::from).collect());
    } else if let Some(index) = over_box
        && let Some(one) = &spreads[index]
    {
        let none = transparent_black();
        let rows = vec![
            (none, words.high.clone(), spec.written(Some(one.high))),
            (none, words.upper.clone(), spec.written(Some(one.upper))),
            (none, words.median.clone(), spec.written(Some(one.median))),
            (none, words.lower.clone(), spec.written(Some(one.lower))),
            (none, words.low.clone(), spec.written(Some(one.low))),
            (
                none,
                words.count.clone(),
                format_number_in(one.count as f64, spec.tongue()),
            ),
        ];
        s.tip(&categories[index], rows.into_iter().map(TipRow::from).collect());
    }
}

/// A waterfall's categories, each change's stretch of the running total (from, to, change), and
/// the total, as the web's `stretches`.
pub(crate) fn stretches(spec: &ChartSpec) -> (Vec<String>, Vec<(f64, f64, f64)>, f64) {
    let Some(x) = spec.x.as_deref() else {
        return (Vec::new(), Vec::new(), 0.0);
    };
    let data = kept_pivot(
        &spec.rows,
        &PivotSpec {
            rows: &spec.rows,
            x,
            y: &spec.y,
            series: None,
            aggregate: &spec.aggregate,
            order: spec.order.as_deref(),
            series_order: None,
            count: Some(&spec.wording().count),
        },
    );
    let mut total = 0.0;
    let steps = data
        .series
        .first()
        .map(|s| {
            s.values
                .iter()
                .map(|value| {
                    let change = value.unwrap_or(0.0);
                    let from = total;
                    total += change;
                    (from, total, change)
                })
                .collect()
        })
        .unwrap_or_default();
    (data.categories, steps, total)
}

/// The tokens of a waterfall's rises, falls and total: what `colors` names for each word, or
/// `good`, `critical` and `chart-2`.
fn tones(spec: &ChartSpec, words: &crate::ChartWords) -> [String; 3] {
    let named = |word: &str, fallback: &str| {
        spec.colors
            .iter()
            .find(|(name, _)| name == word)
            .map_or_else(|| fallback.to_owned(), |(_, token)| token.clone())
    };
    [
        named(&words.rise, "good"),
        named(&words.fall, "critical"),
        named(&words.total, "chart-2"),
    ]
}

/// A waterfall's legend: its rises, its falls and its total.
pub(crate) fn waterfall_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    let words = spec.wording();
    let [rise, fall, total_tone] = tones(spec, words);
    let (_, steps, total) = stretches(spec);
    let item = |word: &str, token: &str, values: Vec<Option<f64>>| LegendItem {
        key: word.to_owned(),
        label: word.to_owned(),
        color: token_color(t, token),
        values,
    };
    vec![
        item(
            &words.rise,
            &rise,
            steps.iter().filter(|s| s.2 >= 0.0).map(|s| Some(s.2)).collect(),
        ),
        item(
            &words.fall,
            &fall,
            steps.iter().filter(|s| s.2 < 0.0).map(|s| Some(s.2)).collect(),
        ),
        item(&words.total, &total_tone, vec![Some(total)]),
    ]
}

/// A running total, as the web's `waterfall` kind: each category's combined `y` as a bar rising
/// or falling from where the one before it ended, 62% of its band and at most 40 wide, joined by a
/// dotted line in the muted ink, then the total's bar from zero; rises in `good`, falls in
/// `critical` and the total in `chart-2`, unless `colors` names others for the words.
pub(crate) fn waterfall(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let words = spec.wording();
    let (categories, steps, total) = stretches(spec);
    if categories.is_empty() {
        return;
    }
    let tones = tones(spec, words);
    let mut names = categories.clone();
    names.push(words.total.clone());
    let mut bars = steps.clone();
    bars.push((0.0, total, total));
    let last = bars.len() - 1;
    // each bar is its rises', its falls' or the total's, as the web's three series, named as the
    // legend names them
    let word = |index: usize, change: f64| {
        if index == last {
            &spec.wording().total
        } else if change >= 0.0 {
            &spec.wording().rise
        } else {
            &spec.wording().fall
        }
    };
    // what the legend hides is left out, its bars and their lines, the axis fitting the rest
    let shown: Vec<bool> = bars
        .iter()
        .enumerate()
        .map(|(index, bar)| spec.shown(word(index, bar.2)))
        .collect();
    let ends: Vec<f64> = bars
        .iter()
        .zip(&shown)
        .filter(|(_, shown)| **shown)
        .flat_map(|(b, _)| [b.0, b.1])
        .collect();
    let (low, high) = extent(&ends).unwrap_or((0.0, 1.0));
    let scale = Scale::new(low, high, false, steps_for(height), (None, None), spec.value_step());
    let tick = ticks_of(spec);
    let layout = Layout {
        every: spec.label_every,
        ..Layout::new(&names, scale, &tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let band = plot.band();
    let width = (band * 0.62).min(40.0);
    let tone = |index: usize, change: f64| {
        let token = if index == last {
            &tones[2]
        } else if change >= 0.0 {
            &tones[0]
        } else {
            &tones[1]
        };
        token_color(t, token)
    };
    let rects: Vec<Rect> = bars
        .iter()
        .enumerate()
        .map(|(index, (from, to, _))| {
            let bar = plot.bar(index, 0.0, width, plot.value(*from), plot.value(*to));
            if bar.height() < 1.0 {
                Rect::from_min_max(bar.min, pos2(bar.max.x, bar.min.y + 1.0))
            } else {
                bar
            }
        })
        .collect();
    s.stops.take();
    for index in (0..bars.len()).filter(|index| shown[*index]) {
        s.stop(rects[index].center());
    }
    let hovered = s
        .pointer
        .and_then(|p| (0..bars.len()).find(|index| shown[*index] && rects[*index].contains(p)));
    // the bar under the pointer emphasizes its series, else the legend's hovered entry does
    let emphasized = hovered
        .map(|index| word(index, bars[index].2).clone())
        .or_else(|| spec.hovered.clone().filter(|name| spec.shown(name)));
    for (index, (_, to, change)) in bars.iter().enumerate() {
        if !shown[index] {
            continue;
        }
        let blur = Blur::of(word(index, *change), emphasized.as_deref()).mark;
        painter.rect_filled(rects[index], 2.0, tone(index, *change).opacity(blur));
        if index < last {
            let level = plot.value(*to);
            let x = plot.at(index);
            painter.dashed(
                &[pos2(x + width / 2.0, level), pos2(x + band - width / 2.0, level)],
                Stroke::new(1.0, t.color("muted-foreground").opacity(blur)),
                2.0,
                2.0,
            );
        }
    }
    if let Some(index) = hovered {
        let (_, to, change) = bars[index];
        let color = tone(index, change);
        if index == last {
            let rows = vec![(color, words.total.clone(), spec.written(Some(to)))];
            s.tip(&words.total, rows.into_iter().map(TipRow::from).collect());
        } else {
            let sign = if change > 0.0 { "+" } else { "" };
            let rows = vec![
                (
                    color,
                    words.change.clone(),
                    format!("{sign}{}", spec.written(Some(change))),
                ),
                (transparent_black(), words.total.clone(), spec.written(Some(to))),
            ];
            s.tip(&names[index], rows.into_iter().map(TipRow::from).collect());
        }
    }
}

/// A funnel's stages in order with their figures and each one's share of the first, in percent.
pub(crate) fn funnel_stages(spec: &ChartSpec) -> Vec<(String, f64, f64)> {
    let Some(x) = spec.x.as_deref() else {
        return Vec::new();
    };
    let data = kept_pivot(
        &spec.rows,
        &PivotSpec {
            rows: &spec.rows,
            x,
            y: &spec.y,
            series: None,
            aggregate: &spec.aggregate,
            order: spec.order.as_deref(),
            series_order: None,
            count: Some(&spec.wording().count),
        },
    );
    let values: Vec<f64> = data
        .series
        .first()
        .map(|s| s.values.iter().map(|v| v.unwrap_or(0.0)).collect())
        .unwrap_or_default();
    let first = values.first().copied().unwrap_or(0.0);
    data.categories
        .into_iter()
        .zip(values)
        .map(|(name, value)| {
            let share = if first == 0.0 { 0.0 } else { value / first * 100.0 };
            (name, value, share)
        })
        .collect()
}

/// A funnel stage's color: the token `colors` names for it, or the first series color fading with
/// each stage, 80% of it into the card at the first and 35% at the last.
fn stage_color(t: &Tokens, spec: &ChartSpec, name: &str, index: usize, count: usize) -> Hsla {
    if let Some((_, token)) = spec.colors.iter().find(|(one, _)| one == name) {
        return token_color(t, token);
    }
    let strength = if count <= 1 {
        80.0
    } else {
        (80.0 - 45.0 * index as f32 / (count - 1) as f32).round()
    };
    mix_oklab(t.color(SERIES_ORDER[0]), t.color("card"), strength / 100.0)
}

/// A funnel's legend: its stages, each with its figure.
pub(crate) fn funnel_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    let stages = funnel_stages(spec);
    let count = stages.len();
    stages
        .into_iter()
        .enumerate()
        .map(|(index, (name, value, _))| LegendItem {
            key: name.clone(),
            color: stage_color(t, spec, &name, index, count),
            label: name,
            values: vec![Some(value)],
        })
        .collect()
}

/// A share as a funnel writes it: whole from 10 up and at 0, else to one decimal.
fn share_written(spec: &ChartSpec, share: f64) -> String {
    if share >= 10.0 || share == 0.0 {
        format!("{}%", format_value_in(share, Some(0), spec.tongue()))
    } else {
        spec.share(tenths(share))
    }
}

/// A figure to its tenths, halves rounded away from zero, as `toFixed(1)` rounds it.
fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Stages narrowing by their figure, as the web's `funnel` kind (ECharts' funnel, sorted as given):
/// 8 in from the room's edges and 2 apart, each stage as wide as its figure against the largest
/// (8% at the least) at its top and as the next one at its foot, the last narrowing to the least;
/// its name, figure and share of the first written on it in the foreground, semibold under the
/// pointer.
pub(crate) fn funnel(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let words = spec.wording();
    let stages = funnel_stages(spec);
    let count = stages.len();
    // a stage the legend hides is left out, the rest sharing the height and keeping their colors,
    // widths and shares, as ECharts' funnel drops an unselected item
    let drawn: Vec<usize> = (0..count).filter(|index| spec.shown(&stages[*index].0)).collect();
    if drawn.is_empty() {
        return;
    }
    let area = rect.shrink(8.0);
    let gap = 2.0;
    let tall = (area.height() - gap * (drawn.len() - 1) as f32) / drawn.len() as f32;
    let most = stages.iter().map(|s| s.1).fold(1.0, f64::max);
    let width_of = |value: f64| area.width() * (0.08 + 0.92 * (value / most).clamp(0.0, 1.0) as f32);
    let card = t.color("card");
    let painter = &s.painter;
    let font = axis_font(t);
    let middle = area.center().x;
    // each drawn stage's top and its widths at its top and its foot, narrowing to the next drawn one
    let shapes: Vec<(usize, f32, f32, f32)> = drawn
        .iter()
        .enumerate()
        .map(|(place, &index)| {
            let top = area.top() + place as f32 * (tall + gap);
            let lower = drawn
                .get(place + 1)
                .map_or(width_of(0.0), |next| width_of(stages[*next].1));
            (index, top, width_of(stages[index].1), lower)
        })
        .collect();
    let pointer = s.pointer;
    let hovered = shapes.iter().find_map(|&(index, top, upper, lower)| {
        pointer
            .is_some_and(|p| p.y >= top && p.y < top + tall + gap && (p.x - middle).abs() <= upper.max(lower) / 2.0)
            .then_some(index)
    });
    // under the pointer, or the legend's hovered entry, a stage's words are semibold
    let emphasized = hovered.or_else(|| {
        let name = spec.hovered.as_deref()?;
        drawn.iter().copied().find(|index| stages[*index].0 == name)
    });
    for &(index, top, upper, lower) in &shapes {
        let (name, value, share) = &stages[index];
        let bottom = top + tall;
        let shape = vec![
            pos2(middle - upper / 2.0, top),
            pos2(middle + upper / 2.0, top),
            pos2(middle + lower / 2.0, bottom),
            pos2(middle - lower / 2.0, bottom),
        ];
        let fill = stage_color(t, spec, name, index, count);
        painter.polygon(shape.clone(), fill);
        painter.closed_line(shape, Stroke::new(1.0, card));
        s.stop(pos2(middle, top + tall / 2.0));
        let text = format!(
            "{name}  {} \u{b7} {}",
            spec.written(Some(*value)),
            share_written(spec, *share)
        );
        let face = if emphasized == Some(index) {
            Face::semibold(t, font.size)
        } else {
            font.clone()
        };
        let galley = painter.layout(text, &face);
        painter.galley(
            pos2(
                middle - galley.size().x / 2.0,
                (top + bottom) / 2.0 - galley.size().y / 2.0,
            ),
            galley,
            t.color("foreground"),
        );
    }
    if let Some(index) = hovered {
        let (name, value, share) = &stages[index];
        let rows = vec![
            (
                stage_color(t, spec, name, index, count),
                name.clone(),
                spec.written(Some(*value)),
            ),
            (transparent_black(), words.of_first.clone(), share_written(spec, *share)),
        ];
        s.tip(name, rows.into_iter().map(TipRow::from).collect());
    }
}

/// A bullet chart's figures, as the web's `bulletFigures`: the measured field, the categories,
/// each one's figure and target, the steps (one plain step at the least) and the scale's ends.
struct Bullet {
    field: String,
    categories: Vec<String>,
    values: Vec<Option<f64>>,
    targets: Vec<Option<f64>>,
    steps: Vec<ChartStep>,
    min: f64,
    max: f64,
}

fn bullet_figures(spec: &ChartSpec) -> Option<Bullet> {
    let (x, field) = (spec.x.as_deref()?, spec.y.first()?);
    let mut fields = vec![field.clone()];
    fields.extend(spec.value.clone());
    let data = kept_pivot(
        &spec.rows,
        &PivotSpec {
            rows: &spec.rows,
            x,
            y: &fields,
            series: None,
            aggregate: &spec.aggregate,
            order: spec.order.as_deref(),
            series_order: None,
            count: None,
        },
    );
    let values = data.series.first().map(|s| s.values.clone()).unwrap_or_default();
    let targets = if spec.value.is_some() {
        data.series.get(1).map(|s| s.values.clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let steps = if spec.steps.is_empty() {
        vec![ChartStep::default()]
    } else {
        spec.steps.clone()
    };
    let largest = values
        .iter()
        .chain(&targets)
        .map(|v| v.unwrap_or(0.0))
        .chain(steps.iter().map(|s| s.value.unwrap_or(0.0)))
        .fold(0.0, f64::max);
    Some(Bullet {
        field: field.clone(),
        categories: data.categories,
        values,
        targets,
        steps,
        min: spec.min.unwrap_or(0.0),
        max: spec.max.unwrap_or_else(|| nice_ceil(largest)),
    })
}

/// Each bullet band's color, as the web's `bandColors`: its own token 26% into the card, or the
/// muted ink lightening from 30% at the first band to 10% at the last (22% for one).
fn band_colors(t: &Tokens, steps: &[ChartStep]) -> Vec<Hsla> {
    let card = t.color("card");
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let strength = if step.color.is_some() {
                26.0
            } else if steps.len() <= 1 {
                22.0
            } else {
                (30.0 - 20.0 * index as f32 / (steps.len() - 1) as f32).round()
            };
            let ink = token_color(t, step.color.as_deref().unwrap_or("muted-foreground"));
            mix_oklab(ink, card, strength / 100.0)
        })
        .collect()
}

/// The measured bar's color: the token `colors` names for its field, or the first series color.
fn bullet_tone(t: &Tokens, spec: &ChartSpec, field: &str) -> Hsla {
    spec.colors
        .iter()
        .find(|(name, _)| name == field)
        .map_or_else(|| t.color(SERIES_ORDER[0]), |(_, token)| token_color(t, token))
}

/// A bullet chart's legend: the figure, the target where `value` names one, and each labeled band.
pub(crate) fn bullet_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    let Some(figures) = bullet_figures(spec) else {
        return Vec::new();
    };
    let bands = band_colors(t, &figures.steps);
    let mut items = vec![LegendItem {
        key: figures.field.clone(),
        label: figures.field.clone(),
        color: bullet_tone(t, spec, &figures.field),
        values: figures.values.clone(),
    }];
    if spec.value.is_some() {
        items.push(LegendItem {
            key: spec.wording().target.clone(),
            label: spec.wording().target.clone(),
            color: t.color("foreground"),
            values: figures.targets.clone(),
        });
    }
    for (step, color) in figures.steps.iter().zip(bands) {
        if let Some(label) = &step.label {
            items.push(LegendItem {
                key: label.clone(),
                label: label.clone(),
                color,
                values: Vec::new(),
            });
        }
    }
    items
}

/// A figure against its target and its bands, a bar per category, as the web's `bullet` kind: the
/// categories down the side (standing up with `horizontal(false)`), each a broad strip of the
/// bands in `steps` (64% of its band, at most 44), the combined `y` a narrow bar across them (26%,
/// at most 16) and the combined `value` the target's tick in the foreground, 2.5 wide; the scale
/// from `min` (0) to `max` or a round number above every figure, target and step, with no lines
/// across.
pub(crate) fn bullet(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let height = rect.height();
    let Some(figures) = bullet_figures(spec) else {
        return;
    };
    let words = spec.wording();
    let sideways = spec.horizontal != Some(false);
    let scale = Scale::new(
        figures.min,
        figures.max,
        true,
        steps_for(height),
        (Some(figures.min), Some(figures.max)),
        spec.value_step(),
    );
    let tick = ticks_of(spec);
    let layout = Layout {
        sideways,
        grid: false,
        every: spec.label_every,
        ..Layout::new(&figures.categories, scale, &tick)
    };
    let painter = &s.painter;
    let plot = axis::draw(s, &layout);
    let band = plot.band();
    let bands = band_colors(t, &figures.steps);
    let tone = bullet_tone(t, spec, &figures.field);
    let ends: Vec<f64> = (0..figures.steps.len())
        .map(|i| {
            figures
                .steps
                .get(i + 1)
                .and_then(|s| s.value)
                .unwrap_or(figures.max)
                .min(figures.max)
        })
        .collect();
    let start = plot.value(figures.min);
    let corner = mark_corner(t);
    let far = if sideways { corner.right() } else { corner.top() };
    // what the legend hides is left out: a labeled band (each runs from the scale's start, so the
    // others stay in place), the figure's bars or the target's ticks
    let band_shown: Vec<bool> = figures
        .steps
        .iter()
        .map(|step| step.label.as_deref().is_none_or(|label| spec.shown(label)))
        .collect();
    let target_word = &spec.wording().target;
    let bars: Vec<Rect> = if spec.shown(&figures.field) {
        (0..figures.categories.len())
            .filter_map(|i| {
                let value = figures.values.get(i).copied().flatten()?;
                Some(plot.bar(i, 0.0, (band * 0.26).min(16.0), start, plot.value(value)))
            })
            .collect()
    } else {
        Vec::new()
    };
    // the figure emphasized, by the pointer on a bar or the legend, blurs the target's ticks beside
    // it; the bands are silent, and the ticks emphasize nothing, as ECharts' custom series
    let pointed = s.pointer.is_some_and(|p| bars.iter().any(|bar| bar.contains(p)));
    let focused = pointed || spec.hovered.as_deref() == Some(figures.field.as_str());
    let ticks = if focused { Blur::BLURRED.mark } else { 1.0 };
    let marks = plot.marks(painter);
    for i in 0..figures.categories.len() {
        // the last band first, so each nearer one lies over it
        for ((end, color), shown) in ends.iter().zip(&bands).zip(&band_shown).rev() {
            if *shown {
                let strip = plot.bar(i, 0.0, (band * 0.64).min(44.0), start, plot.value(*end));
                marks.rect_filled(strip, 0.0, *color);
            }
        }
    }
    for bar in bars {
        marks.rect_filled(bar, far, tone);
    }
    for i in 0..figures.categories.len() {
        if !spec.shown(target_word) {
            break;
        }
        if let Some(target) = figures.targets.get(i).copied().flatten() {
            let half = (band * 0.32).min(14.0);
            let at = plot.point(i, target);
            let stroke = Stroke::new(2.5, t.color("foreground").opacity(ticks));
            if sideways {
                marks.vline(at.x, (at.y - half, at.y + half), stroke);
            } else {
                marks.hline((at.x - half, at.x + half), at.y, stroke);
            }
        }
    }
    if let Some(i) = plot.hovered(s.pointer) {
        let mut rows = vec![(
            tone,
            figures.field.clone(),
            spec.written(figures.values.get(i).copied().flatten()),
        )];
        if spec.value.is_some() {
            rows.push((
                t.color("foreground"),
                words.target.clone(),
                spec.written(figures.targets.get(i).copied().flatten()),
            ));
        }
        s.tip(&figures.categories[i], rows.into_iter().map(TipRow::from).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_fall_on_round_edges() {
        let values: Vec<f64> = (0..40).map(|i| 3.0 + i as f64 * 2.4).collect();
        let bins = bins_for(&values, None);
        assert_eq!(bins.start, 0.0);
        assert_eq!(bins.width, 10.0);
        assert_eq!(bins.count, 10);
        let counts = bin_counts(&values, bins);
        assert_eq!(counts.iter().sum::<f64>(), 40.0);
        assert_eq!(
            bins_for(
                &values,
                Some(HistogramBins::Width {
                    width: 25.0,
                    start: None,
                    count: None
                })
            )
            .width,
            25.0
        );
        assert_eq!(edge_decimals(2.5), 1);
        assert_eq!(edge_decimals(0.002), 3);
    }

    #[test]
    fn bins_far_from_the_start_asked_for_stay_few() {
        let how = |start, count| {
            Some(HistogramBins::Width {
                width: 1.0,
                start,
                count,
            })
        };
        let times = [1.79e9, 1.79e9 + 60.0];
        assert!(bins_for(&times, how(Some(0.0), None)).count <= 1000);
        assert_eq!(bins_for(&times, how(Some(0.0), Some(usize::MAX))).count, 1000);
        assert!(bins_for(&[-f64::MAX, f64::MAX], how(None, None)).count <= 1000);
    }

    #[test]
    fn a_spread_passes_over_what_is_no_number() {
        assert_eq!(spread_of(&[f64::NAN]), None);
        assert_eq!(spread_of(&[f64::NEG_INFINITY, f64::INFINITY]), None);
        assert_eq!(spread_of(&[1.0, f64::NAN, 3.0]).map(|spread| spread.count), Some(2));
    }

    #[test]
    fn a_running_total_ends_in_its_total() {
        use crate::data::{Cell, Row};
        let rows = [("Start", 40.0), ("Won", 12.0), ("Lost", -7.0)]
            .into_iter()
            .map(|(step, value)| Row::of([("step", Cell::from(step)), ("value", Cell::Number(value))]))
            .collect::<Vec<_>>();
        let spec = ChartSpec::new(rows).x("step").y("value");
        let (categories, steps, total) = stretches(&spec);
        assert_eq!(categories.len(), 3);
        assert_eq!(steps[2], (52.0, 45.0, -7.0));
        assert_eq!(total, 45.0);
        let spec = ChartSpec::new(Vec::new());
        assert_eq!(share_written(&spec, 8.25), "8.3%");
        assert_eq!(share_written(&spec, 42.4), "42%");
        assert_eq!(share_written(&spec.locale("nb-NO"), 8.25), "8,3%");
    }
}

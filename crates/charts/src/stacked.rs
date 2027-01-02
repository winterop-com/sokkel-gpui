//! Stacked panels with one shared category axis and one zoom, as the `linked` and `candlestick`
//! kinds of sokkel-ui with its `kinds/panels.ts`. Each panel has its own value axis. The categories
//! show only below the last panel, and one pointer goes through all panels.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::Hsla;

use crate::data::{Row, distinct, extent, label_of, number_of, places};
use crate::kept::{Shelf, kept};
use crate::line_kinds::draw_line;
use crate::look::{
    Blur, Down, axis_font, draw_down, grid_color, mark_corner, mark_room, mix_oklab, pointer_line, small_font,
    token_color,
};
use crate::pen::{Anchor, Corner, Painter, Pos2, Rect, Stroke, pos2, vec2};
use crate::sheet::{End, Grip, Places, Sheet, TipRow, View};
use crate::spec::ChartSpec;
use crate::ticks::value_ticks_in;

/// The mark of the series in a panel of a linked chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelMark {
    /// A line. This is the default.
    #[default]
    Line,
    /// A line with a fill below it.
    Area,
    /// A bar for each category.
    Bar,
}

/// The look of one panel of a linked chart, as `LinkedPanel` on the web.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkedPanel {
    pub mark: PanelMark,
    /// Whether the panel hangs from its top. Its value axis then goes down from zero, as for
    /// rainfall above the flow of a river.
    pub hang: bool,
    /// Its share of the height, relative to the other panels. The default is 1.
    pub weight: f32,
}

impl Default for LinkedPanel {
    fn default() -> Self {
        Self {
            mark: PanelMark::Line,
            hang: false,
            weight: 1.0,
        }
    }
}

impl LinkedPanel {
    pub fn new(mark: PanelMark) -> Self {
        Self {
            mark,
            ..Default::default()
        }
    }

    pub fn hang(mut self, hang: bool) -> Self {
        self.hang = hang;
        self
    }

    pub fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }
}

/// Whether the panels of a linked chart share one value scale, as `scales` on the web.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scales {
    /// One scale, so that the heights in different panels can be compared.
    Shared,
    /// A scale for each panel that fits its own figures.
    Own,
}

/// The part of the category axis at the start of a zoom, as `zoom` on the web.
#[derive(Clone, Debug, PartialEq)]
pub enum Zoom {
    /// The start and the end, in percent of the axis.
    Share(f64, f64),
    /// From the first category to the second, by name.
    Between(String, String),
}

/// The fields for a candlestick chart, as `ChartOhlc` on the web.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ohlc {
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    /// The field with the volume of each row, drawn as a panel of bars below the candles.
    pub volume: Option<String>,
    /// Whether to draw bars, with a tick on the left at the open and on the right at the close, in
    /// place of candles.
    pub bars: bool,
}

impl Ohlc {
    pub fn new(
        open: impl Into<String>,
        high: impl Into<String>,
        low: impl Into<String>,
        close: impl Into<String>,
    ) -> Self {
        Self {
            open: open.into(),
            high: high.into(),
            low: low.into(),
            close: close.into(),
            ..Default::default()
        }
    }

    pub fn volume(mut self, field: impl Into<String>) -> Self {
        self.volume = Some(field.into());
        self
    }

    pub fn bars(mut self, bars: bool) -> Self {
        self.bars = bars;
        self
    }
}

/// The open, high, low and close of one category, and its volume when the rows have one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: Option<f64>,
}

impl Candle {
    /// Whether the close is at or above the open.
    pub fn rose(&self) -> bool {
        self.close >= self.open
    }
}

/// The rows as one candle for each category of `x`, as `candlesOf` on the web.
///
/// For a category with several rows, the open is that of the first row, and the close is that of
/// the last row. The high is the highest, the low is the lowest, and the volume is the sum. A
/// category without a row that has all four figures has no candle.
pub fn candles_of(
    rows: &[Row],
    x: &str,
    fields: &Ohlc,
    order: Option<&[String]>,
) -> (Vec<String>, Vec<Option<Candle>>) {
    let categories = distinct(rows, x, order);
    let mut candles: Vec<Option<Candle>> = vec![None; categories.len()];
    let at = places(&categories);
    for row in rows {
        let Some(&index) = at.get(label_of(row.get(x)).as_str()) else {
            continue;
        };
        let figure = |field: &str| number_of(row.get(field));
        let (Some(open), Some(high), Some(low), Some(close)) = (
            figure(&fields.open),
            figure(&fields.high),
            figure(&fields.low),
            figure(&fields.close),
        ) else {
            continue;
        };
        let volume = fields.volume.as_deref().and_then(figure);
        match &mut candles[index] {
            None => {
                candles[index] = Some(Candle {
                    open,
                    high: high.max(open).max(close),
                    low: low.min(open).min(close),
                    close,
                    volume,
                });
            }
            Some(held) => {
                held.high = held.high.max(high).max(close);
                held.low = held.low.min(low).min(close);
                held.close = close;
                held.volume = match volume {
                    None => held.volume,
                    Some(volume) => Some(held.volume.unwrap_or(0.0) + volume),
                };
            }
        }
    }
    (categories, candles)
}

/// The mean of each figure and the `span - 1` figures before it, as `movingAverage` on the web. It
/// is `None` until there are `span` figures. A missing figure also gives `None` for each mean that
/// includes it.
pub fn moving_average(values: &[Option<f64>], span: usize) -> Vec<Option<f64>> {
    let size = span.max(1);
    (0..values.len())
        .map(|index| {
            if index + 1 < size {
                return None;
            }
            let window = &values[index + 1 - size..=index];
            let sum: Option<f64> = window.iter().copied().sum();
            sum.map(|sum| sum / size as f64)
        })
        .collect()
}

/// A candlestick chart's moving averages over its closes, each named by the average word and its
/// span, `Average 5`.
pub(crate) fn averages_of(spec: &ChartSpec, candles: &[Option<Candle>]) -> Vec<(String, Vec<Option<f64>>)> {
    let closes: Vec<Option<f64>> = candles.iter().map(|c| c.map(|c| c.close)).collect();
    spec.averages
        .iter()
        .map(|span| {
            (
                format!("{} {span}", spec.wording().average),
                moving_average(&closes, *span),
            )
        })
        .collect()
}

/// The tokens a candlestick's rises and falls take: what `colors` names for the words, or `good`
/// and `critical`, as the web's `tones`.
pub(crate) fn tones(spec: &ChartSpec) -> (String, String) {
    let named = |word: &str, or: &str| {
        spec.colors
            .iter()
            .find(|(name, _)| name == word)
            .map_or_else(|| or.to_owned(), |(_, token)| token.clone())
    };
    (
        named(&spec.wording().rise, "good"),
        named(&spec.wording().fall, "critical"),
    )
}

/// The height the fixed parts of stacked panels are laid out against; a taller chart widens its
/// gaps in proportion.
const NOMINAL: f32 = 320.0;
/// Above the first panel, for its name.
const PANEL_TOP: f32 = 22.0;
/// Between two panels, for the lower one's name.
const GAP: f32 = 28.0;
/// Under the last panel, for the shared axis' labels and the zoom slider.
const PANEL_BOTTOM: f32 = 58.0;
/// Under the last panel where no zoom slider is drawn.
const LABELS_BOTTOM: f32 = 26.0;
/// The zoom slider's height and its distance from the bottom.
const SLIDER: (f32, f32) = (18.0, 6.0);
/// The room at the panels' end.
const PANEL_RIGHT: f32 = 10.0;
/// Above a candlestick's candles, where no panel's name is written.
const CANDLE_TOP: f32 = 10.0;
/// The widest a candle, a bar or a volume bar is drawn.
const WIDEST: f32 = 14.0;
/// The slider's handle that moves the window, over its top.
const MOVE_HANDLE: f32 = 7.0;

/// Where each panel stands, down from the chart's top, by the panels' weights, as the web's
/// `panelLayout`: the first `top` from the top, the last `bottom` from the bottom, the boundaries
/// between at shares of the height, so each panel keeps its share as the chart grows.
pub(crate) fn panel_layout(weights: &[f32], top: f32, bottom: f32, height: f32) -> Vec<(f32, f32)> {
    let share = |px: f32| px / NOMINAL * 100.0;
    let count = weights.len() as f32;
    let gaps = share(GAP) * (count - 1.0).max(0.0);
    let room = (count * 4.0).max(100.0 - share(top) - share(bottom) - gaps);
    let total: f32 = weights.iter().sum();
    let total = if total > 0.0 { total } else { 1.0 };
    let at = |percent: f32| percent / 100.0 * height;
    let mut start = share(top);
    weights
        .iter()
        .enumerate()
        .map(|(index, weight)| {
            let end = start + room * weight / total;
            let from = if index == 0 { top } else { at(start) };
            let to = if index + 1 == weights.len() {
                height - bottom
            } else {
                at(end)
            };
            start = end + share(GAP);
            (from, to)
        })
        .collect()
}

/// Where a zoom opens over `categories`.
fn opening(zoom: Option<&Zoom>, categories: &[String]) -> (f64, f64) {
    let last = categories.len().saturating_sub(1) as f64;
    match zoom {
        None => (0.0, last),
        Some(Zoom::Share(from, to)) => (
            (from.clamp(0.0, 100.0) / 100.0 * last).round(),
            (to.clamp(0.0, 100.0) / 100.0 * last).round(),
        ),
        Some(Zoom::Between(from, to)) => {
            let place = |name: &str, or: f64| categories.iter().position(|c| c == name).map_or(or, |at| at as f64);
            (place(from, 0.0), place(to, last))
        }
    }
}

/// A panel of figures to draw, one series each.
struct Panel {
    label: String,
    values: Vec<Option<f64>>,
    color: Hsla,
    style: LinkedPanel,
    blur: Blur,
}

/// What a stacked chart draws in its panels, beyond their figures.
enum Kind<'a> {
    Linked {
        panels: Vec<Panel>,
        shared: bool,
    },
    Candles {
        candles: &'a [Option<Candle>],
        rise: Hsla,
        fall: Hsla,
        shown: (bool, bool),
        blur: (Blur, Blur),
        averages: Vec<Panel>,
        volume: Option<String>,
        bars: bool,
    },
}

/// A linked chart, as the web's `linked` kind: a panel per `y` field, or per label of `series`,
/// on one shared axis of `x`; each panel's value axis its own unless `scales` shares one, as it
/// does by default for panels split by `series`; `panels` says how each is drawn. The legend's
/// hidden series drop their panels.
pub(crate) fn linked_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let plain = ChartSpec {
        stack: None,
        ..spec.clone()
    };
    let Some(data) = plain.pivot() else {
        return;
    };
    let hovered = spec.hovered.as_deref().filter(|name| spec.shown(name));
    let panels: Vec<Panel> = data
        .series
        .into_iter()
        .enumerate()
        .filter(|(_, entry)| spec.shown(&entry.name))
        .map(|(index, entry)| Panel {
            label: spec.named(&entry.name).to_owned(),
            color: spec.color_of(t, &entry.name, index),
            style: spec
                .panels
                .iter()
                .find(|(name, _)| *name == entry.name)
                .map_or_else(LinkedPanel::default, |(_, style)| *style),
            blur: Blur::of(&entry.name, hovered),
            values: entry.values,
        })
        .collect();
    let shared = spec.scales.unwrap_or(if spec.series.is_some() {
        Scales::Shared
    } else {
        Scales::Own
    }) == Scales::Shared;
    stacked(s, spec, &data.categories, Kind::Linked { panels, shared }, true);
}

type CandlesBy = (String, Ohlc, Option<Vec<String>>);
type Candles = (Vec<String>, Vec<Option<Candle>>);

thread_local! {
    static CANDLES: Shelf<CandlesBy, Candles> = const { RefCell::new(Vec::new()) };
}

/// The candles of a spec, read one time for the same rows.
pub(crate) fn kept_candles(spec: &ChartSpec, x: &str, ohlc: &Ohlc) -> Rc<Candles> {
    let same = |by: &CandlesBy| by.0 == x && by.1 == *ohlc && by.2 == spec.order;
    kept(&CANDLES, &spec.rows, same, || {
        let found = candles_of(&spec.rows, x, ohlc, spec.order.as_deref());
        ((x.to_owned(), ohlc.clone(), spec.order.clone()), found)
    })
}

/// A candlestick chart, as the web's `candlestick` kind: a candle per category of `x`, its body
/// from the open to the close and its wick from the low to the high, or with `ohlc.bars` a line
/// from the low to the high with ticks at the open and close; a rise in the `good` tone and a fall
/// in the `critical` one unless `colors` names others for the words; `ohlc.volume` adds a panel of
/// bars under it, `averages` moving averages of the closes, and `zoom` a slider under it.
pub(crate) fn candlestick_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let (Some(x), Some(ohlc)) = (spec.x.as_deref(), spec.ohlc.as_ref()) else {
        return;
    };
    let found = kept_candles(spec, x, ohlc);
    let (categories, candles) = &*found;
    let (rise, fall) = tones(spec);
    let hovered = spec.hovered.as_deref().filter(|name| spec.shown(name));
    let averages = averages_of(spec, candles)
        .into_iter()
        .enumerate()
        .filter(|(_, (name, _))| spec.shown(name))
        .map(|(index, (name, values))| Panel {
            label: name.clone(),
            color: spec.color_of(t, &name, index),
            style: LinkedPanel::default(),
            blur: Blur::of(&name, hovered),
            values,
        })
        .collect();
    let kind = Kind::Candles {
        candles,
        rise: token_color(t, &rise),
        fall: token_color(t, &fall),
        shown: (spec.shown(&spec.wording().rise), spec.shown(&spec.wording().fall)),
        blur: (
            Blur::of(&spec.wording().rise, hovered),
            Blur::of(&spec.wording().fall, hovered),
        ),
        averages,
        volume: ohlc.volume.as_ref().map(|field| spec.named(field).to_owned()),
        bars: ohlc.bars,
    };
    stacked(s, spec, categories, kind, spec.zoom.is_some());
}

/// A value axis laid over a panel: its ticks, and where a value stands.
struct Axis {
    plot: Rect,
    low: f64,
    top: f64,
    step: f64,
    hang: bool,
}

impl Axis {
    fn y(&self, value: f64) -> f32 {
        let share = ((value - self.low) / (self.top - self.low).max(f64::MIN_POSITIVE)) as f32;
        if self.hang {
            self.plot.top() + share * self.plot.height()
        } else {
            self.plot.bottom() - share * self.plot.height()
        }
    }

    /// Where the bars stand from: zero, or the axis' start where zero is off it.
    fn base(&self) -> f32 {
        self.y(0.0_f64.clamp(self.low, self.top))
    }

    fn ticks(&self) -> impl Iterator<Item = f64> + '_ {
        let count = ((self.top - self.low) / self.step + 1e-9).floor() as usize;
        (0..=count).map(|i| self.low + i as f64 * self.step)
    }
}

/// The figures of `values` in places `from..=to`.
fn in_view(values: &[Option<f64>], from: usize, to: usize) -> impl Iterator<Item = f64> + '_ {
    values.iter().skip(from).take(to + 1 - from).flatten().copied()
}

/// Draws panels over `categories` per `kind`, with a zoom slider under them when `slider`.
fn stacked(s: &Sheet, spec: &ChartSpec, categories: &[String], kind: Kind<'_>, slider: bool) {
    let t = s.t;
    let rect = s.rect;
    let count = categories.len();
    if count == 0 || matches!(&kind, Kind::Linked { panels, .. } if panels.is_empty()) {
        return;
    }
    let last = (count - 1) as f64;
    let kept = s.view.get().and_then(|view| view.over(categories));
    let view = kept.unwrap_or_else(|| {
        let (from, to) = opening(spec.zoom.as_ref(), categories);
        View {
            from: from.min(to),
            to: to.max(from),
            last,
            mark: View::mark(categories, to.max(from)),
        }
    });
    // candles zoom only where the spec asks, linked panels always
    let zooms = slider || matches!(kind, Kind::Linked { .. });
    s.view.set(zooms.then_some(View {
        mark: View::mark(categories, view.to),
        ..view
    }));
    let first = view.from.round().clamp(0.0, last) as usize;
    let end = (view.to.round().clamp(0.0, last) as usize).max(first);
    let painter = &s.painter.with_clip_rect(rect);
    let font = axis_font(t);
    let ink = t.color("muted-foreground");
    let rule = t.color("border");
    let grid = grid_color(t);
    let tick = |value: f64| spec.tick(value, &spec.unit);

    // the panels' figures and how each is laid out
    struct Laid<'p> {
        weight: f32,
        name: Option<String>,
        figures: Vec<f64>,
        fit: bool,
        steps: usize,
        hang: bool,
        draw: Draw<'p>,
    }
    enum Draw<'p> {
        Series(&'p Panel),
        Candles,
        Volume,
    }
    let mut laid: Vec<Laid<'_>> = Vec::new();
    let (top_room, bands) = match &kind {
        Kind::Linked { panels, shared } => {
            let all: Vec<f64> = panels.iter().flat_map(|p| in_view(&p.values, first, end)).collect();
            for panel in panels {
                laid.push(Laid {
                    weight: panel.style.weight.max(0.0),
                    name: Some(panel.label.clone()),
                    figures: if *shared {
                        all.clone()
                    } else {
                        in_view(&panel.values, first, end).collect()
                    },
                    fit: false,
                    steps: 3,
                    hang: panel.style.hang,
                    draw: Draw::Series(panel),
                });
            }
            (PANEL_TOP, panels.iter().any(|p| p.style.mark == PanelMark::Bar))
        }
        Kind::Candles {
            candles,
            averages,
            volume,
            ..
        } => {
            let mut prices: Vec<f64> = candles[first..=end]
                .iter()
                .flatten()
                .flat_map(|c| [c.low, c.high])
                .collect();
            prices.extend(averages.iter().flat_map(|a| in_view(&a.values, first, end)));
            laid.push(Laid {
                weight: 3.0,
                name: None,
                figures: prices,
                fit: true,
                steps: 4,
                hang: false,
                draw: Draw::Candles,
            });
            if let Some(volume) = volume {
                laid.push(Laid {
                    weight: 1.0,
                    name: Some(volume.clone()),
                    figures: candles[first..=end].iter().flatten().filter_map(|c| c.volume).collect(),
                    fit: false,
                    steps: 2,
                    hang: false,
                    draw: Draw::Volume,
                });
            }
            if volume.is_none() {
                laid[0].weight = 1.0;
            }
            (CANDLE_TOP, true)
        }
    };
    let weights: Vec<f32> = laid.iter().map(|l| l.weight).collect();
    // the marks in view: a line through every panel, with its label over the first one
    let downs: Vec<Down> = spec
        .downs(t, categories)
        .into_iter()
        .filter(|down| (first..=end).contains(&down.at))
        .collect();
    let top_room = top_room.max(mark_room(t, &downs));
    let bottom = if slider { PANEL_BOTTOM } else { LABELS_BOTTOM };
    let boxes = panel_layout(&weights, top_room, bottom, rect.height());
    // each panel's ticks, then the room their widest label takes
    let scales: Vec<(f64, f64, f64)> = laid
        .iter()
        .map(|l| {
            let (low, high) = extent(&l.figures).unwrap_or((0.0, 1.0));
            value_ticks_in(low, high, l.fit, l.steps, spec.value_step())
        })
        .collect();
    let widest = scales
        .iter()
        .flat_map(|(low, top, step)| {
            let count = ((top - low) / step + 1e-9).floor() as usize;
            (0..=count).map(move |i| low + i as f64 * step)
        })
        .map(|value| painter.layout(tick(value), &font).size().x)
        .fold(0.0, f32::max);
    let left = rect.left() + 12.0 + widest;
    let right = rect.right() - PANEL_RIGHT;
    let axes: Vec<Axis> = boxes
        .iter()
        .zip(&scales)
        .zip(&laid)
        .map(|(((from, to), (low, top, step)), l)| Axis {
            plot: Rect::from_min_max(
                pos2(left, rect.top() + from),
                pos2(right, rect.top() + to.max(from + 4.0)),
            ),
            low: *low,
            top: *top,
            step: *step,
            hang: l.hang,
        })
        .collect();
    let shown = end + 1 - first;
    let width = right - left;
    let band = width / shown as f32;
    let x = |i: usize| {
        let at = i as f32 - first as f32;
        if bands {
            left + band * (at + 0.5)
        } else {
            left + width * at / (shown.saturating_sub(1).max(1)) as f32
        }
    };
    let union = axes.iter().map(|a| a.plot).reduce(|a, b| a.union(b)).unwrap_or(rect);

    // the axes: ticks and their grid lines, the panel's name over it, the axis line at its base
    for (axis, l) in axes.iter().zip(&laid) {
        for value in axis.ticks() {
            let y = axis.y(value);
            painter.hline(axis.plot.x_range(), y, Stroke::new(1.0, grid));
            painter.text(
                pos2(axis.plot.left() - 8.0, y),
                Anchor::RightCenter,
                tick(value),
                &font,
                ink,
            );
        }
        let base = if axis.hang { axis.plot.top() } else { axis.plot.bottom() };
        painter.hline(axis.plot.x_range(), base, Stroke::new(1.0, rule));
        if let Some(name) = &l.name {
            painter.text(
                pos2(axis.plot.left(), axis.plot.top() - 8.0),
                Anchor::LeftBottom,
                name.clone(),
                &font,
                ink,
            );
        }
    }
    // the shared labels under the last panel, the end ones kept inside the chart
    if let Some(last_plot) = axes.last().map(|a| a.plot) {
        let under = last_plot.bottom() + 8.0;
        let label_width = |i: usize| painter.layout(categories[i].clone(), &font).size().x;
        let place = |i: usize| {
            let (x, w) = (x(i), label_width(i));
            if i == first {
                (x.max(left), x.max(left) + w)
            } else if i == end {
                (x.min(right) - w, x.min(right))
            } else {
                (x - w / 2.0, x + w / 2.0)
            }
        };
        // as many as fit, as ECharts' `hideOverlap`: from the left a label over the one kept
        // before it gives way, and the last one always shows, the one before it giving way to it
        let mut kept: Vec<usize> = Vec::new();
        // or every nth as asked
        for i in (first..=end).filter(|i| spec.label_every.is_none_or(|every| i % every.max(1) == 0)) {
            if kept.last().is_none_or(|k| place(*k).1 + 4.0 <= place(i).0) {
                kept.push(i);
            }
        }
        if spec.label_every.is_none() && kept.last() != Some(&end) {
            while kept.last().is_some_and(|k| place(*k).1 + 4.0 > place(end).0) {
                kept.pop();
            }
            kept.push(end);
        }
        for i in kept {
            let (a, b) = place(i);
            let (at, align) = if i == first {
                (a, Anchor::LeftTop)
            } else if i == end {
                (b, Anchor::RightTop)
            } else {
                (x(i), Anchor::CenterTop)
            };
            painter.text(pos2(at, under), align, &categories[i], &font, ink);
        }
    }

    for i in first..=end {
        s.stop(pos2(x(i), union.center().y));
    }
    // the category under the pointer, over any panel
    let places = Places {
        over: union.expand2(vec2(0.0, 8.0)),
        start: left,
        band: if bands {
            band
        } else {
            width / shown.saturating_sub(1).max(1) as f32
        },
        edge: !bands,
        sideways: false,
        first,
        end,
    };
    let pointed = s.pointer.and_then(|p| places.at(p));
    s.places(places, categories);
    if let Some(i) = pointed {
        for axis in &axes {
            pointer_line(painter, t, x(i), axis.plot);
        }
    }

    // the marks, clipped to their panels
    let corner = mark_corner(t);
    let card = t.color("card");
    let mut tip: Vec<TipRow> = Vec::new();
    for (axis, l) in axes.iter().zip(&laid) {
        let clip = painter.with_clip_rect(axis.plot.expand2(vec2(2.0, 1.0)).intersect(rect));
        match &l.draw {
            Draw::Series(panel) => {
                draw_series(&clip, panel, axis, first, end, &x, band, corner);
                if let Some(value) = pointed.and_then(|i| panel.values.get(i).copied().flatten()) {
                    tip.push(TipRow::new(
                        Some(panel.color),
                        panel.label.clone(),
                        spec.written(Some(value)),
                    ));
                }
            }
            Draw::Candles => {
                let Kind::Candles {
                    candles,
                    rise,
                    fall,
                    shown: (rises, falls),
                    blur,
                    averages,
                    bars,
                    ..
                } = &kind
                else {
                    continue;
                };
                let wide = (band * 0.6).min(WIDEST);
                for i in first..=end {
                    let Some(candle) = candles[i] else { continue };
                    let up = candle.rose();
                    if (up && !rises) || (!up && !falls) {
                        continue;
                    }
                    let color = if up { *rise } else { *fall };
                    let color = color.opacity(if up { blur.0.mark } else { blur.1.mark });
                    let middle = x(i);
                    if *bars {
                        let tick = (WIDEST / 2.0).min(band * 0.3);
                        let stroke = Stroke::new(1.5, color);
                        clip.line(
                            vec![pos2(middle, axis.y(candle.high)), pos2(middle, axis.y(candle.low))],
                            stroke,
                        );
                        let open = axis.y(candle.open);
                        clip.line(vec![pos2(middle - tick, open), pos2(middle, open)], stroke);
                        let close = axis.y(candle.close);
                        clip.line(vec![pos2(middle, close), pos2(middle + tick, close)], stroke);
                    } else {
                        clip.line(
                            vec![pos2(middle, axis.y(candle.high)), pos2(middle, axis.y(candle.low))],
                            Stroke::new(1.0, color),
                        );
                        let (a, b) = (axis.y(candle.open), axis.y(candle.close));
                        let body = Rect::from_min_max(
                            pos2(middle - wide / 2.0, a.min(b)),
                            pos2(middle + wide / 2.0, a.max(b).max(a.min(b) + 1.0)),
                        );
                        clip.rect_filled(body, Corner::ZERO, color);
                    }
                }
                for average in averages {
                    panel_line(&clip, average, axis, first, end, &x, 1.25);
                }
                if let Some(i) = pointed {
                    if let Some(candle) = candles[i].filter(|c| if c.rose() { *rises } else { *falls }) {
                        let color = if candle.rose() { *rise } else { *fall };
                        tip.push(TipRow::new(
                            Some(color),
                            spec.wording().open.clone(),
                            spec.written(Some(candle.open)),
                        ));
                        tip.push(TipRow::new(
                            None,
                            spec.wording().high.clone(),
                            spec.written(Some(candle.high)),
                        ));
                        tip.push(TipRow::new(
                            None,
                            spec.wording().low.clone(),
                            spec.written(Some(candle.low)),
                        ));
                        tip.push(TipRow::new(
                            None,
                            spec.wording().close.clone(),
                            spec.written(Some(candle.close)),
                        ));
                    }
                    for average in averages {
                        if let Some(value) = average.values.get(i).copied().flatten() {
                            tip.push(TipRow::new(
                                Some(average.color),
                                average.label.clone(),
                                spec.written(Some(value)),
                            ));
                        }
                    }
                }
            }
            Draw::Volume => {
                let Kind::Candles {
                    candles, rise, fall, ..
                } = &kind
                else {
                    continue;
                };
                let wide = (band * 0.6).min(WIDEST);
                for i in first..=end {
                    let Some(candle) = candles[i] else { continue };
                    let Some(volume) = candle.volume else { continue };
                    let tone = if candle.rose() { *rise } else { *fall };
                    let (a, b) = (axis.y(volume), axis.base());
                    let bar = Rect::from_min_max(pos2(x(i) - wide / 2.0, a.min(b)), pos2(x(i) + wide / 2.0, a.max(b)));
                    let rounded = corner.top();
                    clip.rect_filled(bar, rounded, mix_oklab(tone, card, 0.45));
                }
                if let (Some(i), Some(name)) = (pointed, &l.name)
                    && let Some(volume) = candles[i].and_then(|c| c.volume)
                {
                    tip.push(TipRow::new(None, name.clone(), spec.written(Some(volume))));
                }
            }
        }
    }

    let lines: Vec<Down> = downs
        .iter()
        .map(|down| Down {
            label: None,
            ..down.clone()
        })
        .collect();
    for axis in &axes {
        draw_down(painter, t, axis.plot, &lines, x);
    }
    if let (Some(axis), Some(l)) = (axes.first(), laid.first()) {
        // a label goes after the name of the panel, and never past the end of the chart
        let small = small_font(t);
        let named = l.name.as_ref().map_or(rect.left(), |name| {
            axis.plot.left() + painter.width_of(name, &font) + 8.0
        });
        for down in &downs {
            let Some(label) = &down.label else { continue };
            let half = painter.width_of(label, &small) / 2.0;
            let at = x(down.at).max(named + half).min(rect.right() - half);
            painter.text(
                pos2(at, axis.plot.top() - 5.0),
                Anchor::CenterBottom,
                label,
                &small,
                down.color,
            );
        }
    }

    // a drag across the panels moves the part in view; the slider's own grips are over it
    let per = if bands {
        band
    } else {
        width / shown.saturating_sub(1).max(1) as f32
    };
    if zooms {
        s.grip(union, Grip::Pan(-1.0 / f64::from(per.max(f32::EPSILON))));
    }
    if slider {
        let shade = match &kind {
            Kind::Linked { panels, .. } => panels
                .iter()
                .find(|p| p.style.mark != PanelMark::Bar && !p.style.hang)
                .or(panels.first())
                .map(|p| (p.color, p.values.clone())),
            Kind::Candles { candles, .. } => Some((
                t.color("muted-foreground"),
                candles.iter().map(|c| c.map(|c| c.close)).collect(),
            )),
        };
        if let Some((color, values)) = shade {
            let track = Rect::from_min_max(
                pos2(left, rect.bottom() - SLIDER.1 - SLIDER.0),
                pos2(right, rect.bottom() - SLIDER.1),
            );
            zoom_slider(s, track, view, color, &values);
        }
    }
    if let Some(i) = pointed
        && !tip.is_empty()
        && s.held.is_none()
    {
        s.tip(&categories[i], tip);
    }
}

/// The line of `panel` over the places `first` to `end`, broken at its gaps.
fn panel_line(
    painter: &Painter,
    panel: &Panel,
    axis: &Axis,
    first: usize,
    end: usize,
    x: &dyn Fn(usize) -> f32,
    width: f32,
) {
    let point = |i: usize| Some(pos2(x(i), axis.y(panel.values.get(i).copied().flatten()?)));
    let stroke = Stroke::new(width, panel.color.opacity(panel.blur.line));
    draw_line(painter, (first..=end).map(point).collect(), false, stroke, false);
}

/// A linked chart's panel: its bars, rounded at their far ends, or its line over its area.
#[allow(clippy::too_many_arguments)]
fn draw_series(
    painter: &Painter,
    panel: &Panel,
    axis: &Axis,
    first: usize,
    end: usize,
    x: &dyn Fn(usize) -> f32,
    band: f32,
    corner: Corner,
) {
    match panel.style.mark {
        PanelMark::Bar => {
            // the bars 20% apart, rounded at their far ends from the axis
            let wide = band * 0.8;
            let color = panel.color.opacity(panel.blur.mark);
            for i in first..=end {
                let Some(value) = panel.values.get(i).copied().flatten() else {
                    continue;
                };
                if value == 0.0 {
                    continue;
                }
                let (a, b) = (axis.y(value), axis.base());
                let bar = Rect::from_min_max(pos2(x(i) - wide / 2.0, a.min(b)), pos2(x(i) + wide / 2.0, a.max(b)));
                let far_down = a > b;
                let rounded = if far_down { corner.bottom() } else { corner.top() };
                painter.rect_filled(bar, rounded, color);
            }
        }
        PanelMark::Line | PanelMark::Area => {
            if panel.style.mark == PanelMark::Area {
                // the area at 15% from the axis' base to the line, a strip per pair of figures
                let fill = panel.color.opacity(0.15 * panel.blur.area);
                let base = axis.base();
                for i in first..end {
                    let (Some(a), Some(b)) = (
                        panel.values.get(i).copied().flatten(),
                        panel.values.get(i + 1).copied().flatten(),
                    ) else {
                        continue;
                    };
                    let points = vec![
                        pos2(x(i), axis.y(a)),
                        pos2(x(i + 1), axis.y(b)),
                        pos2(x(i + 1), base),
                        pos2(x(i), base),
                    ];
                    painter.polygon(points, fill);
                }
            }
            panel_line(painter, panel, axis, first, end, x, 2.0);
        }
    }
}

/// The zoom slider under the panels, as ECharts' slider in the web's `panelZoom`: the whole axis'
/// figures as a faint line over a grid-colored area, the part in view shaded in `shade` at 14%
/// with its own figures in `shade`, edged in the border and rounded as the marks; a handle at each
/// end to drag, the part in view dragged by its middle or by the bar over its top.
fn zoom_slider(s: &Sheet, track: Rect, view: View, shade: Hsla, values: &[Option<f64>]) {
    let (t, painter) = (s.t, &s.painter);
    let last = view.last;
    let corner = mark_corner(t);
    let along = |place: f64| track.left() + (place / last.max(f64::MIN_POSITIVE)) as f32 * track.width();
    let (from_x, to_x) = (along(view.from), along(view.to));
    let window = Rect::from_min_max(pos2(from_x, track.top()), pos2(to_x, track.bottom()));
    // the figures along the whole axis, then those in view
    let (low, high) = extent(&values.iter().flatten().copied().collect::<Vec<_>>()).unwrap_or((0.0, 1.0));
    let span = (high - low.min(0.0)).max(f64::MIN_POSITIVE);
    let point = |i: usize, v: f64| {
        pos2(
            along(i as f64),
            track.bottom() - ((v - low.min(0.0)) / span) as f32 * (track.height() - 2.0),
        )
    };
    let line: Vec<Pos2> = values
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|v| point(i, v)))
        .collect();
    let grid = grid_color(t);
    let fill_under = |painter: &Painter, color: Hsla| {
        for pair in line.windows(2) {
            let points = vec![
                pair[0],
                pair[1],
                pos2(pair[1].x, track.bottom()),
                pos2(pair[0].x, track.bottom()),
            ];
            painter.polygon(points, color);
        }
    };
    let whole = painter.with_clip_rect(track);
    fill_under(&whole, grid.opacity(0.5));
    whole.line(line.clone(), Stroke::new(1.0, t.color("faint")));
    let inside = painter.with_clip_rect(window);
    fill_under(&inside, shade.opacity(0.25));
    inside.line(line.clone(), Stroke::new(1.0, shade));
    painter.rect_filled(window, 0.0, shade.opacity(0.14));
    painter.rect_stroke(track, corner, Stroke::new(1.0, t.color("border")));
    // the bar over the part in view's top, which drags it
    let bar = Rect::from_min_max(pos2(from_x, track.top() - MOVE_HANDLE), pos2(to_x, track.top()));
    let per = last / f64::from(track.width().max(1.0));
    let lit = |over: Rect, grip: Grip| {
        s.held
            .map_or(s.pointer.is_some_and(|at| over.contains(at)), |held| held == grip)
    };
    let pan = Grip::Pan(per);
    let moved = Rect::from_min_max(bar.min, window.max);
    s.grip(moved, pan);
    painter.rect_filled(
        bar,
        0.0,
        if lit(moved, pan) {
            t.color("muted-foreground")
        } else {
            grid
        },
    );
    // a handle at each end, 8 wide and as tall as the slider, on the card edged in the muted ink
    for (end, x) in [(End::From, from_x), (End::To, to_x)] {
        let handle = Rect::from_center_size(pos2(x, track.center().y), vec2(8.0, track.height()));
        let grip = Grip::End {
            end,
            left: track.left(),
            per,
        };
        let reach = handle.expand(2.0);
        s.grip(reach, grip);
        let edge = if lit(reach, grip) {
            "foreground"
        } else {
            "muted-foreground"
        };
        painter.rect(handle, corner, t.color("card"), Stroke::new(1.0, t.color(edge)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_keep_their_shares_of_the_height() {
        // the web's 320 tall chart: the first panel 22 from the top, the last 58 from the bottom
        let boxes = panel_layout(&[1.0, 1.0], PANEL_TOP, PANEL_BOTTOM, 320.0);
        assert_eq!(boxes[0].0, 22.0);
        assert_eq!(boxes[1].1, 320.0 - 58.0);
        // 28 between the two
        assert!((boxes[1].0 - boxes[0].1 - 28.0).abs() < 0.01);
        // one of weight 3 three times as tall as one of 1
        let weighted = panel_layout(&[3.0, 1.0], CANDLE_TOP, LABELS_BOTTOM, 320.0);
        let (a, b) = (weighted[0].1 - weighted[0].0, weighted[1].1 - weighted[1].0);
        assert!((a / b - 3.0).abs() < 0.2, "{a} against {b}");
    }

    #[test]
    fn a_moving_average_waits_for_its_span() {
        let values = [Some(1.0), Some(2.0), Some(3.0), None, Some(5.0), Some(6.0)];
        assert_eq!(
            moving_average(&values, 2),
            [None, Some(1.5), Some(2.5), None, None, Some(5.5)]
        );
    }

    #[test]
    fn rows_of_one_category_make_one_candle() {
        use crate::data::Cell;
        let row = |day: &str, open: f64, high: f64, low: f64, close: f64, volume: f64| {
            Row::of([
                ("day", Cell::from(day)),
                ("open", Cell::Number(open)),
                ("high", Cell::Number(high)),
                ("low", Cell::Number(low)),
                ("close", Cell::Number(close)),
                ("volume", Cell::Number(volume)),
            ])
        };
        let rows = vec![
            row("Mon", 10.0, 12.0, 9.0, 11.0, 100.0),
            row("Mon", 11.0, 14.0, 10.0, 13.0, 50.0),
            row("Tue", 13.0, 13.5, 11.0, 12.0, 80.0),
        ];
        let fields = Ohlc::new("open", "high", "low", "close").volume("volume");
        let (days, candles) = candles_of(&rows, "day", &fields, None);
        assert_eq!(days, ["Mon", "Tue"]);
        assert_eq!(
            candles[0],
            Some(Candle {
                open: 10.0,
                high: 14.0,
                low: 9.0,
                close: 13.0,
                volume: Some(150.0),
            })
        );
        assert!(candles[0].is_some_and(|c| c.rose()));
        assert!(candles[1].is_some_and(|c| !c.rose()));
    }

    #[test]
    fn a_zoom_opens_by_share_or_by_category() {
        let days: Vec<String> = (1..=11).map(|d| format!("Oct {d}")).collect();
        assert_eq!(opening(None, &days), (0.0, 10.0));
        assert_eq!(opening(Some(&Zoom::Share(50.0, 100.0)), &days), (5.0, 10.0));
        assert_eq!(
            opening(Some(&Zoom::Between("Oct 3".into(), "Oct 6".into())), &days),
            (2.0, 5.0)
        );
    }
}

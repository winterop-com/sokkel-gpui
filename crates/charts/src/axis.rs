//! The axes of the kinds that draw along categories. They have the layout of a category axis and a
//! value axis of ECharts in the chart theme of sokkel-ui.
//!
//! - The grid has a space of 4 at the start and the bottom, and 10 at the end and the top. It grows
//!   to contain the axis labels.
//! - The line of the category axis has the border color, and the lines across from the value axis
//!   have the grid color. The labels are in the muted text color, at the text size of the chart.
//! - The axes are upright (categories along, values up) or sideways (categories down, values
//!   across).
//! - The categories are in bands (bars) or on the ends of the axis (lines).
//! - A two-axis chart has a second value axis on the right.

use gpui::Hsla;
use sokkel_gpui::Tokens;

use crate::look::{axis_font, grid_color, label_every, small_font};
use crate::pen::{Anchor, Face, Painter, Pos2, Rect, Stroke, len, pos2, vec2};
use crate::sheet::{Places, Sheet};
use crate::ticks;

/// A value axis' range and step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale {
    pub low: f64,
    pub high: f64,
    pub step: f64,
}

impl Scale {
    /// About `steps` round steps over `low` to `high`, reaching zero unless `fit`, its ends where
    /// `min` and `max` fix them, each step at least `least` where one is given, as ECharts' value
    /// axis with `minInterval`.
    pub fn new(
        low: f64,
        high: f64,
        fit: bool,
        steps: usize,
        (min, max): (Option<f64>, Option<f64>),
        least: Option<f64>,
    ) -> Self {
        let (mut low, mut high) = (min.unwrap_or(low), max.unwrap_or(high));
        if !fit {
            // an end that is fixed does not reach for zero
            low = if min.is_none() { low.min(0.0) } else { low };
            high = if max.is_none() { high.max(0.0) } else { high };
        }
        if low > high {
            // every figure is past the fixed end: the range between them, as ECharts turns it
            let (low, high, step) = ticks::value_ticks_in(high, low, true, steps, least);
            return Self { low, high, step };
        }
        let (start, end, step) = ticks::value_ticks_in(low, high, true, steps, least);
        Self {
            low: min.unwrap_or(start),
            high: max.filter(|max| *max > low).unwrap_or(end),
            step,
        }
    }

    /// A scale of `count` steps from `low`, each a round step reaching `high`: a second axis'
    /// ticks lined up with the first's, as ECharts' `alignTicks`, the step at least `least` where
    /// one is given (the end then reaching past `high`), as the web's `alignedExtent`: the least
    /// step of 1, 2, 3 or 5 times a power of ten whose steps reach the top figure.
    pub fn aligned(low: f64, high: f64, count: usize, least: Option<f64>) -> Self {
        let low = low.min(0.0);
        let high = high.max(0.0);
        let count = count.max(1) as f64;
        let raw = ticks::at_least((high - low) / count, least);
        if !raw.is_finite() || raw <= 0.0 {
            return Self {
                low,
                high: low + count,
                step: 1.0,
            };
        }
        let first = raw.log10().floor() as i32;
        let steps = (first..=first + 2).flat_map(|power| [1.0, 2.0, 3.0, 5.0].map(|by| by * 10f64.powi(power)));
        let scales = steps.filter(|step| *step >= raw * (1.0 - 1e-9)).map(|step| {
            let start = (low / step + 1e-9).floor() * step;
            Self {
                low: start,
                high: start + step * count,
                step,
            }
        });
        let reaches = |scale: &Self| scale.high >= high - scale.step * 1e-9;
        scales
            .into_iter()
            .find(reaches)
            .unwrap_or(Self { low, high, step: raw })
    }

    /// One scale that holds all of `of`, for charts read against each other.
    pub fn over(of: impl IntoIterator<Item = Scale>) -> Option<Self> {
        let of: Vec<_> = of.into_iter().collect();
        let low = of.iter().map(|one| one.low).reduce(f64::min)?;
        let high = of.iter().map(|one| one.high).reduce(f64::max)?;
        // the widest keeps its own steps where it holds the others
        let whole = of.iter().find(|one| one.low == low && one.high == high);
        Some(
            whole
                .copied()
                .unwrap_or_else(|| Self::new(low, high, true, 5, (None, None), None)),
        )
    }

    /// The multiples of the step, and the two ends where a fixed range starts or stops between two.
    pub fn ticks(&self) -> Vec<f64> {
        let near = self.step * 1e-6;
        let first = ((self.low + near) / self.step).floor() + 1.0;
        let between = ((self.high - near) / self.step).ceil() - first;
        let mut ticks = vec![self.low];
        // adding zero makes a negative zero a plain one
        ticks.extend((0..between.max(0.0) as usize).map(|i| (first + i as f64) * self.step + 0.0));
        if self.high - self.low > near {
            ticks.push(self.high);
        }
        ticks
    }

    /// Where `value` stands from the start (0) to the end (1).
    pub fn share(&self, value: f64) -> f32 {
        let span = self.high - self.low;
        if span <= 0.0 {
            0.0
        } else {
            ((value - self.low) / span) as f32
        }
    }
}

/// What an axis frame is drawn with.
pub(crate) struct Layout<'a> {
    pub categories: &'a [String],
    /// Categories down the side (the first at the top) and values across.
    pub sideways: bool,
    /// Categories on the axis' ends, as a line's points, rather than in the middle of each band.
    pub edge: bool,
    pub scale: Scale,
    pub tick: &'a dyn Fn(f64) -> String,
    /// A second value axis on the right, its ticks written its own way; no lines across.
    pub right: Option<(Scale, &'a dyn Fn(f64) -> String)>,
    /// The value axis' lines across; a bullet draws none.
    pub grid: bool,
    /// No value axis at all, and the categories in the code face.
    pub quiet: bool,
    /// The value axes' names, written over them.
    pub names: (Option<&'a str>, Option<&'a str>),
    /// The room over the grid, 10 by default, more for a marked category's label.
    pub top: f32,
    /// Every nth category labeled; as many as fit when `None`.
    pub every: Option<usize>,
}

impl<'a> Layout<'a> {
    pub fn new(categories: &'a [String], scale: Scale, tick: &'a dyn Fn(f64) -> String) -> Self {
        Self {
            categories,
            sideways: false,
            edge: false,
            scale,
            tick,
            right: None,
            grid: true,
            quiet: false,
            names: (None, None),
            top: 10.0,
            every: None,
        }
    }
}

/// The plot an axis frame leaves for the marks, and where categories and values fall in it.
pub(crate) struct Plot {
    pub rect: Rect,
    pub sideways: bool,
    pub edge: bool,
    pub count: usize,
    pub scale: Scale,
    pub right: Option<Scale>,
}

impl Plot {
    /// The length of the category axis.
    fn along(&self) -> f32 {
        if self.sideways {
            self.rect.height()
        } else {
            self.rect.width()
        }
    }

    /// One category's band along the category axis.
    pub fn band(&self) -> f32 {
        if self.edge {
            self.along() / self.count.saturating_sub(1).max(1) as f32
        } else {
            self.along() / self.count.max(1) as f32
        }
    }

    /// Where category `i` stands along the category axis: x upright, y sideways.
    pub fn at(&self, i: usize) -> f32 {
        let offset = if self.edge {
            self.band() * i as f32
        } else {
            self.band() * (i as f32 + 0.5)
        };
        if self.sideways {
            self.rect.top() + offset
        } else {
            self.rect.left() + offset
        }
    }

    /// Where `value` stands on a value axis: y upright, x sideways.
    fn on(&self, scale: &Scale, value: f64) -> f32 {
        let share = scale.share(value);
        if self.sideways {
            self.rect.left() + share * self.rect.width()
        } else {
            self.rect.bottom() - share * self.rect.height()
        }
    }

    pub fn value(&self, value: f64) -> f32 {
        self.on(&self.scale, value)
    }

    /// Where `value` stands on the right axis, or the left one without it.
    pub fn right_value(&self, value: f64) -> f32 {
        self.on(self.right.as_ref().unwrap_or(&self.scale), value)
    }

    /// The point of category `i` at `value`.
    pub fn point(&self, i: usize, value: f64) -> Pos2 {
        if self.sideways {
            pos2(self.value(value), self.at(i))
        } else {
            pos2(self.at(i), self.value(value))
        }
    }

    /// A rect across category `i`'s band, `thick` of it centered (or offset by `shift` from its
    /// middle), from `from` to `to` on the value axis.
    pub fn bar(&self, i: usize, shift: f32, thick: f32, from: f32, to: f32) -> Rect {
        let middle = self.at(i) + shift;
        let (a, b) = (from.min(to), from.max(to));
        if self.sideways {
            Rect::from_min_max(pos2(a, middle - thick / 2.0), pos2(b, middle + thick / 2.0))
        } else {
            Rect::from_min_max(pos2(middle - thick / 2.0, a), pos2(middle + thick / 2.0, b))
        }
    }

    /// The pen for the marks: a figure past the value axis' ends is cut there, with a pixel for a
    /// line along the edge.
    pub fn marks(&self, painter: &Painter) -> Painter {
        const FAR: f32 = 100_000.0;
        painter.with_clip_rect(
            self.rect
                .expand2(if self.sideways { vec2(1.0, FAR) } else { vec2(FAR, 1.0) }),
        )
    }

    /// The category under the pointer, if it is over the plot: the nearest on the ends, the band's
    /// own in bands.
    pub fn hovered(&self, pointer: Option<Pos2>) -> Option<usize> {
        self.places()?.at(pointer?)
    }

    fn places(&self) -> Option<Places> {
        let room = if self.sideways { vec2(8.0, 0.0) } else { vec2(0.0, 8.0) };
        Some(Places {
            over: self.rect.expand2(room),
            start: if self.sideways {
                self.rect.top()
            } else {
                self.rect.left()
            },
            band: self.band(),
            edge: self.edge,
            sideways: self.sideways,
            first: 0,
            end: self.count.checked_sub(1)?,
        })
    }

    /// The axis pointer behind the bars of category `i`: a shade of the muted ink at 14 percent
    /// across its band.
    pub fn shade(&self, painter: &Painter, t: &Tokens, i: usize) {
        let band = self.band();
        let rect = if self.sideways {
            Rect::from_min_max(
                pos2(self.rect.left(), self.at(i) - band / 2.0),
                pos2(self.rect.right(), self.at(i) + band / 2.0),
            )
        } else {
            Rect::from_min_max(
                pos2(self.at(i) - band / 2.0, self.rect.top()),
                pos2(self.at(i) + band / 2.0, self.rect.bottom()),
            )
        };
        painter.rect_filled(rect, 0.0, t.color_at("muted-foreground", 0.14));
    }

    /// The axis pointer at category `i` of a line: a dashed line 1 wide in the muted ink.
    pub fn guide(&self, painter: &Painter, t: &Tokens, i: usize) {
        let x = self.at(i);
        painter.dashed(
            &[pos2(x, self.rect.top()), pos2(x, self.rect.bottom())],
            Stroke::new(1.0, t.color("muted-foreground")),
            4.0,
            4.0,
        );
    }
}

/// Draws the axes in `rect` and returns the plot left for the marks.
pub(crate) fn draw(s: &Sheet, layout: &Layout<'_>) -> Plot {
    let (painter, rect, t) = (&s.painter, s.rect, s.t);
    let font = axis_font(t);
    let small = small_font(t);
    let ink = t.color("muted-foreground");
    let width_of = |text: &str| painter.width_of(text, &font);
    let names = category_font(t, layout);
    let size = font.size;
    let line = painter.layout("0", &font).size().y;
    let (scale, right) = s
        .shared
        .unwrap_or((layout.scale, layout.right.as_ref().map(|right| right.0)));
    s.scales.set(Some((scale, right)));
    let ticks = if layout.quiet { Vec::new() } else { scale.ticks() };
    let tick_words: Vec<String> = ticks.iter().map(|v| (layout.tick)(*v)).collect();
    let right_words: Vec<(f64, String)> = right
        .zip(layout.right.as_ref())
        .map_or_else(Vec::new, |(scale, (_, tick))| {
            scale.ticks().into_iter().map(|v| (v, tick(v))).collect()
        });
    let named = layout.names.0.is_some() || layout.names.1.is_some();
    let top = if named { layout.top.max(26.0) } else { layout.top };
    let plot = if layout.sideways {
        let side = layout
            .categories
            .iter()
            .map(|c| painter.width_of(c, &names))
            .fold(0.0, f32::max);
        let last = tick_words.last().map_or(0.0, |w| width_of(w));
        Rect::from_min_max(
            pos2(rect.left() + 4.0 + side + 8.0, rect.top() + top),
            pos2(rect.right() - 10.0 - last / 2.0, rect.bottom() - 4.0 - 8.0 - size),
        )
    } else {
        let widest = tick_words.iter().map(|w| width_of(w)).fold(0.0, f32::max);
        let right = right_words.iter().map(|(_, w)| width_of(w)).fold(0.0, f32::max);
        let end = if layout.right.is_some() {
            10.0 + right + 8.0
        } else {
            10.0
        };
        Rect::from_min_max(
            pos2(
                rect.left() + 4.0 + if layout.quiet { 0.0 } else { widest + 8.0 },
                rect.top() + top + size / 2.0,
            ),
            pos2(rect.right() - end, rect.bottom() - 4.0 - 8.0 - size),
        )
    };
    let frame = Plot {
        rect: plot,
        sideways: layout.sideways,
        edge: layout.edge,
        count: layout.categories.len(),
        scale,
        right,
    };
    let grid = Stroke::new(1.0, grid_color(t));
    // the value axis: its lines across and its labels, hiding a label over the one before it
    let mut last_end = f32::NEG_INFINITY;
    for (value, words) in ticks.iter().zip(&tick_words) {
        let at = frame.value(*value);
        if layout.sideways {
            if layout.grid {
                painter.vline(at, plot.y_range(), grid);
            }
            let wide = width_of(words);
            if at - wide / 2.0 > last_end + 4.0 {
                painter.text(pos2(at, plot.bottom() + 8.0), Anchor::CenterTop, words, &font, ink);
                last_end = at + wide / 2.0;
            }
        } else {
            if layout.grid {
                painter.hline(plot.x_range(), at, grid);
            }
            // a label over the one under it is hidden, as `hideOverlap`
            if last_end == f32::NEG_INFINITY || last_end - at >= line {
                painter.text(pos2(plot.left() - 8.0, at), Anchor::RightCenter, words, &font, ink);
                last_end = at;
            }
        }
    }
    let mut last_right = f32::NEG_INFINITY;
    for (value, words) in &right_words {
        let at = frame.right_value(*value);
        if last_right != f32::NEG_INFINITY && last_right - at < line {
            continue;
        }
        last_right = at;
        painter.text(pos2(plot.right() + 8.0, at), Anchor::LeftCenter, words, &font, ink);
    }
    if let Some(name) = layout.names.0 {
        painter.text(
            pos2(plot.left(), plot.top() - size / 2.0 - 8.0),
            Anchor::LeftBottom,
            name,
            &small,
            ink,
        );
    }
    if let Some(name) = layout.names.1 {
        painter.text(
            pos2(plot.right(), plot.top() - size / 2.0 - 8.0),
            Anchor::RightBottom,
            name,
            &small,
            ink,
        );
    }
    // the category axis' line, at zero where the value axis reaches it, as ECharts' `onZero`
    let zero = if scale.low <= 0.0 && scale.high >= 0.0 {
        0.0
    } else {
        scale.low
    };
    let base = frame.value(zero);
    let rule = Stroke::new(1.0, t.color("border"));
    if layout.sideways {
        painter.vline(base, plot.y_range(), rule);
    } else {
        painter.hline(plot.x_range(), base, rule);
    }
    category_labels(painter, t, &frame, layout, line, (rect.left(), rect.right()));
    for i in 0..frame.count {
        s.stop(if frame.sideways {
            pos2(plot.center().x, frame.at(i))
        } else {
            pos2(frame.at(i), plot.center().y)
        });
    }
    if let Some(places) = frame.places() {
        s.places(places, layout.categories);
    }
    frame
}

fn category_font(t: &Tokens, layout: &Layout<'_>) -> Face {
    if layout.quiet {
        Face::mono(t, len(t, "chart-text-size"), 400.0)
    } else {
        axis_font(t)
    }
}

/// The category axis' labels: every nth as asked, or as many as fit as ECharts' auto interval
/// picks them; on a line's axis the first and last always, aligned inward, a label too close to
/// them giving way. Upright, each label stays in `room`, the start and the end of the chart.
fn category_labels(
    painter: &Painter,
    t: &Tokens,
    frame: &Plot,
    layout: &Layout<'_>,
    line: f32,
    (start, end): (f32, f32),
) {
    let font = category_font(t, layout);
    let ink = t.color("muted-foreground");
    let categories = layout.categories;
    if categories.is_empty() {
        return;
    }
    let plot = frame.rect;
    if layout.sideways {
        let every = layout.every.unwrap_or_else(|| label_every(line, frame.band())).max(1);
        for (i, name) in categories.iter().enumerate().step_by(every) {
            painter.text(
                pos2(plot.left() - 8.0, frame.at(i)),
                Anchor::RightCenter,
                name,
                &font,
                ink,
            );
        }
        return;
    }
    let under = plot.bottom() + 8.0 + (font.size - line) / 2.0;
    let width = |i: usize| painter.layout(categories[i].clone(), &font).size().x;
    let widest = (0..categories.len()).map(width).fold(0.0, f32::max);
    let every = match layout.every {
        // fewer where so many would run together, in steps of what is asked
        Some(asked) => {
            let fits = (plot.width() / (widest + 8.0)).floor().max(1.0) as usize;
            categories.len().div_ceil(fits).next_multiple_of(asked.max(1)).max(1)
        }
        None => label_every(widest, frame.band()).max(1),
    };
    let picked: Vec<usize> = (0..categories.len()).filter(|i| i % every == 0).collect();
    let clear = |(a, b): (f32, f32), (c, d): (f32, f32)| b + 4.0 <= c || d + 4.0 <= a;
    if layout.every.is_none() && layout.edge && categories.len() > 1 {
        let last = categories.len() - 1;
        let place = |i: usize| {
            let (x, w) = (frame.at(i), width(i));
            match i {
                0 => (x, x + w),
                i if i == last => (x - w, x),
                _ => (x - w / 2.0, x + w / 2.0),
            }
        };
        let mut labels = vec![0];
        labels.extend(picked.iter().copied().filter(|i| *i != 0 && *i != last));
        labels.push(last);
        if labels.len() > 2 && !clear(place(labels[1]), place(0)) {
            labels.remove(1);
        }
        if labels.len() > 2 && !clear(place(labels[labels.len() - 2]), place(last)) {
            labels.remove(labels.len() - 2);
        }
        let mut shown: Vec<usize> = Vec::new();
        for i in labels {
            if shown.last().is_none_or(|kept| clear(place(*kept), place(i))) {
                shown.push(i);
            }
        }
        for i in shown {
            let align = match i {
                0 => Anchor::LeftTop,
                i if i == last => Anchor::RightTop,
                _ => Anchor::CenterTop,
            };
            painter.text(pos2(frame.at(i), under), align, &categories[i], &font, ink);
        }
        return;
    }
    // each label is centered on its category. One that would pass an end of the chart moves in, and the label that it
    // then covers gives way to it
    let place = |i: usize| {
        let w = width(i);
        let from = (frame.at(i) - w / 2.0).min(end - w).max(start);
        (from, from + w)
    };
    let moved = |i: usize| place(i).0 != frame.at(i) - width(i) / 2.0;
    let mut shown: Vec<usize> = Vec::new();
    for i in picked {
        let covers = |kept: &usize| !clear(place(*kept), place(i));
        if shown.last().is_some_and(|kept| moved(*kept) && covers(kept)) {
            continue;
        }
        while moved(i) && shown.last().is_some_and(covers) {
            shown.pop();
        }
        shown.push(i);
    }
    for i in shown {
        painter.text(pos2(place(i).0, under), Anchor::LeftTop, &categories[i], &font, ink);
    }
}

/// A run of points smoothed through each one, as a curve a renderer draws with `smooth`: a
/// cubic through the points, held flat at a turn so it never overshoots a figure.
pub(crate) fn smooth(points: &[Pos2]) -> Vec<Pos2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let n = points.len();
    // the slope at each point, as a monotone cubic picks it: zero at a turn, the mean between
    let secant = |i: usize| {
        let dx = points[i + 1].x - points[i].x;
        if dx.abs() < f32::EPSILON {
            0.0
        } else {
            (points[i + 1].y - points[i].y) / dx
        }
    };
    let slopes: Vec<f32> = (0..n)
        .map(|i| {
            if i == 0 {
                secant(0)
            } else if i == n - 1 {
                secant(n - 2)
            } else {
                let (a, b) = (secant(i - 1), secant(i));
                if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
            }
        })
        .collect();
    let mut out = vec![points[0]];
    for i in 0..n - 1 {
        let (p, q) = (points[i], points[i + 1]);
        let h = q.x - p.x;
        let steps = 8;
        for k in 1..=steps {
            let s = k as f32 / steps as f32;
            let (s2, s3) = (s * s, s * s * s);
            let y = (2.0 * s3 - 3.0 * s2 + 1.0) * p.y
                + (s3 - 2.0 * s2 + s) * h * slopes[i]
                + (-2.0 * s3 + 3.0 * s2) * q.y
                + (s3 - s2) * h * slopes[i + 1];
            out.push(pos2(p.x + h * s, y));
        }
    }
    out
}

/// A band between two runs of points along the same xs, filled a slice at a time (a band is
/// concave in general).
pub(crate) fn fill_between(painter: &Painter, upper: &[Pos2], lower: &[Pos2], color: Hsla) {
    let edge = upper.iter().chain(lower.iter().rev()).copied().collect();
    painter.polygon(edge, color);
}

/// The step nearest to `raw` of 1, 2, 2.5, 5 and 10 times a power of ten, as the web's
/// `niceStep`, nearest by ratio.
pub(crate) fn nice_step(raw: f64) -> f64 {
    if raw.is_nan() || raw <= 0.0 || !raw.is_finite() {
        return 1.0;
    }
    let power = 10f64.powf(raw.log10().floor());
    let distance = |factor: f64| (raw / power / factor).ln().abs();
    let best = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().fold(1.0, |best, factor| {
        if distance(factor) < distance(best) {
            factor
        } else {
            best
        }
    });
    best * power
}

/// `value` rounded up to a whole number of nice steps, as the web's `niceCeil`.
pub(crate) fn nice_ceil(value: f64) -> f64 {
    if value.is_nan() || value <= 0.0 || !value.is_finite() {
        return 1.0;
    }
    let step = nice_step(value / 5.0);
    (value / step - 1e-9).ceil() * step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_aligned_axis_reaches_its_top_figure() {
        let ends = |low, high, count| {
            let scale = Scale::aligned(low, high, count, None);
            (scale.low.round(), scale.high.round(), scale.step.round())
        };
        assert_eq!(ends(-1.0, 14.0, 5), (-5.0, 20.0, 5.0));
        assert_eq!(ends(0.0, 900.0, 5), (0.0, 1000.0, 200.0));
        assert_eq!(ends(0.0, 7.0, 4), (0.0, 8.0, 2.0));
        assert_eq!(ends(-5.0, 12.0, 2), (-20.0, 20.0, 20.0));
        assert_eq!(ends(-5.0, 12.0, 3), (-10.0, 20.0, 10.0));
        assert_eq!(ends(0.0, 0.0, 4), (0.0, 4.0, 1.0));
    }

    #[test]
    fn nice_steps_round_by_ratio() {
        assert_eq!(nice_step(1.4), 1.0);
        assert_eq!(nice_step(1.5), 2.0);
        assert_eq!(nice_step(23.0), 25.0);
        assert_eq!(nice_ceil(87.0), 100.0);
        assert_eq!(nice_ceil(72.0), 80.0);
        assert_eq!(nice_ceil(0.0), 1.0);
    }

    #[test]
    fn a_second_axis_lines_up_with_the_first() {
        let scale = Scale::aligned(0.0, 7.3, 4, None);
        assert_eq!(scale.ticks().len(), 5);
        assert!(scale.high >= 7.3);
        let fixed = Scale::new(0.0, 50.0, false, 5, (Some(0.0), Some(120.0)), None);
        assert_eq!((fixed.low, fixed.high), (0.0, 120.0));
    }

    #[test]
    fn a_fixed_range_ticks_at_round_figures_between_its_ends() {
        // each as ECharts 6.1 ticks it
        let ticks = |low: f64, high: f64, fit: bool, min: Option<f64>, max: Option<f64>| {
            let ticks = Scale::new(low, high, fit, 5, (min, max), None).ticks();
            let clean = ticks.iter().map(|tick| (tick * 1e6).round() / 1e6);
            clean.collect::<Vec<_>>()
        };
        assert_eq!(
            ticks(620.0, 1000.0, false, Some(500.0), None),
            [500.0, 600.0, 700.0, 800.0, 900.0, 1000.0]
        );
        assert_eq!(
            ticks(120.0, 980.0, false, Some(50.0), None),
            [50.0, 200.0, 400.0, 600.0, 800.0, 1000.0]
        );
        assert_eq!(
            ticks(20.0, 80.0, false, Some(5.0), Some(95.0)),
            [5.0, 20.0, 40.0, 60.0, 80.0, 95.0]
        );
        assert_eq!(
            ticks(20.0, 80.0, false, None, Some(95.0)),
            [0.0, 20.0, 40.0, 60.0, 80.0, 95.0]
        );
        assert_eq!(
            ticks(20.0, 80.0, false, Some(-30.0), Some(100.0)),
            [-30.0, 0.0, 30.0, 60.0, 90.0, 100.0]
        );
        assert_eq!(
            ticks(-500.0, -200.0, false, None, Some(-100.0)),
            [-500.0, -400.0, -300.0, -200.0, -100.0]
        );
        assert_eq!(
            ticks(0.2, 0.8, false, Some(0.0), Some(1.0)),
            [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]
        );
        assert_eq!(
            ticks(91.0, 99.0, true, Some(90.0), None),
            [90.0, 92.0, 94.0, 96.0, 98.0, 100.0]
        );
        // every figure is below the start
        assert_eq!(ticks(1.0, 3.0, false, Some(5.0), None), [3.0, 3.5, 4.0, 4.5, 5.0]);
    }

    #[test]
    fn counts_tick_at_whole_figures_with_a_least_step_of_one() {
        // round steps alone tick 0 to 1 at fifths
        assert_eq!(Scale::new(0.0, 1.0, false, 5, (None, None), None).step, 0.2);
        let counts = Scale::new(0.0, 1.0, false, 5, (None, None), Some(1.0));
        assert_eq!(counts.ticks(), vec![0.0, 1.0]);
        assert_eq!(
            Scale::new(0.0, 3.0, false, 5, (None, None), Some(1.0)).ticks(),
            vec![0.0, 1.0, 2.0, 3.0]
        );
        // a step already past the least is kept
        let small = Scale::new(0.0, 9.0, false, 5, (None, None), None);
        let large = Scale::new(0.0, 80.0, false, 5, (None, None), None);
        let over = Scale::over([small, large]);
        assert_eq!(over, Some(large), "the one that holds the other");
        let wide = Scale::new(0.0, 437.0, false, 5, (None, None), Some(1.0));
        assert_eq!((wide.low, wide.high, wide.step), (0.0, 500.0, 100.0));
        // tenths for one place
        let tenths = Scale::new(0.0, 0.3, false, 5, (None, None), Some(0.1));
        assert_eq!(tenths.step, 0.1);
        // a fixed range keeps its ends, its step never under the least
        let fixed = Scale::new(0.0, 1.0, false, 5, (Some(0.0), Some(2.0)), Some(1.0));
        assert_eq!((fixed.low, fixed.high, fixed.step), (0.0, 2.0, 1.0));
        // a second axis lined up with the first keeps its least step, reaching past its figures
        let aligned = Scale::aligned(0.0, 1.0, 4, Some(1.0));
        assert_eq!((aligned.low, aligned.high, aligned.step), (0.0, 4.0, 1.0));
        // a least step that is not a positive figure is no least step
        assert_eq!(Scale::new(0.0, 1.0, false, 5, (None, None), Some(0.0)).step, 0.2);
    }
}

//! The kinds around a center, as the `radar`, `rose`, `gauge` and `rings` kinds of sokkel-ui with
//! ECharts. They are spokes and polygons, wedges in a circle, a figure on a dial, and rings that
//! fill to their figures. Each kind reads the rows of a [`ChartSpec`] and draws them with the
//! painter and the chart tokens.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{Hsla, transparent_black};

use crate::axis::nice_ceil;
use crate::data::{Aggregate, Row, Series, aggregate, aggregate_at, label_of, number_of, share_on};
use crate::kept::{Shelf, kept};
use crate::look::{ChartStep, SERIES_ORDER, axis_font, grid_color, small_font, token_color};
use crate::pen::{Anchor, Face, Pos2, Rect, Stroke, len, pos2, vec2};
use crate::round::{angle_of, draw_band, polar};
use crate::sheet::{Sheet, TipRow};
use crate::spec::{ChartSpec, Fill, GaugeDial};
use crate::ticks::value_ticks_in;

/// Whether `at` is inside the polygon `points`.
fn inside(points: &[Pos2], at: Pos2) -> bool {
    let mut hit = false;
    let mut j = points.len().wrapping_sub(1);
    for i in 0..points.len() {
        let (a, b) = (points[i], points[j]);
        if (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x {
            hit = !hit;
        }
        j = i;
    }
    hit
}

/// A label set at the end of a spoke, its side facing out from the middle.
fn outward(degrees: f32) -> Anchor {
    let (x, y) = (degrees.to_radians().cos(), degrees.to_radians().sin());
    let side = |along: f32| {
        if along > 0.1 {
            0.0
        } else if along < -0.1 {
            1.0
        } else {
            0.5
        }
    };
    Anchor(side(x), side(-y))
}

/// A radar, as the web's `radar` kind: the categories of `x` as spokes from the top
/// counterclockwise, 68% of the room's half round a middle 52% down, `levels` rings (4) as polygons
/// or circles with `round`, in the grid's color; a polygon per series, 1.5 wide with points 4
/// across, faintly filled (14%) unless `fill` is none, a `dashed` series an outline alone. Every
/// spoke runs from 0 to `max` or a round number over the largest figure, save those `rims` ends
/// elsewhere. Under the pointer the polygon is emphasized, the others faded, and its figures said.
pub(crate) fn radar_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let plain = ChartSpec {
        stack: None,
        ..spec.clone()
    };
    let Some(data) = plain.pivot() else {
        return;
    };
    let n = data.categories.len();
    if n == 0 {
        return;
    }
    let shown: Vec<(usize, &Series)> = data
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| spec.shown(&s.name))
        .collect();
    let largest = shown
        .iter()
        .flat_map(|(_, s)| s.values.iter().flatten().copied())
        .fold(0.0, f64::max);
    let rim = spec.max.unwrap_or_else(|| nice_ceil(largest));
    let rims: Vec<f64> = data
        .categories
        .iter()
        .map(|name| {
            spec.rims
                .iter()
                .find(|(one, _)| one == name)
                .map_or(rim, |(_, end)| *end)
        })
        .collect();
    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.52);
    let radius = rect.width().min(rect.height()) / 2.0 * 0.68;
    let angle = |i: usize| 90.0 + 360.0 * i as f32 / n as f32;
    let painter = &s.painter.with_clip_rect(rect);
    let grid = Stroke::new(1.0, grid_color(t));
    let levels = spec.levels.unwrap_or(4).max(1);
    for level in 1..=levels {
        let r = radius * level as f32 / levels as f32;
        if spec.round {
            painter.circle_stroke(center, r, grid);
        } else {
            let ring: Vec<Pos2> = (0..n).map(|i| polar(center, r, angle(i))).collect();
            painter.closed_line(ring, grid);
        }
    }
    let font = axis_font(t);
    for (i, name) in data.categories.iter().enumerate() {
        painter.line(vec![center, polar(center, radius, angle(i))], grid);
        painter.text(
            polar(center, radius + 6.0, angle(i)),
            outward(angle(i)),
            name,
            &font,
            t.color("muted-foreground"),
        );
    }
    let polygons: Vec<Vec<Pos2>> = shown
        .iter()
        .map(|(_, s)| {
            (0..n)
                .map(|i| {
                    let value = s.values.get(i).copied().flatten().unwrap_or(0.0).max(0.0);
                    let share = if rims[i] > 0.0 { value / rims[i] } else { 0.0 };
                    polar(center, radius * share as f32, angle(i))
                })
                .collect()
        })
        .collect();
    // a polygon is stopped at just within a corner of its own that no other lies over
    for (k, points) in polygons.iter().enumerate() {
        let own = points
            .iter()
            .map(|at| center + vec2((at.x - center.x) * 0.97, (at.y - center.y) * 0.97))
            .find(|at| polygons.iter().rposition(|points| inside(points, *at)) == Some(k));
        if let Some(at) = own {
            s.stop(at);
        }
    }
    let hovered = s
        .pointer
        .and_then(|at| polygons.iter().rposition(|points| inside(points, at)))
        .or_else(|| {
            let named = spec.hovered.as_deref()?;
            shown.iter().position(|(_, s)| s.name == named)
        });
    for (k, ((index, series), points)) in shown.iter().zip(&polygons).enumerate() {
        let color = spec.color_of(t, &series.name, *index);
        let blurred = hovered.is_some_and(|h| h != k);
        let (line, area, point) = if blurred {
            (0.2, 0.04 / 0.14, 0.25)
        } else {
            (1.0, 1.0, 1.0)
        };
        let dashed = spec.dashed.contains(&series.name);
        if !dashed && spec.fill != Some(Fill::None) {
            let fill = color.opacity(0.14 * area);
            painter.polygon(points.clone(), fill);
        }
        let stroke = Stroke::new(1.5, color.opacity(line));
        if dashed {
            let mut closed = points.clone();
            closed.push(points[0]);
            painter.dashed(&closed, stroke, 5.0, 2.5);
        } else {
            painter.closed_line(points.clone(), stroke);
            for at in points {
                painter.circle_filled(*at, 2.0, color.opacity(point));
            }
        }
    }
    if let Some(k) = hovered
        && s.pointer.is_some()
    {
        let (_, series) = shown[k];
        let rows: Vec<(Hsla, String, String)> = data
            .categories
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (
                    transparent_black(),
                    name.clone(),
                    spec.written(series.values.get(i).copied().flatten()),
                )
            })
            .collect();
        s.tip(&series.name, rows.into_iter().map(TipRow::from).collect());
    }
}

/// A Nightingale rose, as the web's `rose` kind: the categories of `x` round a circle from the top
/// clockwise, each a wedge 92% of its share of the turn, as long as its figure from 6% to 80% of
/// the room's half; the series of `series` stacked outward in each, parted by the card. A single
/// series takes the color `colors` names for each category. Circles at the value axis' three
/// steps and lines between the categories in the grid's color, the rim in the border's, the
/// categories written outside it. Under the pointer the category is shaded and its figures said.
pub(crate) fn rose_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let plain = ChartSpec {
        stack: None,
        ..spec.clone()
    };
    let Some(data) = plain.pivot() else {
        return;
    };
    let n = data.categories.len();
    if n == 0 {
        return;
    }
    let single = spec.series.is_none() && data.series.len() == 1;
    let shown: Vec<(usize, &Series)> = data
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| spec.shown(&s.name))
        .collect();
    let total = |i: usize| -> f64 {
        shown
            .iter()
            .map(|(_, s)| s.values.get(i).copied().flatten().unwrap_or(0.0).max(0.0))
            .sum()
    };
    let largest = (0..n).map(total).fold(0.0, f64::max);
    let (_, end, step) = value_ticks_in(0.0, largest, false, 3, None);
    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.52);
    let half = rect.width().min(rect.height()) / 2.0;
    let (r0, r1) = (half * 0.06, half * 0.8);
    let r_of = |v: f64| r0 + (r1 - r0) * (v / end).clamp(0.0, 1.0) as f32;
    let band = 360.0 / n as f32;
    // the first category's middle at the top, the rest on clockwise
    let start = |i: usize| 90.0 + band / 2.0 - band * i as f32;
    let painter = &s.painter.with_clip_rect(rect);
    let pointer = s.pointer;
    let hovered = pointer.filter(|at| at.distance(center) <= r1).map(|at| {
        let from_top = (start(0) - angle_of(center, at)).rem_euclid(360.0);
        ((from_top / band) as usize).min(n - 1)
    });
    if let Some(i) = hovered {
        draw_band(
            painter,
            center,
            (r0, r1),
            (start(i), start(i) - band),
            t.color_at("muted-foreground", 0.14),
            Stroke::none(),
        );
    }
    let grid = Stroke::new(1.0, grid_color(t));
    let mut tick = step;
    while tick < end - 1e-9 {
        painter.circle_stroke(center, r_of(tick), grid);
        tick += step;
    }
    for i in 0..n {
        s.stop(polar(center, (r0 + r1) / 2.0, start(i) - band / 2.0));
        painter.line(vec![polar(center, r0, start(i)), polar(center, r1, start(i))], grid);
    }
    painter.circle_stroke(center, r1, Stroke::new(1.0, t.color("border")));
    let card = t.color("card");
    for (i, name) in data.categories.iter().enumerate() {
        let gap = band * 0.04;
        let (from, to) = (start(i) - gap, start(i) - band + gap);
        let mut reach = 0.0;
        for (index, series) in &shown {
            let Some(value) = series.values.get(i).copied().flatten().filter(|v| *v > 0.0) else {
                continue;
            };
            let color = if single && spec.colors.iter().any(|(one, _)| one == name) {
                spec.color_of(t, name, i)
            } else {
                spec.color_of(t, &series.name, *index)
            };
            let (inner, outer) = (r_of(reach), r_of(reach + value));
            draw_band(
                painter,
                center,
                (inner, outer),
                (from, to),
                color,
                Stroke::new(1.0, card),
            );
            reach += value;
        }
    }
    let font = axis_font(t);
    let mut taken: Vec<Rect> = Vec::new();
    for (i, name) in data.categories.iter().enumerate() {
        let middle = start(i) - band / 2.0;
        let galley = painter.layout(name.clone(), &font);
        let place = outward(middle).place(polar(center, r1 + 8.0, middle), galley.size());
        // a label over one already written is left out, as ECharts' `hideOverlap`
        if taken.iter().any(|one| one.intersects(place)) {
            continue;
        }
        taken.push(place);
        painter.galley(place.min, galley, t.color("muted-foreground"));
    }
    if let Some(i) = hovered {
        let rows: Vec<(Hsla, String, String)> = shown
            .iter()
            .filter_map(|(index, series)| {
                let value = series.values.get(i).copied().flatten()?;
                let name = &data.categories[i];
                let color = if single && spec.colors.iter().any(|(one, _)| one == name) {
                    spec.color_of(t, name, i)
                } else {
                    spec.color_of(t, &series.name, *index)
                };
                Some((color, series.name.clone(), spec.written(Some(value))))
            })
            .collect();
        s.tip(&data.categories[i], rows.into_iter().map(TipRow::from).collect());
    }
}

/// The one figure of a gauge, as `gaugeFigure` on the web. It is the first `y` of all rows,
/// combined by `aggregate` (the default is the sum), or the count of the rows.
pub fn gauge_figure(spec: &ChartSpec) -> Option<f64> {
    let Some(field) = spec.y.first() else {
        return Some(spec.rows.len() as f64);
    };
    let values: Vec<f64> = spec.rows.iter().filter_map(|row| number_of(row.get(field))).collect();
    aggregate(&values, aggregate_at(&spec.aggregate, 0))
}

/// Which step of a scale a figure reaches, as the web's `stepAt`: the last whose `value` it is at
/// or past, the first for none.
pub(crate) fn step_at(value: Option<f64>, steps: &[ChartStep]) -> usize {
    let Some(value) = value.filter(|v| v.is_finite()) else {
        return 0;
    };
    let mut found = 0;
    for (index, step) in steps.iter().enumerate().skip(1) {
        if step.value.is_some_and(|at| value >= at) {
            found = index;
        }
    }
    found
}

/// The number of equal parts between `min` and `max` on the scale of a needle, so that each tick is
/// a round figure. It is the same as `dialSplits` on the web.
pub fn dial_splits(min: f64, max: f64) -> usize {
    let span = max - min;
    let round = |value: f64| {
        let mantissa = value / 10f64.powf(value.log10().floor());
        [1.0, 2.0, 2.5, 5.0].iter().any(|m| (mantissa - m).abs() < 1e-9)
    };
    [5, 4, 6, 8, 3, 10]
        .into_iter()
        .find(|count| span > 0.0 && round(span / *count as f64))
        .unwrap_or(5)
}

/// A gauge, as the web's `gauge` kind: one figure ([`gauge_figure`]) on a dial from `min` (0) to
/// `max` (100) in the shape `dial` names. `arc`, `ring` and `half`: a thick arc in the grid's color
/// filled to the figure in its step's color (or the color `colors` names for `y`), the steps' colors
/// a 3 wide band outside it, the figure in the middle in that color at the chart's figure size (the
/// small one with `small`), `total` under it. `bands`: the steps' colors as the thick arc, a
/// triangle inside it pointing at the figure. `needle`: the steps' colors as a thin arc over ticks
/// and round figures, a needle at the figure over its anchor.
pub(crate) fn gauge_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let value = gauge_figure(spec);
    let (min, max) = (spec.min.unwrap_or(0.0), spec.max.unwrap_or(100.0));
    let named = spec
        .y
        .first()
        .and_then(|y| spec.colors.iter().find(|(one, _)| one == y))
        .map(|(_, token)| token.clone());
    let token_of = |step: Option<&ChartStep>| {
        step.and_then(|s| s.color.clone())
            .or_else(|| named.clone())
            .unwrap_or_else(|| SERIES_ORDER[0].to_owned())
    };
    let steps = &spec.steps;
    let tone_token = token_of(steps.get(step_at(value, steps)));
    let tone = token_color(t, &tone_token);
    // the band: each step to the next one's value, the last to the end
    let band: Vec<(f64, f64, Hsla)> = if steps.is_empty() {
        vec![(0.0, 1.0, tone)]
    } else {
        let mut from = 0.0;
        steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let to = steps
                    .get(i + 1)
                    .and_then(|next| next.value)
                    .map_or(1.0, |v| share_on(v, min, max));
                let piece = (from, to, token_color(t, &token_of(Some(step))));
                from = to;
                piece
            })
            .collect()
    };
    let (start, end, center_y, band_r, arc_r) = match spec.dial {
        GaugeDial::Arc | GaugeDial::Bands => (215.0, -35.0, 0.6, 0.98, 0.88),
        GaugeDial::Needle => (215.0, -35.0, 0.6, 0.88, 0.88),
        GaugeDial::Ring => (90.0, -270.0, 0.5, 0.98, 0.88),
        GaugeDial::Half => (180.0, 0.0, 0.92, 1.76, 1.6),
    };
    let half = rect.width().min(rect.height()) / 2.0;
    let center = pos2(rect.center().x, rect.top() + rect.height() * center_y);
    // a half circle reaches past the room's half; in a box less than twice as wide as it is tall it
    // is drawn smaller, so it stays within the sides
    let fit = ((rect.width() / 2.0 - 2.0) / (half * band_r)).min(1.0);
    let (band_r, arc_r) = (half * band_r * fit, half * arc_r * fit);
    let deg = |share: f64| start + (end - start) * share as f32;
    let share = value.map_or(0.0, |v| share_on(v, min, max));
    s.say(spec.total.as_ref().map_or_else(String::new, |word| format!("{word} ")) + &spec.written(value));
    let painter = &s.painter.with_clip_rect(rect);
    let paint_band = |r: f32, width: f32| {
        for (from, to, color) in &band {
            if to > from {
                draw_band(
                    painter,
                    center,
                    (r - width, r),
                    (deg(*from), deg(*to)),
                    *color,
                    Stroke::none(),
                );
            }
        }
    };
    let size = if spec.small {
        len(t, "chart-stat-size-small")
    } else {
        len(t, "chart-stat-size")
    };
    let written = value.map_or_else(|| "\u{2014}".to_owned(), |v| spec.written(Some(v)));
    let label = spec.total.as_deref();
    // the figure and its label, each centered `at` its share of the arc's radius under the middle
    let write = |figure_at: f32, label_at: f32| {
        let galley = painter.layout(written.clone(), &Face::semibold(t, size));
        painter.galley(
            pos2(
                center.x - galley.size().x / 2.0,
                center.y + arc_r * figure_at - galley.size().y / 2.0,
            ),
            galley,
            tone,
        );
        if let Some(label) = label {
            painter.text(
                pos2(center.x, center.y + arc_r * label_at),
                Anchor::Center,
                label,
                &axis_font(t),
                t.color("muted-foreground"),
            );
        }
    };
    match spec.dial {
        GaugeDial::Bands => {
            paint_band(arc_r, 14.0);
            let a = deg(share);
            let (base, tip) = (arc_r * 0.58, arc_r * 0.74);
            let across = (a + 90.0).to_radians();
            let side = vec2(across.cos(), -across.sin()) * 7.0;
            let foot = polar(center, base, a);
            painter.polygon(vec![foot + side, polar(center, tip, a), foot - side], tone);
            write(0.04, 0.4);
        }
        GaugeDial::Needle => {
            paint_band(arc_r, 3.0);
            let splits = dial_splits(min, max);
            let outer = arc_r - 3.0 - 4.0;
            for i in 0..=splits * 4 {
                let a = deg(i as f64 / (splits * 4) as f64);
                let (length, width, color) = if i % 4 == 0 {
                    (10.0, 2.0, t.color("muted-foreground"))
                } else {
                    (5.0, 1.0, t.color("faint"))
                };
                painter.line(
                    vec![polar(center, outer, a), polar(center, outer - length, a)],
                    Stroke::new(width, color),
                );
            }
            for i in 0..=splits {
                let at = min + (max - min) * i as f64 / splits as f64;
                painter.text(
                    polar(center, arc_r - 3.0 - 20.0 - 8.0, deg(i as f64 / splits as f64)),
                    Anchor::Center,
                    spec.tick(at, ""),
                    &small_font(t),
                    t.color("muted-foreground"),
                );
            }
            let a = deg(share);
            let across = (a + 90.0).to_radians();
            let side = vec2(across.cos(), -across.sin()) * 2.5;
            painter.polygon(
                vec![center + side, polar(center, arc_r * 0.66, a), center - side],
                t.color("foreground"),
            );
            painter.circle(center, 6.0, t.color("card"), Stroke::new(2.0, t.color("foreground")));
            write(0.58, 0.84);
        }
        GaugeDial::Arc | GaugeDial::Ring | GaugeDial::Half => {
            paint_band(band_r, 3.0);
            let width = if spec.dial == GaugeDial::Half { 12.0 } else { 14.0 };
            draw_band(
                painter,
                center,
                (arc_r - width, arc_r),
                (deg(0.0), deg(1.0)),
                grid_color(t),
                Stroke::none(),
            );
            if share > 0.0 {
                draw_band(
                    painter,
                    center,
                    (arc_r - width, arc_r),
                    (deg(0.0), deg(share)),
                    tone,
                    Stroke::none(),
                );
            }
            let (alone, labeled, title) = match spec.dial {
                GaugeDial::Ring => (0.0, -0.08, 0.3),
                GaugeDial::Half => (-0.22, -0.3, -0.04),
                _ => (0.02, 0.02, 0.46),
            };
            write(if label.is_some() { labeled } else { alone }, title);
        }
    }
}

/// The figure of one ring. Its name is that of its field or its label of `series`.
#[derive(Clone, Debug, PartialEq)]
pub struct RingFigure {
    pub name: String,
    pub value: Option<f64>,
}

/// The figures of a rings chart, with the outermost first, as `ringFigures` on the web. There are
/// three cases:
///
/// - With `series`, there is one ring for each label. Its figure is the first `y` of its rows,
///   combined by `aggregate`, or the count of its rows.
/// - Without `series`, there is one ring for each `y` field, and each is combined in its own way.
/// - Without a `y` field, the figure is the count of the rows.
pub fn ring_figures(spec: &ChartSpec) -> Vec<RingFigure> {
    let count = &spec.wording().count;
    let same = |by: &RingsBy| {
        by.0 == spec.series && by.1 == spec.series_order && by.2 == spec.y && by.3 == spec.aggregate && by.4 == *count
    };
    let read = || {
        let by = (
            spec.series.clone(),
            spec.series_order.clone(),
            spec.y.clone(),
            spec.aggregate.clone(),
            count.clone(),
        );
        (by, read_rings(spec))
    };
    kept(&RINGS, &spec.rows, same, read).as_ref().clone()
}

type RingsBy = (Option<String>, Option<Vec<String>>, Vec<String>, Vec<Aggregate>, String);

thread_local! {
    static RINGS: Shelf<RingsBy, Vec<RingFigure>> = const { RefCell::new(Vec::new()) };
}

fn read_rings(spec: &ChartSpec) -> Vec<RingFigure> {
    let combine = |rows: &[&Row], field: Option<&String>, index: usize| match field {
        None => Some(rows.len() as f64),
        Some(field) => {
            let values: Vec<f64> = rows.iter().filter_map(|row| number_of(row.get(field))).collect();
            aggregate(&values, aggregate_at(&spec.aggregate, index))
        }
    };
    if let Some(field) = &spec.series {
        let mut by_label: HashMap<String, Vec<&Row>> = HashMap::new();
        for row in spec.rows.iter() {
            by_label.entry(label_of(row.get(field))).or_default().push(row);
        }
        return spec
            .distinct(field, spec.series_order.as_deref())
            .into_iter()
            .map(|name| RingFigure {
                value: combine(by_label.get(&name).map_or(&[], Vec::as_slice), spec.y.first(), 0),
                name,
            })
            .collect();
    }
    let every: Vec<&Row> = spec.rows.iter().collect();
    if spec.y.is_empty() {
        return vec![RingFigure {
            name: spec.wording().count.clone(),
            value: Some(spec.rows.len() as f64),
        }];
    }
    spec.y
        .iter()
        .enumerate()
        .map(|(index, field)| RingFigure {
            name: field.clone(),
            value: combine(&every, Some(field), index),
        })
        .collect()
}

/// Rings, as the web's `rings` kind: one per [`ring_figures`] from the outermost in, each 12 thick,
/// or thinner where the room holds no more, and parted from the next by the card 2 wide, 92% of the room's half at the outermost, filling
/// from the top clockwise to its figure's share of `min` (0) to `max` (100) over a track in the
/// grid's color. The figures are written in the middle in their rings' colors, at the chart's
/// figure size for one ring, else in lines 1.5 the text size apart. Hidden rings drop out.
pub(crate) fn rings_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let figures: Vec<(Hsla, RingFigure)> = ring_figures(spec)
        .into_iter()
        .enumerate()
        .map(|(index, figure)| (spec.color_of(t, &figure.name, index), figure))
        .filter(|(_, figure)| spec.shown(&figure.name))
        .collect();
    let (min, max) = (spec.min.unwrap_or(0.0), spec.max.unwrap_or(100.0));
    let center = rect.center();
    let outer = rect.width().min(rect.height()) / 2.0 * 0.92;
    let painter = &s.painter.with_clip_rect(rect);
    let card = Stroke::new(2.0, t.color("card"));
    let pointer = s.pointer;
    let mut hovered = None;
    let thick = (outer / figures.len().max(1) as f32).min(12.0);
    for (index, (color, figure)) in figures.iter().enumerate() {
        let r = outer - thick * index as f32;
        let ring = (r - thick, r);
        let share = figure.value.map_or(0.0, |v| share_on(v, min, max)) as f32;
        let filled = 90.0 - 360.0 * share;
        if share < 1.0 {
            draw_band(painter, center, ring, (filled, -270.0), grid_color(t), card);
        }
        if share > 0.0 {
            draw_band(painter, center, ring, (90.0, filled), *color, card);
        }
        if share > 0.0 {
            s.stop(polar(center, r - thick / 2.0, 90.0 - 180.0 * share));
        }
        if let Some(at) = pointer {
            let d = at.distance(center);
            let from_top = (90.0 - angle_of(center, at)).rem_euclid(360.0);
            if d >= ring.0 && d <= ring.1 && from_top <= 360.0 * share {
                hovered = Some(index);
            }
        }
    }
    let single = figures.len() == 1;
    let body = t.text("xs").size;
    let line = (body * 1.5).round();
    let count = figures.len() as f32;
    for (index, (color, figure)) in figures.iter().enumerate() {
        let size = if single { len(t, "chart-stat-size") } else { body };
        let galley = painter.layout(spec.written(figure.value), &Face::semibold(t, size));
        let y = center.y + (index as f32 - (count - 1.0) / 2.0) * line;
        painter.galley(
            pos2(center.x - galley.size().x / 2.0, y - galley.size().y / 2.0),
            galley,
            *color,
        );
    }
    if let Some(index) = hovered {
        let (color, figure) = &figures[index];
        s.tip(
            "",
            vec![(*color, figure.name.clone(), spec.written(figure.value))]
                .into_iter()
                .map(TipRow::from)
                .collect(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Cell;

    #[test]
    fn splits_land_on_round_figures() {
        assert_eq!(dial_splits(0.0, 100.0), 5);
        assert_eq!(dial_splits(0.0, 60.0), 6);
    }

    #[test]
    fn the_rings_of_many_rows_are_read_once_by_label() {
        let row = |at: usize| {
            Row::of([
                ("job", Cell::from(["a", "b"][at % 2])),
                ("took", Cell::Number(at as f64)),
            ])
        };
        let of = |count: usize| {
            let rows: Vec<Row> = (0..count).map(row).collect();
            ChartSpec::new(rows).series("job").y("took").aggregate(Aggregate::Max)
        };
        let figures = |spec: &ChartSpec| -> Vec<(String, Option<f64>)> {
            ring_figures(spec)
                .into_iter()
                .map(|one| (one.name, one.value))
                .collect()
        };
        assert_eq!(
            figures(&of(4)),
            [("a".to_owned(), Some(2.0)), ("b".to_owned(), Some(3.0))]
        );
        let many = of(2000);
        assert_eq!(
            figures(&many),
            [("a".to_owned(), Some(1998.0)), ("b".to_owned(), Some(1999.0))]
        );
        figures(&many);
        assert_eq!(RINGS.with_borrow(Vec::len), 1);
        assert_eq!(figures(&many.clone().aggregate(Aggregate::Min))[0].1, Some(0.0));
        assert_eq!(RINGS.with_borrow(Vec::len), 2);
    }
}

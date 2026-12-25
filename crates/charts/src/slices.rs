//! A circle's slices, a grid of shaded cells and a field of points.

use gpui::Hsla;
use sokkel_gpui::TextRole;

use crate::data::{distinct, extent, label_of, number_of, places};
use crate::look::{Blur, along, axis_font, grid_color, label_every, mark_corner, scale_stops, small_font};
use crate::pen::{Anchor, Face, Painter, Pos2, Rect, Stroke, len, pos2, vec2};
use crate::sheet::{Sheet, TipRow};
use crate::spec::ChartSpec;
use crate::ticks::{steps_for, value_ticks, value_ticks_in};

/// One slice of a ring or a pie: its color and its figure.
pub(crate) struct Slice {
    pub color: Hsla,
    pub value: f64,
    /// Drawn emphasized, as a legend's hovered entry asks.
    pub emphasized: bool,
}

/// Slices of a circle from the top clockwise, each its share of the whole, 1 degree apart and
/// edged in the card `edge` wide: a ring from `inner` to `outer`, or a pie with `inner` 0. The
/// slice under the pointer, if any, is emphasized as ECharts' `emphasis.scaleSize` draws it, its
/// outer edge 4 further out, as is one marked `emphasized` (a legend's hovered entry); the slice
/// under the pointer is returned.
pub(crate) fn draw_slices(
    painter: &Painter,
    card: Hsla,
    center: Pos2,
    (inner, outer): (f32, f32),
    slices: &[Slice],
    edge: f32,
    pointer: Option<Pos2>,
) -> Option<usize> {
    let total: f64 = slices.iter().map(|s| s.value.max(0.0)).sum();
    let pad = PAD.to_radians();
    // each slice's angles first, so the one under the pointer is known before any is drawn
    let mut start = -std::f32::consts::FRAC_PI_2;
    let mut spans: Vec<Option<(f32, f32)>> = Vec::with_capacity(slices.len());
    for slice in slices {
        if total <= 0.0 || slice.value <= 0.0 {
            spans.push(None);
            continue;
        }
        let sweep = (slice.value / total) as f32 * std::f32::consts::TAU;
        let (from, to) = (start + pad / 2.0, start + sweep - pad / 2.0);
        start += sweep;
        spans.push((to > from).then_some((from, to)));
    }
    let hovered = pointer.and_then(|p| {
        let d = p.distance(center);
        let mut angle = (p.y - center.y).atan2(p.x - center.x);
        if angle < -std::f32::consts::FRAC_PI_2 {
            angle += std::f32::consts::TAU;
        }
        spans
            .iter()
            .position(|span| span.is_some_and(|(from, to)| d >= inner && d <= outer && angle >= from && angle <= to))
    });
    for (index, (slice, span)) in slices.iter().zip(&spans).enumerate() {
        let Some((from, to)) = *span else { continue };
        let lifted = hovered.map_or(slice.emphasized, |at| at == index);
        let outer = if lifted { outer + 4.0 } else { outer };
        let steps = ((to - from) / 0.03).ceil().max(2.0) as usize;
        let at = |r: f32, a: f32| pos2(center.x + r * a.cos(), center.y + r * a.sin());
        let mut points: Vec<Pos2> = (0..=steps)
            .map(|i| at(outer, from + (to - from) * i as f32 / steps as f32))
            .collect();
        if inner > 0.0 {
            points.extend(
                (0..=steps)
                    .rev()
                    .map(|i| at(inner, from + (to - from) * i as f32 / steps as f32)),
            );
        } else {
            points.push(center);
        }
        painter.polygon(points.clone(), slice.color);
        painter.closed_line(points, Stroke::new(edge, card));
    }
    hovered
}

/// The degrees between two slices; one narrower than that is not drawn.
const PAD: f32 = 1.0;

/// The angle through the middle of each slice that is drawn.
fn slice_middles(slices: &[Slice]) -> Vec<f32> {
    let total: f64 = slices.iter().map(|slice| slice.value.max(0.0)).sum();
    let mut start = -std::f32::consts::FRAC_PI_2;
    slices
        .iter()
        .filter(|slice| slice.value > 0.0)
        .filter_map(|slice| {
            let sweep = (slice.value / total) as f32 * std::f32::consts::TAU;
            start += sweep;
            (sweep > PAD.to_radians()).then_some(start - sweep / 2.0)
        })
        .collect()
}

/// A pie, or a ring with its total in the middle, as the web's `pie` and `donut` kinds: the circle
/// 82% of the room's half, a ring's hole 58%, a slice per category from the top clockwise.
pub(crate) fn slices_chart(s: &Sheet, spec: &ChartSpec, hole: bool) {
    let (t, rect, painter) = (s.t, s.rect, &s.painter);
    let Some(data) = spec.pivot() else {
        return;
    };
    let values = data.series.first().map(|s| s.values.clone()).unwrap_or_default();
    // a slice the legend hides is left out, the others keeping their colors and taking its room
    let shown: Vec<usize> = (0..data.categories.len())
        .filter(|index| spec.shown(&data.categories[*index]))
        .collect();
    let slices: Vec<Slice> = shown
        .iter()
        .map(|index| Slice {
            color: spec.color_of(t, &data.categories[*index], *index),
            value: values.get(*index).copied().flatten().unwrap_or(0.0),
            emphasized: spec.hovered.as_ref() == Some(&data.categories[*index]),
        })
        .collect();
    let center = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;
    let (inner, outer) = if hole {
        (radius * 0.58, radius * 0.82)
    } else {
        (0.0, radius * 0.82)
    };
    for middle in slice_middles(&slices) {
        s.stop(center + vec2(middle.cos() * outer * 0.8, middle.sin() * outer * 0.8));
    }
    let hovered = draw_slices(
        painter,
        t.color("card"),
        center,
        (inner, outer),
        &slices,
        if hole { 2.0 } else { 1.0 },
        s.pointer,
    );
    let total: f64 = values.iter().flatten().sum();
    if hole && let Some(word) = &spec.total {
        let figure = painter.layout(spec.written(Some(total)), &Face::semibold(t, len(t, "chart-stat-size")));
        let below = painter.layout(word, &Face::role(t, TextRole::Help));
        let tall = figure.size().y + 2.0 + below.size().y;
        let top = center.y - tall / 2.0;
        let (fw, bw, bh) = (figure.size().x, below.size().x, below.size().y);
        painter.galley(pos2(center.x - fw / 2.0, top), figure, t.color("foreground"));
        painter.galley(
            pos2(center.x - bw / 2.0, top + tall - bh),
            below,
            t.color("muted-foreground"),
        );
    }
    if let Some(index) = hovered {
        let value = slices[index].value;
        let share = if total == 0.0 { 0.0 } else { value / total * 100.0 };
        let row = TipRow::new(
            Some(slices[index].color),
            data.categories[shown[index]].clone(),
            format!("{} ({share:.1}%)", spec.written(Some(value))),
        );
        s.tip("", vec![row]);
    }
}

/// A heatmap, as the web's `heatmap` kind: `x`'s categories along, `series` down (the first at the
/// top), each cell shaded on a scale from the smallest to the largest figure through the scale's
/// tokens (the palette's first by default), with the scale and its ends beside the grid where
/// `show_scale` asks.
pub(crate) fn heatmap_chart(s: &Sheet, spec: &ChartSpec) {
    let (t, rect, painter) = (s.t, s.rect, &s.painter);
    let Some(data) = spec.pivot() else {
        return;
    };
    let values: Vec<f64> = data
        .series
        .iter()
        .flat_map(|s| s.values.iter().flatten().copied())
        .collect();
    let scale: Vec<String> = if spec.scale.is_empty() {
        vec![spec.palette_token(0).unwrap_or("chart-2").to_owned()]
    } else {
        spec.scale.clone()
    };
    let stops = scale_stops(t, &scale);
    let span = extent(&values);
    let low = spec.min.or(span.map(|s| s.0)).unwrap_or(0.0);
    let high = spec.max.or(span.map(|s| s.1)).unwrap_or(1.0);
    let font = axis_font(t);
    let ink = t.color("muted-foreground");
    let names: Vec<&str> = data.series.iter().map(|s| s.name.as_str()).collect();
    let width_of = |text: &str| painter.layout(text, &font).size().x;
    let line = painter.layout("0", &font).size().y;
    let label_width = names.iter().map(|n| width_of(n)).fold(0.0, f32::max);
    // the scale's ends, written as the value axis' ticks, over and under a bar 8 wide and 100 tall
    let ends = [spec.tick(high, &spec.unit), spec.tick(low, &spec.unit)];
    let scale_width = if spec.show_scale {
        ends.iter().map(|e| width_of(e)).fold(8.0, f32::max)
    } else {
        0.0
    };
    let right = if spec.show_scale {
        (scale_width + 4.0).max(44.0)
    } else {
        10.0
    };
    let grid = Rect::from_min_max(
        pos2(rect.left() + 4.0 + label_width + 8.0, rect.top() + 10.0),
        pos2(rect.right() - right, rect.bottom() - 4.0 - line - 8.0),
    );
    let (columns, rows) = (data.categories.len().max(1), data.series.len().max(1));
    let cell = vec2(grid.width() / columns as f32, grid.height() / rows as f32);
    let corner = mark_corner(t);
    let shade = |value: f64| {
        let share = if high > low { (value - low) / (high - low) } else { 1.0 };
        along(&stops, share as f32)
    };
    let pointer = s.pointer;
    let mut hovered = None;
    for (row, series) in data.series.iter().enumerate() {
        for (column, value) in series.values.iter().enumerate() {
            let Some(value) = value else { continue };
            let one = Rect::from_min_size(
                pos2(grid.left() + column as f32 * cell.x, grid.top() + row as f32 * cell.y),
                cell,
            );
            painter.rect_filled(one.shrink(0.5), corner, shade(*value));
            s.stop(one.center());
            if pointer.is_some_and(|p| one.contains(p)) {
                hovered = Some((row, column, *value));
            }
        }
    }
    if let Some((row, column, _)) = hovered {
        let one = Rect::from_min_size(
            pos2(grid.left() + column as f32 * cell.x, grid.top() + row as f32 * cell.y),
            cell,
        );
        painter.rect_stroke(one.shrink(0.5), corner, Stroke::new(1.0, t.color("foreground")));
    }
    let every_row = label_every(line, cell.y);
    for (row, name) in names.iter().enumerate().step_by(every_row) {
        painter.text(
            pos2(grid.left() - 8.0, grid.top() + (row as f32 + 0.5) * cell.y),
            Anchor::RightCenter,
            name,
            &font,
            ink,
        );
    }
    let widest = data.categories.iter().map(|c| width_of(c)).fold(0.0, f32::max);
    let every_column = spec.label_every.unwrap_or_else(|| label_every(widest, cell.x)).max(1);
    for (column, name) in data.categories.iter().enumerate().step_by(every_column) {
        painter.text(
            pos2(grid.left() + (column as f32 + 0.5) * cell.x, grid.bottom() + 8.0),
            Anchor::CenterTop,
            name,
            &font,
            ink,
        );
    }
    if spec.show_scale {
        let middle = rect.right() - scale_width / 2.0;
        let bar = Rect::from_min_size(pos2(middle - 4.0, rect.top() + 4.0 + line + 4.0), vec2(8.0, 100.0));
        let steps = 24;
        for i in 0..steps {
            let y = |i: usize| bar.bottom() - i as f32 / steps as f32 * bar.height();
            painter.rect_filled(
                Rect::from_min_max(pos2(bar.left(), y(i + 1)), pos2(bar.right(), y(i))),
                0.0,
                along(&stops, (i as f32 + 0.5) / steps as f32),
            );
        }
        painter.text(
            pos2(middle, bar.top() - 4.0),
            Anchor::CenterBottom,
            &ends[0],
            &font,
            ink,
        );
        painter.text(
            pos2(middle, bar.bottom() + 4.0),
            Anchor::CenterTop,
            &ends[1],
            &font,
            ink,
        );
    }
    if let Some((row, column, value)) = hovered {
        let title = format!("{}, {}", data.categories[column], names[row]);
        let measure = match spec.y.first() {
            Some(field) => spec.named(field).to_owned(),
            None => spec.wording().count.clone(),
        };
        s.tip(&title, vec![TipRow::new(None, measure, spec.written(Some(value)))]);
    }
}

/// A scatter's groups: the labels of `series`, or one for all.
pub(crate) fn scatter_groups(spec: &ChartSpec) -> Vec<String> {
    match &spec.series {
        Some(field) => distinct(&spec.rows, field, spec.series_order.as_deref()),
        None => vec![spec.wording().all.clone()],
    }
}

/// A point per row, `x` against `y`, as the web's `scatter` kind: colored by `series`' labels and
/// sized by `value`'s figure (6 to 24 across, by its square root), each point at 70% edged in the
/// card; both axes start at zero unless `fit` fits them to the points, and an axis is named where
/// `field_names` names its field.
pub(crate) fn scatter_chart(s: &Sheet, spec: &ChartSpec) {
    let (t, rect, painter) = (s.t, s.rect, &s.painter);
    let (Some(x), Some(y)) = (spec.x.as_deref(), spec.y.first().map(String::as_str)) else {
        return;
    };
    let groups = scatter_groups(spec);
    let place = places(&groups);
    let sizes: Vec<f64> = match &spec.value {
        Some(field) => spec
            .rows
            .iter()
            .map(|row| number_of(row.get(field)).unwrap_or(0.0))
            .collect(),
        None => Vec::new(),
    };
    let biggest = extent(&sizes).map_or(1.0, |s| s.1).max(1.0);
    // each point: its group, x, y and diameter
    let points: Vec<(usize, f64, f64, f32, usize)> = spec
        .rows
        .iter()
        .enumerate()
        .filter_map(|(at, row)| {
            let group = match &spec.series {
                Some(field) => *place.get(label_of(row.get(field)).as_str())?,
                None => 0,
            };
            // a group the legend hides is left out, the axes fitting what is left
            if !spec.shown(&groups[group]) {
                return None;
            }
            let (px, py) = (number_of(row.get(x))?, number_of(row.get(y))?);
            let size = match &spec.value {
                Some(_) => 6.0 + 18.0 * (sizes[at].max(0.0) / biggest).sqrt() as f32,
                None => 7.0,
            };
            Some((group, px, py, size, at))
        })
        .collect();
    let xs: Vec<f64> = points.iter().map(|p| p.1).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.2).collect();
    let (x0, x1) = extent(&xs).unwrap_or((0.0, 1.0));
    let (y0, y1) = extent(&ys).unwrap_or((0.0, 1.0));
    let (xa, xb, xs_step) = value_ticks(x0, x1, spec.fit);
    let (ya, yb, ys_step) = value_ticks_in(y0, y1, spec.fit, steps_for(rect.height()), spec.value_step());
    let font = axis_font(t);
    let ink = t.color("muted-foreground");
    let line = painter.layout("0", &font).size().y;
    let x_name = spec.field_names.iter().any(|(f, _)| f == x).then(|| spec.named(x));
    let y_name = spec.field_names.iter().any(|(f, _)| f == y).then(|| spec.named(y));
    let ticks = |a: f64, b: f64, step: f64| {
        let count = ((b - a) / step).round() as usize;
        (0..=count).map(move |i| a + step * i as f64)
    };
    let y_labels: Vec<(f64, String)> = ticks(ya, yb, ys_step).map(|v| (v, spec.tick(v, &spec.unit))).collect();
    let x_labels: Vec<(f64, String)> = ticks(xa, xb, xs_step).map(|v| (v, spec.tick(v, ""))).collect();
    let widest = y_labels
        .iter()
        .map(|(_, l)| painter.layout(l.clone(), &font).size().x)
        .fold(0.0, f32::max);
    let top = if y_name.is_some() { 22.0 } else { 10.0 };
    let bottom = if x_name.is_some() { 26.0 } else { 4.0 } + line + 8.0;
    let plot = Rect::from_min_max(
        pos2(rect.left() + 4.0 + widest + 8.0, rect.top() + top),
        pos2(rect.right() - 10.0, rect.bottom() - bottom),
    );
    let at_x = |v: f64| plot.left() + ((v - xa) / (xb - xa)) as f32 * plot.width();
    let at_y = |v: f64| plot.bottom() - ((v - ya) / (yb - ya)) as f32 * plot.height();
    let grid = Stroke::new(1.0, grid_color(t));
    for (value, label) in &y_labels {
        painter.hline(plot.x_range(), at_y(*value), grid);
        painter.text(
            pos2(plot.left() - 8.0, at_y(*value)),
            Anchor::RightCenter,
            label,
            &font,
            ink,
        );
    }
    // the x labels as many as fit, the rest hidden as ECharts' `hideOverlap`
    let mut last_right = f32::NEG_INFINITY;
    for (value, label) in &x_labels {
        painter.vline(at_x(*value), plot.y_range(), grid);
        let galley = painter.layout(label.clone(), &font);
        let left = at_x(*value) - galley.size().x / 2.0;
        if left > last_right + 4.0 {
            painter.galley(pos2(left, plot.bottom() + 8.0), galley.clone(), ink);
            last_right = left + galley.size().x;
        }
    }
    let small = small_font(t);
    if let Some(name) = x_name {
        painter.text(
            pos2(plot.center().x, plot.bottom() + 22.0 + line / 2.0),
            Anchor::CenterTop,
            name,
            &small,
            ink,
        );
    }
    if let Some(name) = y_name {
        painter.text(
            pos2(plot.left(), plot.top() - 6.0),
            Anchor::CenterBottom,
            name,
            &small,
            ink,
        );
    }
    let card = t.color("card");
    let pointer = s.pointer;
    let mut nearest: Option<(f32, usize)> = None;
    for (index, (_, px, py, size, _)) in points.iter().enumerate() {
        let center = pos2(at_x(*px), at_y(*py));
        s.stop(center);
        if let Some(p) = pointer {
            let d = p.distance(center);
            if d <= size / 2.0 + 3.0 && nearest.is_none_or(|(best, _)| d < best) {
                nearest = Some((d, index));
            }
        }
    }
    // the group of the point under the pointer is emphasized, else the legend's hovered one
    let emphasized = nearest
        .map(|(_, index)| groups[points[index].0].clone())
        .or_else(|| spec.hovered.clone());
    // a group's color is looked up once, not for each of its points
    let looks = groups.iter().enumerate().map(|(index, name)| {
        let blur = Blur::of(name, emphasized.as_deref());
        (spec.color_of(t, name, index), blur)
    });
    let looks: Vec<(Hsla, Blur)> = looks.collect();
    for (group, px, py, size, _) in &points {
        let center = pos2(at_x(*px), at_y(*py));
        let (color, blur) = &looks[*group];
        painter.circle(
            center,
            size / 2.0,
            color.opacity(0.7 * blur.mark),
            Stroke::new(1.0, card.opacity(blur.mark)),
        );
    }
    if let Some((_, index)) = nearest {
        let (group, px, py, size, at) = points[index];
        let color = spec.color_of(t, &groups[group], group);
        painter.circle_stroke(pos2(at_x(px), at_y(py)), size / 2.0 + 1.0, Stroke::new(1.5, color));
        let bare = |v: f64| spec.written_bare(v);
        let mut rows = vec![
            TipRow::new(None, spec.named(x), bare(px)),
            TipRow::new(None, spec.named(y), spec.written(Some(py))),
        ];
        if let Some(field) = &spec.value {
            rows.push(TipRow::new(None, spec.named(field), bare(sizes[at])));
        }
        s.tip(&groups[group], rows);
    }
}

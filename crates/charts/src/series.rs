//! Bars, lines, areas and steps: one for each series across the categories, side by side or
//! stacked.

use gpui::Hsla;

use crate::axis::{self, Layout, Plot, Scale, smooth};
use crate::data::{Pivot, Series, extent, format_number_in};
use crate::look::{Blur, draw_across, draw_down, lone_point, mark_corner, mark_room};
use crate::pen::{Corner, Ground, Pos2, Stroke};
use crate::sheet::{Sheet, TipRow};
use crate::spec::{ChartKind, ChartSpec, Fill, Stack};
use crate::ticks::steps_for;

/// The widest a bar is drawn, and in a tight chart.
const WIDEST: (f32, f32) = (28.0, 400.0);

/// Where each figure of each series starts and ends on the value axis: from zero, or in a stack
/// from the end of the last one of its sign.
fn spans(spec: &ChartSpec, series: &[(usize, Series)]) -> Vec<Vec<Option<(f64, f64)>>> {
    let mut ends: Vec<(Option<&str>, Vec<(f64, f64)>)> = Vec::new();
    series
        .iter()
        .map(|(_, entry)| {
            let stack = spec.stack_of(&entry.name);
            let at = ends.iter().position(|(one, _)| *one == stack).unwrap_or_else(|| {
                ends.push((stack, vec![(0.0, 0.0); entry.values.len()]));
                ends.len() - 1
            });
            entry
                .values
                .iter()
                .enumerate()
                .map(|(i, value)| {
                    let value = (*value)?;
                    if stack.is_none() {
                        return Some((0.0, value));
                    }
                    let (up, down) = &mut ends[at].1[i];
                    let end = if value >= 0.0 { up } else { down };
                    let from = *end;
                    *end += value;
                    Some((from, *end))
                })
                .collect()
        })
        .collect()
}

/// Whether no later series of the same stack lies past this figure on its side.
fn ends_stack(spec: &ChartSpec, series: &[(usize, Series)], index: usize, category: usize) -> bool {
    let entry = &series[index].1;
    let Some(value) = entry.values[category] else {
        return false;
    };
    let stack = spec.stack_of(&entry.name);
    stack.is_none()
        || !series[index + 1..].iter().any(|(_, later)| {
            spec.stack_of(&later.name) == stack
                && later.values[category].is_some_and(|other| other != 0.0 && (other > 0.0) == (value > 0.0))
        })
}

fn scale_of(spec: &ChartSpec, spans: &[Vec<Option<(f64, f64)>>], fit: bool, height: f32) -> Scale {
    if spec.stack == Some(Stack::Percent) {
        return Scale {
            low: 0.0,
            high: 100.0,
            step: 25.0,
        };
    }
    let mut reached: Vec<f64> = spans.iter().flatten().flatten().map(|(_, to)| *to).collect();
    reached.extend(spec.targets.iter().map(|target| target.value));
    let (low, high) = extent(&reached).unwrap_or((0.0, 1.0));
    Scale::new(
        low,
        high,
        fit,
        steps_for(height),
        (spec.min, spec.max),
        spec.value_step(),
    )
}

/// Shares are written with one decimal and a percent sign, whatever the figures they are of.
fn written(spec: &ChartSpec, value: f64) -> String {
    if spec.stack == Some(Stack::Percent) {
        spec.share(value)
    } else {
        spec.written(Some(value))
    }
}

/// The figures at one category, a series with none there left out.
fn tip(s: &Sheet, spec: &ChartSpec, data: &Pivot, i: usize) {
    let rows = data
        .series
        .iter()
        .enumerate()
        .filter(|(_, entry)| spec.shown(&entry.name))
        .filter_map(|(index, entry)| {
            let color = spec.color_of(s.t, &entry.name, index);
            Some(TipRow::new(
                Some(color),
                spec.named(&entry.name),
                written(spec, entry.values[i]?),
            ))
        })
        .collect();
    s.tip(&data.categories[i], rows);
}

struct Drawn<'a> {
    data: Pivot,
    /// The series the legend leaves, by their place among all.
    series: Vec<(usize, Series)>,
    spans: Vec<Vec<Option<(f64, f64)>>>,
    hovered: Option<&'a str>,
}

impl<'a> Drawn<'a> {
    fn of(spec: &'a ChartSpec) -> Option<Self> {
        let data = spec.pivot().filter(|data| !data.categories.is_empty())?;
        let series: Vec<(usize, Series)> = data
            .series
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, entry)| spec.shown(&entry.name))
            .collect();
        Some(Self {
            spans: spans(spec, &series),
            hovered: spec.hovered.as_deref().filter(|name| spec.shown(name)),
            series,
            data,
        })
    }
}

/// A series per column of each category's band, those of one stack sharing a column.
pub(crate) fn bars(s: &Sheet, spec: &ChartSpec) {
    let Some(drawn) = Drawn::of(spec) else { return };
    let (t, painter) = (s.t, &s.painter);
    let sideways = spec.horizontal == Some(true);
    let length = if sideways { s.rect.width() } else { s.rect.height() };
    let scale = scale_of(spec, &drawn.spans, false, length);
    let tick = ticks(spec);
    let layout = Layout {
        sideways,
        quiet: spec.quiet,
        every: spec.label_every,
        ..Layout::new(&drawn.data.categories, scale, &tick)
    };
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    if let Some(i) = hovered {
        plot.shade(painter, t, i);
    }
    let mut columns: Vec<Option<&str>> = Vec::new();
    let column_of: Vec<usize> = drawn
        .series
        .iter()
        .map(|(_, entry)| {
            let stack = spec.stack_of(&entry.name);
            match columns.iter().position(|one| stack.is_some() && *one == stack) {
                Some(at) => at,
                None => {
                    columns.push(stack);
                    columns.len() - 1
                }
            }
        })
        .collect();
    let stacked = columns.iter().any(Option::is_some);
    let (apart, widest) = if spec.tight {
        (0.06, WIDEST.1)
    } else if stacked {
        (0.24, WIDEST.0)
    } else {
        (0.2, WIDEST.0)
    };
    let count = columns.len().max(1) as f32;
    let widths = count + 0.3 * (count - 1.0);
    let width = (plot.band() * (1.0 - apart) / widths).min(widest).max(1.0);
    let marks = plot.marks(painter);
    let corner = mark_corner(t);
    for (index, ((place, entry), spans)) in drawn.series.iter().zip(&drawn.spans).enumerate() {
        let blur = Blur::of(&entry.name, drawn.hovered).mark;
        let color = spec.color_of(t, &entry.name, *place).opacity(blur);
        let shift = (column_of[index] as f32 * 1.3 + 0.5 - widths / 2.0) * width;
        for (i, span) in spans.iter().enumerate() {
            let Some((from, to)) = *span else { continue };
            let value = to - from;
            if value == 0.0 && !spec.baseline {
                continue;
            }
            let mut bar = plot.bar(i, shift, width, plot.value(from), plot.value(to));
            if spec.baseline {
                // at least a pixel tall, standing on its own base
                let (grow_x, grow_y) = ((1.0 - bar.width()).max(0.0), (1.0 - bar.height()).max(0.0));
                bar.max.x += grow_x;
                bar.min.y -= grow_y;
            }
            let round = if value == 0.0 || !ends_stack(spec, &drawn.series, index, i) {
                Corner::ZERO
            } else {
                match (sideways, value > 0.0) {
                    (false, true) => corner.top(),
                    (false, false) => corner.bottom(),
                    (true, true) => corner.right(),
                    (true, false) => corner.left(),
                }
            };
            let edge = if value != 0.0 && spec.stack_of(&entry.name).is_some() {
                Stroke::new(1.0, t.color("card"))
            } else {
                Stroke::none()
            };
            marks.rect(bar, round, color, edge);
        }
    }
    if !sideways {
        draw_across(painter, t, plot.rect, &spec.across(t), |v| Some(plot.value(v)), &tick);
    }
    if let Some(i) = hovered {
        tip(s, spec, &drawn.data, i);
    }
}

fn ticks(spec: &ChartSpec) -> impl Fn(f64) -> String + '_ {
    let percent = spec.stack == Some(Stack::Percent);
    move |value: f64| {
        if percent {
            format!("{}%", format_number_in(value, spec.tongue()))
        } else {
            spec.tick(value, &spec.unit)
        }
    }
}

/// The runs of a series between its gaps, each with where it stands over its stack.
fn runs(plot: &Plot, spans: &[Option<(f64, f64)>]) -> Vec<Vec<(Pos2, Pos2)>> {
    let mut runs = vec![Vec::new()];
    // where nothing is stacked under a figure it stands on the axis, which a fitted one lifts
    let floor = |value: f64| value.clamp(plot.scale.low.min(plot.scale.high), plot.scale.high);
    for (i, span) in spans.iter().enumerate() {
        match span {
            Some((from, to)) => {
                let run: &mut Vec<_> = runs.last_mut().expect("a run");
                run.push((plot.point(i, floor(*from)), plot.point(i, *to)));
            }
            None => runs.push(Vec::new()),
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// Each figure held until the next category.
fn stepped(points: &[Pos2]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(points.len() * 2);
    for point in points {
        if let Some(last) = out.last().copied() {
            out.push(Pos2 { x: point.x, y: last.y });
        }
        out.push(*point);
    }
    out
}

/// A line per series, with the area under it as `fill` says.
pub(crate) fn lines(s: &Sheet, spec: &ChartSpec, kind: ChartKind) {
    let Some(drawn) = Drawn::of(spec) else { return };
    let (t, painter) = (s.t, &s.painter);
    let fill = spec.fill.unwrap_or(match kind {
        ChartKind::Area => Fill::Solid,
        _ => Fill::None,
    });
    let fit = spec.fit && spec.stack != Some(Stack::Percent);
    let scale = scale_of(spec, &drawn.spans, fit, s.rect.height());
    let downs = spec.downs(t, &drawn.data.categories);
    let tick = ticks(spec);
    let layout = Layout {
        edge: true,
        quiet: spec.quiet,
        every: spec.label_every,
        top: mark_room(t, &downs),
        ..Layout::new(&drawn.data.categories, scale, &tick)
    };
    let plot = axis::draw(s, &layout);
    let hovered = plot.hovered(s.pointer);
    if let Some(i) = hovered {
        plot.guide(painter, t, i);
    }
    let marks = plot.marks(painter);
    let bent = |points: Vec<Pos2>| match kind {
        ChartKind::Step => stepped(&points),
        _ if spec.smooth => smooth(&points),
        _ => points,
    };
    for ((place, entry), spans) in drawn.series.iter().zip(&drawn.spans) {
        let color = spec.color_of(t, &entry.name, *place);
        let blur = Blur::of(&entry.name, drawn.hovered);
        let dashed = spec.dashed.contains(&entry.name);
        let stacked = spec.stack_of(&entry.name).is_some();
        let stroke = Stroke::new(if dashed { 1.25 } else { 1.5 }, color.opacity(blur.line));
        for run in runs(&plot, spans) {
            let (floor, top): (Vec<Pos2>, Vec<Pos2>) = run.into_iter().unzip();
            if let [alone] = top[..] {
                lone_point(&marks, alone, stroke.color);
                continue;
            }
            let top = bent(top);
            if fill != Fill::None && kind != ChartKind::Line && !dashed {
                let area: Vec<Pos2> = top.iter().copied().chain(bent(floor).into_iter().rev()).collect();
                marks.polygon(area, ground(fill, color, stacked, blur));
            }
            if dashed {
                marks.dashed(&top, stroke, 5.0, 2.5);
            } else {
                marks.line(top, stroke);
            }
        }
    }
    draw_across(painter, t, plot.rect, &spec.across(t), |v| Some(plot.value(v)), &tick);
    draw_down(painter, t, plot.rect, &downs, |i| plot.at(i));
    if let Some(i) = hovered {
        for ((place, entry), spans) in drawn.series.iter().zip(&drawn.spans) {
            if let Some((_, to)) = spans[i].filter(|_| !spec.dashed.contains(&entry.name)) {
                let color = spec.color_of(t, &entry.name, *place);
                painter.circle(plot.point(i, to), 2.5, color, Stroke::new(1.0, t.color("card")));
            }
        }
        tip(s, spec, &drawn.data, i);
    }
}

fn ground(fill: Fill, color: Hsla, stacked: bool, blur: Blur) -> Ground {
    if blur != Blur::NONE {
        return color.opacity(blur.area).into();
    }
    match (fill, stacked) {
        (Fill::Gradient, false) => Ground::Down(color.opacity(0.4), color.opacity(0.04)),
        (Fill::Gradient, true) => Ground::Down(color.opacity(0.55), color.opacity(0.3)),
        (_, false) => color.opacity(0.15).into(),
        (_, true) => color.opacity(0.55).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(a: [Option<f64>; 2], b: [Option<f64>; 2]) -> Vec<(usize, Series)> {
        vec![(0, Series::gappy("a", a)), (1, Series::gappy("b", b))]
    }

    #[test]
    fn a_stack_adds_up_each_sign_apart() {
        let spec = ChartSpec::new(Vec::new()).stack(Stack::Stacked);
        let series = two([Some(3.0), None], [Some(2.0), Some(-1.0)]);
        let spans = spans(&spec, &series);
        assert_eq!(spans[1], [Some((3.0, 5.0)), Some((0.0, -1.0))]);
        assert_eq!(spans[0][1], None);
    }

    #[test]
    fn a_series_named_a_stack_leaves_the_rest_alone() {
        let spec = ChartSpec::new(Vec::new())
            .stacked_in("a", "done")
            .stacked_in("c", "done");
        let mut series = two([Some(3.0), Some(1.0)], [Some(2.0), Some(1.0)]);
        series.push((2, Series::new("c", [4.0, 0.0])));
        let spans = spans(&spec, &series);
        assert_eq!(spans[1][0], Some((0.0, 2.0)));
        assert_eq!(spans[2][0], Some((3.0, 7.0)));
        assert!(!ends_stack(&spec, &series, 0, 0));
        assert!(ends_stack(&spec, &series, 0, 1));
        assert!(ends_stack(&spec, &series, 1, 0));
    }

    #[test]
    fn a_step_holds_each_figure_until_the_next() {
        let at = |x: f32, y: f32| Pos2 { x, y };
        assert_eq!(
            stepped(&[at(0.0, 5.0), at(10.0, 2.0)]),
            [at(0.0, 5.0), at(10.0, 5.0), at(10.0, 2.0)]
        );
    }
}

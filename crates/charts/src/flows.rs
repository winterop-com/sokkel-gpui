//! The kinds with nested fields, flows, a calendar or parallel axes, as the `sunburst`, `sankey`,
//! `calendar` and `parallel` kinds of sokkel-ui with ECharts. Each reads the rows of a
//! [`ChartSpec`] and draws them with the painter and the chart tokens.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui::{Hsla, transparent_black};
use sokkel_gpui::{Day, Tokens};

use crate::axis::Scale;
use crate::data::{Aggregate, PivotSpec, Row, distinct, label_of, number_of, pivot, places};
use crate::kept::{Shelf, kept};
use crate::look::{along, axis_font, mix_oklab, small_font, token_color};
use crate::pen::{Anchor, Pos2, Rect, Stroke, pos2, vec2};
use crate::round::{angle_of, draw_band, polar};
use crate::sheet::{Sheet, TipRow};
use crate::spec::ChartSpec;
use crate::ticks::value_ticks_in;
use crate::treemap::{TreeGroup, nest};

/// The weight a row adds: its `y`, or one where rows are counted.
fn weight_of(row: &Row, y: Option<&str>) -> f64 {
    match y {
        None => 1.0,
        Some(field) => number_of(row.get(field)).unwrap_or(0.0),
    }
}

/// A nesting or flowing kind's top labels in the legend's order: `order` first, then as the rows
/// give them, as the web's `topOf`.
pub(crate) fn top_of(spec: &ChartSpec, field: &str) -> Vec<String> {
    spec.distinct(field, spec.order.as_deref())
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect()
}

/// The rows a nesting or flowing kind draws: those whose first label the legend has not hidden.
fn shown_rows<'a>(spec: &'a ChartSpec, field: &str) -> Vec<&'a Row> {
    spec.rows
        .iter()
        .filter(|row| spec.shown(&label_of(row.get(field))))
        .collect()
}

/// What a tree is read by: its path, its measure and the hidden top labels.
type TreeBy = (Vec<String>, Option<String>, Vec<String>);
/// What a flow is read by, as a tree, and the order of its first stage.
type FlowBy = (TreeBy, Option<Vec<String>>);
type Flows = (Vec<FlowNode>, Vec<FlowLink>);

thread_local! {
    static TREES: Shelf<TreeBy, Vec<TreeGroup>> = const { RefCell::new(Vec::new()) };
    static FLOWS: Shelf<FlowBy, Flows> = const { RefCell::new(Vec::new()) };
}

/// The tree of the rows shown, read one time for the same rows.
fn kept_tree(spec: &ChartSpec, first: &str) -> Rc<Vec<TreeGroup>> {
    let y = spec.y.first();
    let same = |by: &TreeBy| by.0 == spec.path && by.1.as_ref() == y && by.2 == spec.hidden;
    kept(&TREES, &spec.rows, same, || {
        let path: Vec<&str> = spec.path.iter().map(String::as_str).collect();
        let tree = nest(&shown_rows(spec, first), &path, y.map(String::as_str));
        ((spec.path.clone(), y.cloned(), spec.hidden.clone()), tree)
    })
}

/// The flows along `path` of the rows whose first label is not in `hidden`, read one time for the same rows.
pub(crate) fn kept_flows(spec: &ChartSpec, path: &[String], hidden: &[String]) -> Rc<Flows> {
    let y = spec.y.first();
    let same = |by: &FlowBy| by.0.0 == path && by.0.1.as_ref() == y && by.0.2 == hidden && by.1 == spec.order;
    kept(&FLOWS, &spec.rows, same, || {
        let read = |rows: &[Row]| flows(rows, path, y.map(String::as_str), spec.order.as_deref());
        let found = match path.first() {
            Some(first) if !hidden.is_empty() => {
                let shows = |row: &&Row| !hidden.contains(&label_of(row.get(first)));
                read(&spec.rows.iter().filter(shows).cloned().collect::<Vec<_>>())
            }
            _ => read(&spec.rows),
        };
        (
            ((path.to_vec(), y.cloned(), hidden.to_vec()), spec.order.clone()),
            found,
        )
    })
}

/// A node's fill as the web's `painted` gives it: a top branch its own color, a group `colors`
/// names that color, any other a shade of its branch's color, each sibling a step lighter (92% of
/// it over the card down to 56%). Gives the fill and the color its children shade from.
pub(crate) fn tree_fill(
    t: &Tokens,
    spec: &ChartSpec,
    name: &str,
    depth: usize,
    hue: Hsla,
    (index, count): (usize, usize),
) -> (Hsla, Hsla) {
    let named = spec
        .colors
        .iter()
        .find(|(one, _)| one == name)
        .map(|(_, token)| token_color(t, token));
    let own = named.unwrap_or(hue);
    if named.is_some() || depth == 1 {
        return (own, own);
    }
    let share = (92.0 - 36.0 * index as f32 / (count.max(2) - 1) as f32).round() / 100.0;
    (mix_oklab(own, t.color("card"), share), own)
}

/// A treemap of rows, as the web's `treemap` kind: the rows grouped by the fields of `path`,
/// outermost first, each box the sum of `y` over its rows or their count, laid out and painted as
/// [`crate::treemap`] draws them; top branches take the spec's colors in `order`, `colors`
/// names one for a group at any depth, and the legend's hidden branches drop out.
pub(crate) fn treemap_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let Some(first) = spec.path.first() else {
        return;
    };
    let tree = kept_tree(spec, first);
    let top = top_of(spec, first);
    let color = |name: &str| spec.color_of(t, name, top.iter().position(|one| one == name).unwrap_or(0));
    let named = |name: &str| {
        spec.colors
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, token)| token_color(t, token))
    };
    crate::treemap::paint_treemap(s, spec, &tree, &color, &named)
}

/// A sunburst's slice, laid out round the middle.
struct Slice {
    path: Vec<String>,
    depth: usize,
    value: f64,
    from: f32,
    to: f32,
    fill: Hsla,
    leaf: bool,
}

/// A sunburst, as the web's `sunburst` kind: rings from the middle out, one per field of `path`,
/// from 16% to 94% of the room's half, the same grouping and colors as a treemap, each slice its
/// group's share of its parent's, largest first from the top clockwise, edged in the card 1.5 wide
/// and named along its ring where it spans 18 degrees, as ECharts' `minAngle`, a long name running
/// over its edges. A press on a slice with groups under it opens it as the middle; a press on the
/// middle goes back. Under the pointer a slice and those it lies in are emphasized, the rest faded
/// with their names, and its path, figure and share said.
pub(crate) fn sunburst_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let Some(first) = spec.path.first() else {
        return;
    };
    let tree = kept_tree(spec, first);
    let total: f64 = tree.iter().map(|one| one.value).sum();
    let top = top_of(spec, first);
    // the group opened as the middle, by its path
    let mut opened: Vec<String> = s.opened.to_vec();
    let mut level: &[TreeGroup] = &tree;
    let mut root: Option<&TreeGroup> = None;
    let mut hue = transparent_black();
    for (depth, name) in opened.iter().enumerate() {
        let Some((index, found)) = level.iter().enumerate().find(|(_, one)| one.name == *name) else {
            opened.truncate(depth);
            break;
        };
        let place = if depth == 0 {
            top.iter().position(|one| one == name).unwrap_or(0)
        } else {
            index
        };
        hue = tree_fill(t, spec, name, depth + 1, hue, (place, level.len())).1;
        if depth == 0 {
            hue = spec.color_of(t, name, place);
        }
        root = Some(found);
        level = &found.children;
    }
    let deepest = spec.path.len().saturating_sub(opened.len()).max(1);
    let half = rect.width().min(rect.height()) / 2.0;
    let (r0, r1) = (half * 0.16, half * 0.94);
    let ring = (r1 - r0) / deepest as f32;
    let mut slices: Vec<Slice> = Vec::new();
    let base_depth = opened.len();
    #[allow(clippy::too_many_arguments)]
    fn lay(
        t: &Tokens,
        spec: &ChartSpec,
        top: &[String],
        groups: &[TreeGroup],
        (from, to): (f32, f32),
        depth: usize,
        hue: Hsla,
        trail: &[String],
        slices: &mut Vec<Slice>,
    ) {
        let sum: f64 = groups.iter().map(|one| one.value).sum();
        let mut at = from;
        for (index, group) in groups.iter().enumerate() {
            let sweep = if sum > 0.0 {
                (to - from) * (group.value / sum) as f32
            } else {
                0.0
            };
            let (fill, own) = if depth == 1 {
                let place = top.iter().position(|one| *one == group.name).unwrap_or(index);
                let own = spec.color_of(t, &group.name, place);
                (own, own)
            } else {
                tree_fill(t, spec, &group.name, depth, hue, (index, groups.len()))
            };
            let mut path = trail.to_vec();
            path.push(group.name.clone());
            slices.push(Slice {
                path: path.clone(),
                depth,
                value: group.value,
                from: at,
                to: at + sweep,
                fill,
                leaf: group.children.is_empty(),
            });
            lay(
                t,
                spec,
                top,
                &group.children,
                (at, at + sweep),
                depth + 1,
                own,
                &path,
                slices,
            );
            at += sweep;
        }
    }
    lay(
        t,
        spec,
        &top,
        level,
        (0.0, 360.0),
        base_depth + 1,
        hue,
        &opened,
        &mut slices,
    );
    let center = rect.center();
    let radii = |depth: usize| {
        let k = (depth - base_depth - 1) as f32;
        (r0 + ring * k, r0 + ring * (k + 1.0))
    };
    let pointer = s.pointer;
    let hovered = pointer.and_then(|at| {
        let d = at.distance(center);
        let from_top = (90.0 - angle_of(center, at)).rem_euclid(360.0);
        slices.iter().position(|slice| {
            let (inner, outer) = radii(slice.depth);
            d >= inner && d <= outer && from_top >= slice.from && from_top <= slice.to
        })
    });
    let in_middle = pointer.is_some_and(|at| at.distance(center) < r0);
    let painter = &s.painter.with_clip_rect(rect);
    let card = t.color("card");
    let lit = |slice: &Slice| match hovered {
        None => true,
        Some(h) => slices[h].path.starts_with(&slice.path),
    };
    for slice in &slices {
        if slice.to - slice.from <= 0.0 {
            continue;
        }
        let fade = if lit(slice) { 1.0 } else { 0.3 };
        let (inner, outer) = radii(slice.depth);
        let span = (90.0 - slice.from, 90.0 - slice.to);
        draw_band(
            painter,
            center,
            (inner, outer),
            span,
            slice.fill.opacity(fade),
            Stroke::new(1.5, card),
        );
        s.stop(polar(center, (inner + outer) / 2.0, (span.0 + span.1) / 2.0));
    }
    // the group opened, in the middle, in its color
    if let Some(root) = root {
        painter.circle(center, r0, hue, Stroke::new(1.5, card));
        painter.text(
            center,
            Anchor::Center,
            &root.name,
            &small_font(t),
            t.color("foreground"),
        );
    }
    // every slice of 18 degrees or more named along its ring, as ECharts' `minAngle`, a long name
    // running over the slice's edges as it does there; faded with its slice
    let ink = t.color("foreground");
    for slice in &slices {
        if slice.to - slice.from < 18.0 {
            continue;
        }
        let (inner, outer) = radii(slice.depth);
        let middle = 90.0 - (slice.from + slice.to) / 2.0;
        let at = polar(center, (inner + outer) / 2.0, middle);
        let name = slice.path.last().cloned().unwrap_or_default();
        let ink = if lit(slice) { ink } else { ink.opacity(0.3) };
        // along the ring, turned so it never reads upside down
        let mut turn = (90.0 - middle).rem_euclid(360.0);
        if turn > 90.0 && turn <= 270.0 {
            turn -= 180.0;
        }
        painter.turned(at, painter.layout(name, &small_font(t)), ink, turn);
    }
    if in_middle && !opened.is_empty() {
        opened.pop();
        *s.press.borrow_mut() = Some(opened);
    } else if let Some(slice) = hovered.map(|h| &slices[h]).filter(|slice| !slice.leaf) {
        *s.press.borrow_mut() = Some(slice.path.clone());
    }
    if let Some(h) = hovered {
        let slice = &slices[h];
        let share = if total > 0.0 { slice.value / total * 100.0 } else { 0.0 };
        let measure = match spec.y.first() {
            Some(field) => spec.named(field).to_owned(),
            None => spec.wording().count.clone(),
        };
        s.tip(
            &slice.path.join(" / "),
            vec![(
                slice.fill,
                measure,
                format!("{} ({})", spec.written(Some(slice.value)), spec.share(share)),
            )]
            .into_iter()
            .map(TipRow::from)
            .collect(),
        );
    }
}

/// One node of a flow: its stage, its label and its weight.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowNode {
    pub stage: usize,
    pub name: String,
    pub value: f64,
}

/// A band of a flow from one node to the next. The numbers are the places of the nodes in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowLink {
    pub source: usize,
    pub target: usize,
    pub value: f64,
}

/// The rows as flows through the stages of `path`, as `flows` on the web.
///
/// Each label at each stage is a node, with those in `order` first at the first stage. A link goes
/// from the label of a row at one stage to its label at the next stage that has one. The weight is
/// the sum of `y` of its rows, or their count. The result does not include nodes without a flow.
pub fn flows(
    rows: &[Row],
    path: &[String],
    y: Option<&str>,
    order: Option<&[String]>,
) -> (Vec<FlowNode>, Vec<FlowLink>) {
    let mut nodes: Vec<FlowNode> = Vec::new();
    for (stage, field) in path.iter().enumerate() {
        let names = distinct(rows, field, if stage == 0 { order } else { None });
        for name in names.into_iter().filter(|name| !name.is_empty()) {
            nodes.push(FlowNode {
                stage,
                name,
                value: 0.0,
            });
        }
    }
    let mut places: Vec<HashMap<String, usize>> = vec![HashMap::new(); path.len()];
    for (at, node) in nodes.iter().enumerate() {
        places[node.stage].entry(node.name.clone()).or_insert(at);
    }
    let mut links: Vec<FlowLink> = Vec::new();
    let mut joined: HashMap<(usize, usize), usize> = HashMap::new();
    for row in rows {
        let weight = weight_of(row, y);
        let mut from: Option<usize> = None;
        for (stage, field) in path.iter().enumerate() {
            let name = label_of(row.get(field));
            if name.is_empty() {
                continue;
            }
            let Some(&at) = places[stage].get(&name) else {
                continue;
            };
            nodes[at].value += weight;
            if let Some(from) = from {
                let link = *joined.entry((from, at)).or_insert_with(|| {
                    links.push(FlowLink {
                        source: from,
                        target: at,
                        value: 0.0,
                    });
                    links.len() - 1
                });
                links[link].value += weight;
            }
            from = Some(at);
        }
    }
    // the nodes kept, the links renumbered to them
    let kept: Vec<Option<usize>> = {
        let mut next = 0;
        nodes
            .iter()
            .map(|n| {
                (n.value > 0.0).then(|| {
                    next += 1;
                    next - 1
                })
            })
            .collect()
    };
    let links = links
        .into_iter()
        .filter_map(|l| {
            Some(FlowLink {
                source: kept[l.source]?,
                target: kept[l.target]?,
                value: l.value,
            })
        })
        .collect();
    (nodes.into_iter().filter(|n| n.value > 0.0).collect(), links)
}

/// A sankey, as the web's `sankey` kind: a column of nodes 10 wide per field of `path`, first to
/// last, each as tall as the weight through it and 10 from the next, laid out as ECharts lays them
/// (32 rounds of moving each toward the nodes it joins), and a band per link as wide as its weight,
/// curving from its start to its end and shading from one's color to the other's at 30%. Nodes take
/// the color `colors` names for them, or the theme's next, the first stage's in order; each is
/// named 6 after it (before it in the last stage). Under the pointer a node and what it joins are
/// emphasized, the rest faded, and the node or band said.
pub(crate) fn sankey_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    if spec.path.len() < 2 {
        return;
    }
    let y = spec.y.first().map(String::as_str);
    let shown = kept_flows(spec, &spec.path, &spec.hidden);
    let (nodes, links) = &*shown;
    let every = kept_flows(spec, &spec.path, &[]);
    // colors follow every row, hidden or not, so hiding a label leaves the rest as they were
    let first = top_of(spec, &spec.path[0]);
    let mut next = first.len();
    let colors: Vec<(usize, String, Hsla)> = every
        .0
        .iter()
        .map(|node| {
            let place = if node.stage == 0 {
                first.iter().position(|one| *one == node.name).unwrap_or(0)
            } else {
                next += 1;
                next - 1
            };
            (node.stage, node.name.clone(), spec.color_of(t, &node.name, place))
        })
        .collect();
    let color_of = |node: &FlowNode| {
        colors
            .iter()
            .find(|(stage, name, _)| *stage == node.stage && *name == node.name)
            .map_or(t.color("faint"), |(_, _, color)| *color)
    };
    let stages = spec.path.len();
    let room = Rect::from_min_max(
        pos2(rect.left() + 4.0, rect.top() + 8.0),
        pos2(rect.right() - 4.0, rect.bottom() - 8.0),
    );
    let (width, gap) = (10.0, 10.0);
    let column_x = |stage: usize| room.left() + (room.width() - width) * stage as f32 / (stages - 1) as f32;
    // how tall a unit of weight stands: the fullest column fills the height
    let scale = (0..stages)
        .filter_map(|stage| {
            let column: Vec<&FlowNode> = nodes.iter().filter(|n| n.stage == stage).collect();
            let sum: f64 = column.iter().map(|n| n.value).sum();
            (sum > 0.0).then(|| (room.height() - gap * (column.len() as f32 - 1.0)).max(1.0) / sum as f32)
        })
        .fold(f32::INFINITY, f32::min);
    if !scale.is_finite() {
        return;
    }
    let tall: Vec<f32> = nodes.iter().map(|n| n.value as f32 * scale).collect();
    let mut top: Vec<f32> = vec![0.0; nodes.len()];
    for stage in 0..stages {
        let mut at = room.top();
        for (i, node) in nodes.iter().enumerate() {
            if node.stage == stage {
                top[i] = at;
                at += tall[i] + gap;
            }
        }
    }
    let settle = |top: &mut Vec<f32>| {
        for stage in 0..stages {
            let mut column: Vec<usize> = (0..nodes.len()).filter(|i| nodes[*i].stage == stage).collect();
            column.sort_by(|a, b| top[*a].total_cmp(&top[*b]));
            let mut at = room.top();
            for &i in &column {
                top[i] = top[i].max(at);
                at = top[i] + tall[i] + gap;
            }
            let mut end = room.bottom();
            for &i in column.iter().rev() {
                if top[i] + tall[i] > end {
                    top[i] = end - tall[i];
                }
                end = top[i] - gap;
            }
        }
    };
    let middle_of = |top: &[f32], i: usize| top[i] + tall[i] / 2.0;
    for round in 0..32 {
        let alpha = 0.99f32.powi(round);
        for backward in [true, false] {
            let order: Vec<usize> = if backward {
                (0..stages).rev().collect()
            } else {
                (0..stages).collect()
            };
            for stage in order {
                for i in (0..nodes.len()).filter(|i| nodes[*i].stage == stage) {
                    let joined: Vec<(usize, f64)> = links
                        .iter()
                        .filter_map(|l| {
                            if backward && l.source == i {
                                Some((l.target, l.value))
                            } else if !backward && l.target == i {
                                Some((l.source, l.value))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let weight: f64 = joined.iter().map(|(_, w)| w).sum();
                    if weight <= 0.0 {
                        continue;
                    }
                    let aim = joined
                        .iter()
                        .map(|(other, w)| middle_of(&top, *other) * *w as f32)
                        .sum::<f32>()
                        / weight as f32;
                    top[i] += (aim - middle_of(&top, i)) * alpha;
                }
            }
            settle(&mut top);
        }
    }
    let node_rect =
        |i: usize| Rect::from_min_size(pos2(column_x(nodes[i].stage), top[i]), vec2(width, tall[i].max(1.0)));
    // where each band leaves its start and reaches its end, in the order of the other ends
    let mut out_at: Vec<f32> = vec![0.0; links.len()];
    let mut in_at: Vec<f32> = vec![0.0; links.len()];
    for i in 0..nodes.len() {
        let mut out: Vec<usize> = (0..links.len()).filter(|l| links[*l].source == i).collect();
        out.sort_by(|a, b| top[links[*a].target].total_cmp(&top[links[*b].target]));
        let mut at = top[i];
        for l in out {
            out_at[l] = at;
            at += links[l].value as f32 * scale;
        }
        let mut into: Vec<usize> = (0..links.len()).filter(|l| links[*l].target == i).collect();
        into.sort_by(|a, b| top[links[*a].source].total_cmp(&top[links[*b].source]));
        let mut at = top[i];
        for l in into {
            in_at[l] = at;
            at += links[l].value as f32 * scale;
        }
    }
    let curve = |l: usize, along: f32, down: f32| {
        let (x0, x1) = (
            column_x(nodes[links[l].source].stage) + width,
            column_x(nodes[links[l].target].stage),
        );
        let (y0, y1) = (out_at[l] + down, in_at[l] + down);
        let mx = x0 + (x1 - x0) * 0.5;
        let u = 1.0 - along;
        let x = u * u * u * x0 + 3.0 * u * u * along * mx + 3.0 * u * along * along * mx + along * along * along * x1;
        let y = u * u * u * y0 + 3.0 * u * u * along * y0 + 3.0 * u * along * along * y1 + along * along * along * y1;
        pos2(x, y)
    };
    let pointer = s.pointer;
    let hovered_node = pointer.and_then(|at| (0..nodes.len()).find(|i| node_rect(*i).expand(1.0).contains(at)));
    let hovered_link = if hovered_node.is_some() {
        None
    } else {
        pointer.and_then(|at| {
            (0..links.len()).rev().find(|l| {
                let thick = links[*l].value as f32 * scale;
                let (x0, x1) = (curve(*l, 0.0, 0.0).x, curve(*l, 1.0, 0.0).x);
                if at.x < x0 || at.x > x1 || x1 <= x0 {
                    return false;
                }
                // the band's top edge at the pointer's x, found along the curve
                let mut lo = 0.0;
                let mut hi = 1.0;
                for _ in 0..20 {
                    let mid = (lo + hi) / 2.0;
                    if curve(*l, mid, 0.0).x < at.x {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let edge = curve(*l, lo, 0.0).y;
                at.y >= edge && at.y <= edge + thick
            })
        })
    };
    let lit_link = |l: usize| match (hovered_node, hovered_link) {
        (Some(n), _) => links[l].source == n || links[l].target == n,
        (None, Some(h)) => h == l,
        _ => true,
    };
    let lit_node = |i: usize| match (hovered_node, hovered_link) {
        (Some(n), _) => {
            n == i
                || links
                    .iter()
                    .any(|l| (l.source == n && l.target == i) || (l.target == n && l.source == i))
        }
        (None, Some(h)) => links[h].source == i || links[h].target == i,
        _ => true,
    };
    let any = hovered_node.is_some() || hovered_link.is_some();
    let painter = &s.painter.with_clip_rect(rect);
    for l in 0..links.len() {
        let thick = links[l].value as f32 * scale;
        let opacity = match (any, lit_link(l)) {
            (false, _) => 0.3,
            (true, true) => 0.6,
            (true, false) => 0.06,
        };
        let (from, to) = (color_of(&nodes[links[l].source]), color_of(&nodes[links[l].target]));
        // a strip at a time, each one flat color: a ground here runs between two colors only in rgb
        let steps = 32;
        let edge = |down: f32| (0..=steps).map(move |k| curve(l, k as f32 / steps as f32, down));
        let (over, under): (Vec<Pos2>, Vec<Pos2>) = (edge(0.0).collect(), edge(thick).collect());
        for k in 0..steps {
            let color = mix_oklab(to, from, (k as f32 + 0.5) / steps as f32);
            painter.polygon(
                vec![over[k], over[k + 1], under[k + 1], under[k]],
                color.opacity(opacity),
            );
        }
        s.stop(curve(l, 0.5, thick / 2.0));
    }
    let font = axis_font(t);
    for (i, node) in nodes.iter().enumerate() {
        let lit = !any || lit_node(i);
        let place = node_rect(i);
        painter.rect_filled(place, 0.0, color_of(node).opacity(if lit { 1.0 } else { 0.25 }));
        let ink = t.color("foreground").opacity(if lit { 1.0 } else { 0.4 });
        let (at, align) = if node.stage + 1 == stages {
            (pos2(place.left() - 6.0, place.center().y), Anchor::RightCenter)
        } else {
            (pos2(place.right() + 6.0, place.center().y), Anchor::LeftCenter)
        };
        painter.text(at, align, &node.name, &font, ink);
        s.stop(place.center());
    }
    let measure = match y {
        Some(field) => spec.named(field).to_owned(),
        None => spec.wording().count.clone(),
    };
    if let Some(i) = hovered_node {
        let node = &nodes[i];
        s.tip(
            &node.name,
            vec![(color_of(node), measure, spec.written(Some(node.value)))]
                .into_iter()
                .map(TipRow::from)
                .collect(),
        );
    } else if let Some(l) = hovered_link {
        let link = &links[l];
        s.tip(
            &format!("{} \u{2192} {}", nodes[link.source].name, nodes[link.target].name),
            vec![(transparent_black(), measure, spec.written(Some(link.value)))]
                .into_iter()
                .map(TipRow::from)
                .collect(),
        );
    }
}

/// A label's day, where it starts `YYYY-MM-DD`, as the web's `dayOf`.
pub(crate) fn day_of(label: &str) -> Option<Day> {
    Day::parse(label.get(..10)?)
}

/// The figure of each day from the rows, in order, as `byDay` on the web. The rows are grouped by
/// the day at the start of their `x`. The first `y` of each day is combined by `aggregate`, or the
/// rows are counted.
pub fn by_day(spec: &ChartSpec) -> Vec<(String, f64)> {
    let Some(x) = spec.x.as_deref() else {
        return Vec::new();
    };
    let (y, how) = (spec.y.first(), &spec.aggregate);
    let same = |by: &DaysBy| by.0 == x && by.1.as_ref() == y && by.2 == *how;
    let read = || ((x.to_owned(), y.cloned(), how.clone()), days_of(spec, x));
    kept(&DAYS, &spec.rows, same, read).as_ref().clone()
}

type DaysBy = (String, Option<String>, Vec<Aggregate>);

thread_local! {
    static DAYS: Shelf<DaysBy, Vec<(String, f64)>> = const { RefCell::new(Vec::new()) };
}

fn days_of(spec: &ChartSpec, x: &str) -> Vec<(String, f64)> {
    let dated: Vec<Row> = spec
        .rows
        .iter()
        .filter_map(|row| {
            let label = label_of(row.get(x));
            day_of(&label)?;
            let mut row = row.clone();
            row.set(x, label[..10].into());
            Some(row)
        })
        .collect();
    let y: Vec<String> = spec.y.iter().take(1).cloned().collect();
    let data = pivot(&PivotSpec {
        y: &y,
        aggregate: &spec.aggregate,
        ..PivotSpec::new(&dated, x)
    });
    let values = data.series.first().map(|s| s.values.clone()).unwrap_or_default();
    let mut days: Vec<(String, f64)> = data
        .categories
        .into_iter()
        .zip(values)
        .filter_map(|(day, value)| Some((day, value?)))
        .collect();
    days.sort_by(|a, b| a.0.cmp(&b.0));
    days
}

/// The most months a calendar draws, up to the last one with a figure: a stray date long before the
/// rest would otherwise make cells too small to see, by the hundred thousand.
const MOST_MONTHS: i32 = 120;

/// A calendar, as the web's `calendar` kind: the days of the whole months the rows fall in, each a
/// cell shaded by its figure from the card toward the color `colors` names for `value` (the second
/// chart color) in six steps, an empty day in the muted ink at 7%. One month is a wall calendar,
/// Monday first, weeks running down and each day's date in its cell, the cells parted by the card 3
/// wide; more than one month (the last [`MOST_MONTHS`]) runs the weeks across with the months written over them and each
/// month edged in the border, the cells parted 2 wide. `horizontal` chooses the way when it is set.
pub(crate) fn calendar_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let days = by_day(spec);
    let dated: Vec<(Day, f64)> = days.iter().filter_map(|(d, v)| Some((day_of(d)?, *v))).collect();
    let (Some(first), Some(last)) = (dated.first(), dated.last()) else {
        return;
    };
    let until = last.0.month() + 1;
    let from = first.0.month().max(until - MOST_MONTHS);
    let (start, end) = (Day::first_of(from), Day::first_of(until).plus(-1));
    let figures: BTreeMap<Day, f64> = dated.into_iter().filter(|(day, _)| *day >= start).collect();
    let months = until - from;
    let across = spec.horizontal.unwrap_or(months > 1);
    let low = figures.values().copied().fold(f64::INFINITY, f64::min);
    let high = figures.values().copied().fold(f64::NEG_INFINITY, f64::max);
    let card = t.color("card");
    let token = spec
        .colors
        .iter()
        .find(|(one, _)| one == "value")
        .map_or("chart-2", |(_, token)| token.as_str());
    let color = token_color(t, token);
    let ramp: Vec<Hsla> = (0..6)
        .map(|i| mix_oklab(color, card, (12.0 + 88.0 * i as f32 / 5.0).round() / 100.0))
        .collect();
    let empty = mix_oklab(t.color("muted-foreground"), card, 0.07);
    let lead = start.weekday() as i32;
    let weeks = ((end.0 - start.0 + lead) / 7 + 1) as f32;
    let (left, edge) = if across { (24.0, 2.0) } else { (4.0, 3.0) };
    let room = Rect::from_min_max(
        pos2(rect.left() + left, rect.top() + 20.0),
        pos2(rect.right() - 4.0, rect.bottom() - 4.0),
    );
    let (columns, rows) = if across { (weeks, 7.0) } else { (7.0, weeks) };
    let cell = vec2(room.width() / columns, room.height() / rows);
    let place = |day: Day| {
        let week = ((day.0 - start.0 + lead) / 7) as f32;
        let wd = day.weekday() as f32;
        let (column, row) = if across { (week, wd) } else { (wd, week) };
        Rect::from_min_size(pos2(room.left() + column * cell.x, room.top() + row * cell.y), cell)
    };
    let painter = &s.painter.with_clip_rect(rect);
    let shade = |value: f64| {
        let share = if high > low {
            ((value - low) / (high - low)) as f32
        } else {
            1.0
        };
        along(&ramp, share)
    };
    let pointer = s.pointer;
    let mut hovered = None;
    for day in (start.0..=end.0).map(Day) {
        let one = place(day);
        let value = figures.get(&day).copied();
        painter.rect_filled(one, 0.0, value.map_or(empty, shade));
        painter.rect_stroke(one.expand(edge / 2.0), 0.0, Stroke::new(edge, card));
        if !across {
            painter.text(
                one.center(),
                Anchor::Center,
                day.ymd().2.to_string(),
                &small_font(t),
                t.color("foreground"),
            );
        }
        if let Some(value) = value {
            s.stop(one.center());
            if pointer.is_some_and(|p| one.contains(p)) {
                hovered = Some((day, value));
            }
        }
    }
    let muted = t.color("muted-foreground");
    for (i, name) in spec.wording().weekdays.iter().enumerate() {
        let at = if across {
            pos2(room.left() - 6.0, room.top() + (i as f32 + 0.5) * cell.y)
        } else {
            pos2(room.left() + (i as f32 + 0.5) * cell.x, room.top() - 6.0)
        };
        let align = if across {
            Anchor::RightCenter
        } else {
            Anchor::CenterBottom
        };
        painter.text(at, align, name, &small_font(t), muted);
    }
    if across {
        // each month written over its first week and edged in the border
        for month in from..until {
            let (first, last) = (Day::first_of(month), Day::first_of(month + 1).plus(-1));
            painter.text(
                pos2(place(first).left(), room.top() - 6.0),
                Anchor::LeftBottom,
                &spec.wording().months[month.rem_euclid(12) as usize],
                &small_font(t),
                muted,
            );
            let outline = month_outline(first, last, &place);
            painter.closed_line(outline, Stroke::new(1.0, t.color("border")));
        }
    }
    if let Some((day, value)) = hovered {
        let measure = match spec.y.first() {
            Some(field) => spec.named(field).to_owned(),
            None => spec.wording().count.clone(),
        };
        s.tip(
            &day.to_string(),
            vec![(transparent_black(), measure, spec.written(Some(value)))]
                .into_iter()
                .map(TipRow::from)
                .collect(),
        );
    }
}

/// The outline of a month laid in weeks across, from its first day's cell round to its last's.
fn month_outline(first: Day, last: Day, place: &dyn Fn(Day) -> Rect) -> Vec<Pos2> {
    let (a, b) = (place(first), place(last));
    let week_end = place(first.plus(6 - first.weekday() as i32));
    let week_start = place(last.plus(-(last.weekday() as i32)));
    vec![
        a.min,
        pos2(week_end.right(), a.top()),
        pos2(week_end.right(), b.top()),
        pos2(b.right(), b.top()),
        b.max,
        pos2(week_start.left(), b.bottom()),
        pos2(week_start.left(), a.bottom()),
        pos2(a.left(), a.bottom()),
    ]
}

/// What a parallel chart's rows give: how each field's axis runs, and each row's line.
struct Strands {
    /// Whether a field holds numbers, by its first value.
    numeric: Vec<bool>,
    labels: Vec<Vec<String>>,
    scales: Vec<(f64, f64, f64)>,
    /// A line's group, its row and how far up each axis it stands, from 0 to 1.
    lines: Vec<(usize, usize, Vec<Option<f32>>)>,
}

/// What they are read by, beside the rows.
#[derive(PartialEq)]
struct StrandsBy {
    fields: Vec<String>,
    order: Option<Vec<String>>,
    series: Option<String>,
    series_order: Option<Vec<String>>,
}

thread_local! {
    static STRANDS: Shelf<StrandsBy, Strands> = const { RefCell::new(Vec::new()) };
}

impl Strands {
    fn of(spec: &ChartSpec) -> Rc<Self> {
        let by = || StrandsBy {
            fields: spec.y.clone(),
            order: spec.order.clone(),
            series: spec.series.clone(),
            series_order: spec.series_order.clone(),
        };
        let now = by();
        kept(&STRANDS, &spec.rows, |by| *by == now, || (by(), Self::read(spec)))
    }

    fn read(spec: &ChartSpec) -> Self {
        let fields = &spec.y;
        let numeric: Vec<bool> = fields
            .iter()
            .map(|field| {
                spec.rows
                    .iter()
                    .find(|row| !label_of(row.get(field)).is_empty())
                    .is_none_or(|row| number_of(row.get(field)).is_some())
            })
            .collect();
        let labels: Vec<Vec<String>> = fields
            .iter()
            .zip(&numeric)
            .map(|(field, number)| {
                if *number {
                    return Vec::new();
                }
                match &spec.order {
                    Some(order) => spec.distinct(field, Some(order)),
                    None => {
                        let mut all = spec.distinct(field, None);
                        all.sort();
                        all
                    }
                }
            })
            .collect();
        let scales: Vec<(f64, f64, f64)> = fields
            .iter()
            .zip(&numeric)
            .map(|(field, number)| {
                if !*number {
                    return (0.0, 1.0, 1.0);
                }
                let values: Vec<f64> = spec.rows.iter().filter_map(|row| number_of(row.get(field))).collect();
                let (low, high) = crate::data::extent(&values).unwrap_or((0.0, 1.0));
                value_ticks_in(low, high, true, 5, None)
            })
            .collect();
        let named: Vec<HashMap<&str, usize>> = labels.iter().map(|names| places(names)).collect();
        let share = |i: usize, row: &Row| -> Option<f32> {
            let field = row.get(&fields[i]);
            if numeric[i] {
                let (low, high, _) = scales[i];
                return Some(((number_of(field)? - low) / (high - low).max(f64::MIN_POSITIVE)) as f32);
            }
            let at = *named[i].get(label_of(field).as_str())?;
            Some((at as f32 + 0.5) / labels[i].len() as f32)
        };
        let groups = spec.series.as_ref().map(|field| {
            let names = spec.distinct(field, spec.series_order.as_deref());
            (field, names)
        });
        let groups = groups.as_ref().map(|(field, names)| (field, places(names)));
        let lines = spec.rows.iter().enumerate().filter_map(|(at, row)| {
            let group = match &groups {
                Some((field, names)) => *names.get(label_of(row.get(field)).as_str())?,
                None => 0,
            };
            Some((group, at, (0..fields.len()).map(|i| share(i, row)).collect()))
        });
        let lines = lines.collect();
        Self {
            numeric,
            labels,
            scales,
            lines,
        }
    }
}

/// Parallel coordinates, as the web's `parallel` kind: an upright axis per `y` field, left to right
/// (28 from the start, 36 from the end, 28 under the top for its name, 20 over the foot), and each
/// row a line through its value on every axis, 1 wide at 35%. A field of numbers gets a scale
/// fitted to its figures, any other its labels, sorted or in `order`. `series` colors the lines by a
/// field's label, and `smooth` curves the lines between the axes. Under the pointer a row's group is emphasized (1.5 wide at 90%), the others faded,
/// and the row's figures said.
pub(crate) fn parallel_chart(s: &Sheet, spec: &ChartSpec) {
    let t = s.t;
    let rect = s.rect;
    let fields = &spec.y;
    if fields.len() < 2 {
        return;
    }
    let read = Strands::of(spec);
    let (numeric, labels, scales) = (&read.numeric, &read.labels, &read.scales);
    let groups: Vec<String> = match &spec.series {
        Some(field) => spec.distinct(field, spec.series_order.as_deref()),
        None => vec![spec.wording().all.clone()],
    };
    let room = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top() + 28.0),
        pos2(rect.right() - 36.0, rect.bottom() - 20.0),
    );
    let axis_x = |i: usize| room.left() + room.width() * i as f32 / (fields.len() - 1) as f32;
    let lines: Vec<(usize, &Row, Vec<Option<Pos2>>)> = read
        .lines
        .iter()
        .filter(|(group, ..)| spec.shown(&groups[*group]))
        .map(|(group, row, shares)| {
            let shares = shares.iter().enumerate();
            let points =
                shares.map(|(i, share)| share.map(|share| pos2(axis_x(i), room.bottom() - room.height() * share)));
            (*group, &spec.rows[*row], points.collect())
        })
        .collect();
    let near = |points: &[Option<Pos2>], at: Pos2| {
        points.windows(2).any(|pair| match (pair[0], pair[1]) {
            (Some(a), Some(b)) => {
                (a.x..=b.x).contains(&at.x) && {
                    let k = (at.x - a.x) / (b.x - a.x).max(f32::EPSILON);
                    (a.y + (b.y - a.y) * k - at.y).abs() <= 4.0
                }
            }
            _ => false,
        })
    };
    for (_, _, points) in &lines {
        // held on the line's own middle stretch, where the fewest lines meet
        let pairs: Vec<(Pos2, Pos2)> = points
            .windows(2)
            .filter_map(|pair| Some((pair[0]?, pair[1]?)))
            .collect();
        if let Some((a, b)) = pairs.get(pairs.len() / 2) {
            s.stop(pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
        }
    }
    let hovered = s
        .pointer
        .and_then(|at| lines.iter().rposition(|(_, _, points)| near(points, at)));
    let hovered_group = hovered.map(|h| lines[h].0).or_else(|| {
        let named = spec.hovered.as_deref()?;
        groups.iter().position(|one| one == named)
    });
    let painter = &s.painter.with_clip_rect(rect);
    for (group, _, points) in &lines {
        let color = spec.color_of(t, &groups[*group], *group);
        let stroke = match hovered_group {
            None => Stroke::new(1.0, color.opacity(0.35)),
            Some(g) if g == *group => Stroke::new(1.5, color.opacity(0.9)),
            Some(_) => Stroke::new(1.0, color.opacity(0.06)),
        };
        for pair in points.windows(2) {
            if let (Some(a), Some(b)) = (pair[0], pair[1]) {
                if spec.smooth {
                    // leaving and reaching each axis level, curving between them
                    let middle = (a.x + b.x) / 2.0;
                    let at = |k: f32| {
                        let u = 1.0 - k;
                        let eased = |from: f32, to: f32, x0: f32, x1: f32| {
                            u * u * u * x0 + 3.0 * u * u * k * from + 3.0 * u * k * k * to + k * k * k * x1
                        };
                        pos2(eased(middle, middle, a.x, b.x), eased(a.y, b.y, a.y, b.y))
                    };
                    painter.line((0..=16).map(|i| at(i as f32 / 16.0)).collect(), stroke);
                } else {
                    painter.line(vec![a, b], stroke);
                }
            }
        }
    }
    let font = axis_font(t);
    let muted = t.color("muted-foreground");
    let card = t.color("card");
    // a tick haloed in the card, as the web's 3 wide text border
    let haloed = |at: Pos2, text: &str| {
        for (dx, dy) in [
            (-1.5, 0.0),
            (1.5, 0.0),
            (0.0, -1.5),
            (0.0, 1.5),
            (-1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (1.0, -1.0),
        ] {
            painter.text(at + vec2(dx, dy), Anchor::RightCenter, text, &font, card);
        }
        painter.text(at, Anchor::RightCenter, text, &font, muted);
    };
    for (i, field) in fields.iter().enumerate() {
        let x = axis_x(i);
        painter.vline(x, room.y_range(), Stroke::new(1.0, t.color("border")));
        painter.text(
            pos2(x, room.top() - 10.0),
            Anchor::CenterBottom,
            spec.named(field),
            &font,
            t.color("foreground"),
        );
        if numeric[i] {
            let (low, high, step) = scales[i];
            for tick in (Scale { low, high, step }).ticks() {
                let y = room.bottom() - room.height() * ((tick - low) / (high - low).max(f64::MIN_POSITIVE)) as f32;
                haloed(pos2(x - 8.0, y), &spec.tick(tick, ""));
            }
        } else {
            for (k, label) in labels[i].iter().enumerate() {
                let y = room.bottom() - room.height() * (k as f32 + 0.5) / labels[i].len() as f32;
                haloed(pos2(x - 8.0, y), label);
            }
        }
    }
    if let Some(h) = hovered {
        let (group, row, _) = &lines[h];
        let rows: Vec<(Hsla, String, String)> = fields
            .iter()
            .map(|field| {
                let value = match number_of(row.get(field)) {
                    Some(number) => {
                        let plain = ChartSpec {
                            unit: String::new(),
                            ..spec.clone()
                        };
                        plain.written(Some(number))
                    }
                    None => {
                        let label = label_of(row.get(field));
                        if label.is_empty() { "\u{2014}".to_owned() } else { label }
                    }
                };
                (transparent_black(), field.clone(), value)
            })
            .collect();
        s.tip(&groups[*group], rows.into_iter().map(TipRow::from).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Cell;

    #[test]
    fn many_strands_are_read_once() {
        let row = |at: usize| {
            Row::of([
                ("took", Cell::Number((at % 5) as f64)),
                ("project", ["juniper", "harbor"][at % 2].into()),
                ("state", if at == 3 { Cell::Null } else { "done".into() }),
            ])
        };
        let rows: Vec<Row> = (0..1200).map(row).collect();
        let spec = ChartSpec::new(rows).y("took").y("project").y("state").series("project");
        let read = Strands::of(&spec);
        assert_eq!(read.numeric, [true, false, false]);
        assert_eq!(read.labels[1], ["harbor", "juniper"]);
        assert_eq!(read.lines[1], (1, 1, vec![Some(0.25), Some(0.25), Some(0.75)]));
        assert_eq!((read.lines[3].2[0], read.lines[3].2[2]), (Some(0.75), Some(0.25)));
        assert!(Rc::ptr_eq(&read, &Strands::of(&spec)));
        let other = Strands::of(&spec.clone().order(["juniper"]));
        assert_eq!(other.labels[1], ["juniper", "harbor"], "another order is read anew");
    }

    #[test]
    fn flows_join_each_stage_to_the_next() {
        let rows: Vec<Row> = [
            ("harbor", "nightly-export", "succeeded"),
            ("harbor", "sync-inventory", "failed"),
            ("juniper", "nightly-export", "succeeded"),
        ]
        .into_iter()
        .map(|(project, job, state)| {
            Row::of([
                ("project", Cell::from(project)),
                ("job", Cell::from(job)),
                ("state", Cell::from(state)),
            ])
        })
        .collect();
        let path = ["project".to_owned(), "job".to_owned(), "state".to_owned()];
        let (nodes, links) = flows(&rows, &path, None, None);
        assert_eq!(nodes.len(), 6);
        assert_eq!(nodes[0].value, 2.0);
        let into_export = links
            .iter()
            .filter(|l| nodes[l.target].name == "nightly-export")
            .count();
        assert_eq!(into_export, 2);
    }

    #[test]
    fn a_tree_and_a_flow_of_many_rows_are_read_once() {
        let row = |at: usize| {
            Row::of([
                ("source", Cell::from(["web", "mail", "phone"][at % 3])),
                ("state", Cell::from(["done", "open"][at % 2])),
            ])
        };
        let rows: Vec<Row> = (0..3000).map(row).collect();
        let every = ChartSpec::new(rows).path(["source", "state"]);
        let tree = kept_tree(&every, "source");
        assert!(Rc::ptr_eq(&tree, &kept_tree(&every, "source")));
        assert_eq!((tree.len(), tree[0].value), (3, 1000.0));
        let less = every.clone().hidden(["mail"]);
        assert_eq!(kept_tree(&less, "source").len(), 2, "a hidden label is read anew");
        let flow = kept_flows(&every, &every.path, &[]);
        assert!(Rc::ptr_eq(&flow, &kept_flows(&less, &less.path, &[])));
        assert_eq!((flow.0.len(), flow.1.len()), (5, 6));
        let shown = kept_flows(&less, &less.path, &less.hidden);
        assert_eq!((shown.0.len(), shown.1.len()), (4, 4));
    }
}

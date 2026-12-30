//! Rows as nested rectangles whose size is a figure, after `Chart kind="treemap"` of sokkel-ui. The
//! rows are grouped by each field of `path` in turn, and the rectangle of each group is as large as
//! its share. The layout is that of the treemap of ECharts, which keeps the rectangles almost
//! square.

use std::collections::HashMap;

use gpui::Hsla;

use crate::data::{Row, label_of, number_of};
use crate::look::{axis_font, mix_oklab};
use crate::pen::{Face, Galley, Painter, Pos2, Rect, len, pos2, vec2};
use crate::sheet::{Sheet, TipRow};
use crate::spec::ChartSpec;

/// One group of the tree: its name, its total and what is under it.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeGroup {
    pub name: String,
    pub value: f64,
    pub children: Vec<TreeGroup>,
}

/// The rows grouped by each field of `path` in turn, each group's figure the sum of `y` under it
/// or its rows counted without one: the groups largest first, none of no figure.
pub(crate) fn nest(rows: &[&Row], path: &[&str], y: Option<&str>) -> Vec<TreeGroup> {
    let Some((field, rest)) = path.split_first() else {
        return Vec::new();
    };
    let mut groups: Vec<(String, Vec<&Row>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let name = label_of(row.get(field));
        if name.is_empty() {
            continue;
        }
        let index = *at.entry(name).or_insert_with_key(|name| {
            groups.push((name.clone(), Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(row);
    }
    let mut tree: Vec<TreeGroup> = groups
        .into_iter()
        .map(|(name, kept)| {
            let value = match y {
                Some(y) => kept.iter().filter_map(|row| number_of(row.get(y))).sum(),
                None => kept.len() as f64,
            };
            TreeGroup {
                name,
                value,
                children: nest(&kept, rest, y),
            }
        })
        .filter(|group| group.value > 0.0)
        .collect();
    tree.sort_by(|a, b| b.value.partial_cmp(&a.value).unwrap_or(std::cmp::Ordering::Equal));
    tree
}

/// How near square ECharts' treemap keeps its rectangles: the golden ratio, its `squareRatio`.
const SQUARE_RATIO: f64 = std::f64::consts::GOLDEN_RATIO;

/// The rectangles for `values` in `rect`, as ECharts' treemap lays out a node's children: largest
/// first, rows of them laid along the shorter side while that keeps their worst aspect (weighed by
/// the golden ratio) from growing, each `half_gap` in from its share on every side. Each
/// rectangle is at its value's index; one of no figure is empty.
fn squarify(values: &[f64], rect: Rect, half_gap: f64) -> Vec<Rect> {
    let mut out = vec![Rect::default(); values.len()];
    let (width, height) = (f64::from(rect.width().max(0.0)), f64::from(rect.height().max(0.0)));
    let area = width * height;
    // largest first, ties in their own order, as ECharts' `sort: 'desc'`
    let mut order: Vec<usize> = (0..values.len()).filter(|i| values[*i] > 0.0).collect();
    order.sort_by(|a, b| values[*b].partial_cmp(&values[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut sum: f64 = order.iter().map(|i| values[*i]).sum();
    if sum <= 0.0 || area <= 0.0 {
        return out;
    }
    // those smaller than a pixel are left out, as `visibleMin: 1`
    while let Some(&last) = order.last() {
        if values[last] / sum * area >= 1.0 || order.len() == 1 {
            break;
        }
        sum -= values[last];
        order.pop();
    }
    let areas: Vec<f64> = order.iter().map(|i| values[*i] / sum * area).collect();
    // the room left: x, y, width, height
    let mut room = [f64::from(rect.left()), f64::from(rect.top()), width, height];
    let worst = |row: &[usize], fixed: f64, row_area: f64| -> f64 {
        let most = row.iter().map(|i| areas[*i]).filter(|a| *a > 0.0).fold(0.0, f64::max);
        let least = row
            .iter()
            .map(|i| areas[*i])
            .filter(|a| *a > 0.0)
            .fold(f64::INFINITY, f64::min);
        let square = row_area * row_area;
        let f = fixed * fixed * SQUARE_RATIO;
        if square > 0.0 {
            (f * most / square).max(square / (f * least))
        } else {
            f64::INFINITY
        }
    };
    let mut place = |row: &[usize], row_area: f64, fixed: f64, room: &mut [f64; 4], flush: bool| {
        // along x when the row lies across the room's width, else along y
        let (a0, a1) = if fixed == room[2] { (0, 1) } else { (1, 0) };
        let mut last = room[a0];
        let mut other = if fixed > 0.0 { row_area / fixed } else { 0.0 };
        if flush || other > room[a1 + 2] {
            other = room[a1 + 2];
        }
        for (at, i) in row.iter().enumerate() {
            let step = if other > 0.0 { areas[*i] / other } else { 0.0 };
            let size1 = (other - 2.0 * half_gap).max(0.0);
            let remain = room[a0] + room[a0 + 2] - last;
            let modwh = if at == row.len() - 1 || remain < step {
                remain
            } else {
                step
            };
            let size0 = (modwh - 2.0 * half_gap).max(0.0);
            let mut min = [0.0; 2];
            let mut size = [0.0; 2];
            min[a1] = room[a1] + half_gap.min(size1 / 2.0);
            min[a0] = last + half_gap.min(size0 / 2.0);
            size[a1] = size1;
            size[a0] = size0;
            last += modwh;
            out[order[*i]] =
                Rect::from_min_size(pos2(min[0] as f32, min[1] as f32), vec2(size[0] as f32, size[1] as f32));
        }
        room[a1] += other;
        room[a1 + 2] -= other;
    };
    let mut fixed = room[2].min(room[3]);
    let mut best = f64::INFINITY;
    let mut row: Vec<usize> = Vec::new();
    let mut row_area = 0.0;
    let mut i = 0;
    while i < areas.len() {
        row.push(i);
        row_area += areas[i];
        let score = worst(&row, fixed, row_area);
        if score <= best {
            i += 1;
            best = score;
        } else {
            row.pop();
            row_area -= areas[i];
            place(&row, row_area, fixed, &mut room, false);
            fixed = room[2].min(room[3]);
            row.clear();
            row_area = 0.0;
            best = f64::INFINITY;
        }
    }
    if !row.is_empty() {
        place(&row, row_area, fixed, &mut room, true);
    }
    out
}

/// A treemap over the room: the top groups 2 apart, each headed by its name in a band on its color
/// 30 percent into the card, the leaves 1 apart on the card with their color 78 percent into it,
/// named top left with their figure under the name in the code face. A top group takes `top`'s
/// color for it, those under it shades of it, each sibling a step lighter, and one `named` colors
/// its own. Under the pointer, the path to a leaf with its figure and its share.
pub(crate) fn paint_treemap(
    s: &Sheet,
    spec: &ChartSpec,
    tree: &[TreeGroup],
    top: &dyn Fn(&str) -> Hsla,
    named: &dyn Fn(&str) -> Option<Hsla>,
) {
    let total: f64 = tree.iter().map(|one| one.value).sum();
    let t = s.t;
    let look = Look {
        card: t.color("card"),
        ink: t.color("foreground"),
        label: axis_font(t),
        figure: Face::mono(t, len(t, "chart-text-size-small"), 400.0),
        header: (len(t, "chart-text-size") * 1.8).round(),
    };
    // the root: no edge, its groups 2 apart and reaching the box's edges
    let values: Vec<f64> = tree.iter().map(|one| one.value).collect();
    let places = squarify(&values, s.rect.expand(1.0), 1.0);
    let mut hovered: Option<(String, f64, Hsla)> = None;
    for (group, place) in tree.iter().zip(&places) {
        let color = named(&group.name).unwrap_or_else(|| top(&group.name));
        let mut node = Node {
            s,
            painter: s.painter.with_clip_rect(s.rect),
            look: &look,
            spec,
            named,
            hovered: &mut hovered,
        };
        node.paint(group, *place, color, color, &group.name);
    }
    if let Some((said, value, color)) = hovered {
        let share = if total > 0.0 { value / total * 100.0 } else { 0.0 };
        let measure = match spec.y.first() {
            Some(field) => spec.named(field).to_owned(),
            None => spec.wording().count.clone(),
        };
        s.tip(
            &said,
            vec![TipRow::new(
                Some(color),
                measure,
                format!("{} ({})", spec.written(Some(value)), spec.share(share)),
            )],
        );
    }
}

/// What every node is drawn with.
struct Look {
    card: Hsla,
    ink: Hsla,
    label: Face,
    figure: Face,
    /// A group's band for its name.
    header: f32,
}

/// One node's drawing, and the leaf under the pointer.
struct Node<'n> {
    s: &'n Sheet<'n>,
    painter: Painter,
    look: &'n Look,
    spec: &'n ChartSpec,
    named: &'n dyn Fn(&str) -> Option<Hsla>,
    hovered: &'n mut Option<(String, f64, Hsla)>,
}

impl Node<'_> {
    /// A node and those under it in `place`: `fill` its color, `own` its top group's, shading its
    /// children's.
    fn paint(&mut self, group: &TreeGroup, place: Rect, fill: Hsla, own: Hsla, said: &str) {
        if place.width() <= 0.0 || place.height() <= 0.0 {
            return;
        }
        let look = self.look;
        let painter = &self.painter;
        let border = 1.0;
        if group.children.is_empty() {
            // the edge on the card, the leaf's color inside it
            painter.rect_filled(place, 0.0, look.card);
            let content = place.shrink(border);
            painter.rect_filled(content, 0.0, mix_oklab(fill, look.card, 0.78));
            self.leaf_label(group, content);
            self.s.stop(place.center());
            if self.s.pointer.is_some_and(|at: Pos2| place.contains(at)) {
                *self.hovered = Some((said.to_owned(), group.value, fill));
            }
            return;
        }
        let ground = mix_oklab(fill, look.card, 0.3);
        painter.rect_filled(place, 0.0, ground);
        // the name in the band over the children, in the middle of it, from the edge's inside; a
        // group too short for its band shows no name
        let room = (place.width() - 2.0 * border).max(0.0);
        if room > 0.0 && place.height() >= look.header {
            let name = self.truncated(&group.name, &look.label, room);
            let y = place.top() + (look.header - name.size().y) / 2.0;
            painter.galley(pos2(place.left() + border, y), name, look.ink);
        }
        // the children within the edge and under the band, 1 apart
        let half = 0.5;
        let inner = Rect::from_min_max(
            pos2(place.left() + border - half, place.top() + look.header - half),
            pos2(place.right() - (border - half), place.bottom() - (border - half)),
        );
        let values: Vec<f64> = group.children.iter().map(|one| one.value).collect();
        let places = squarify(&values, inner, f64::from(half));
        let count = group.children.len();
        for (index, (child, at)) in group.children.iter().zip(places).enumerate() {
            // each sibling a step lighter: 92 percent of the top group's color down to 56
            // a group named a color of its own keeps it, and its children shade from it
            let (shade, own) = match (self.named)(&child.name) {
                Some(color) => (color, color),
                None => {
                    let share = (92.0 - 36.0 * index as f32 / (count.max(2) - 1) as f32).round() / 100.0;
                    (mix_oklab(own, look.card, share), own)
                }
            };
            let path = format!("{said} / {}", child.name);
            self.paint(child, at, shade, own, &path);
        }
    }

    /// A leaf's name and its figure under it, 5 in from its top left, each cut short with an
    /// ellipsis and left out where its line does not fit.
    fn leaf_label(&self, group: &TreeGroup, content: Rect) {
        let look = self.look;
        let room = content.width() - 10.0;
        let tall = content.height() - 10.0;
        if room <= 0.0 || tall < look.label.size {
            return;
        }
        let painter = &self.painter;
        let name = self.truncated(&group.name, &look.label, room);
        let top = content.top() + 5.0;
        let line = look.label.size;
        painter.galley(pos2(content.left() + 5.0, top), name, look.ink);
        if tall >= line + 2.0 + look.figure.size {
            let figure = self.truncated(&self.spec.written(Some(group.value)), &look.figure, room);
            painter.galley(pos2(content.left() + 5.0, top + line + 2.0), figure, look.ink);
        }
    }

    /// `text` cut to `room` as ECharts cuts a label: with an ellipsis, unless the room past the
    /// ellipsis would not hold two characters, when it is cut bare.
    fn truncated(&self, text: &str, face: &Face, room: f32) -> Galley {
        let lay = |text: String| self.painter.layout(text, face);
        let whole = lay(text.to_owned());
        if whole.size().x <= room {
            return whole;
        }
        let ellipsis = lay("…".to_owned()).size().x;
        let two = 2.0 * lay("a".to_owned()).size().x;
        let (mark, room) = if two > room - ellipsis {
            ("", room)
        } else {
            ("…", room - ellipsis)
        };
        let mut cut = text.to_owned();
        while !cut.is_empty() && lay(cut.clone()).size().x > room {
            cut.pop();
        }
        lay(format!("{cut}{mark}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Cell;

    #[test]
    fn rows_group_by_the_path_and_squarify_fills_the_room() {
        let rows: Vec<Row> = [
            ("hub", "packed", 4.0),
            ("hub", "packed", 2.0),
            ("hub", "unified", 2.0),
            ("runner", "packed", 1.0),
        ]
        .into_iter()
        .map(|(source, format, size)| {
            Row::of([
                ("source", Cell::from(source)),
                ("format", Cell::from(format)),
                ("size", Cell::Number(size)),
            ])
        })
        .collect();
        let tree = nest(&rows.iter().collect::<Vec<_>>(), &["source", "format"], Some("size"));
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].value, 8.0);
        assert_eq!(tree[0].children[0].value, 6.0);
        let room = Rect::from_min_size(pos2(0.0, 0.0), vec2(90.0, 10.0));
        let places = squarify(&[6.0, 2.0, 1.0], room, 0.0);
        let area: f32 = places.iter().map(|one| one.width() * one.height()).sum();
        assert!((area - 900.0).abs() < 0.5, "{area}");
        assert!(
            places
                .iter()
                .all(|one| room.expand(0.01).contains(one.min) && room.expand(0.01).contains(one.max))
        );
    }
}

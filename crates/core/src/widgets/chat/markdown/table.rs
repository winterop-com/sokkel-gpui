//! A Markdown table. Each column is as wide as its words need. In a narrow pane, a column becomes narrower, down to its
//! longest word. Every cell has an edge.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, Role,
    Style, Window, fill, point, prelude::*, px, relative, size,
};

use super::super::rich_text::RichText;
use crate::tokens;

const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 4.0;
/// A cell's room beside its words: its padding and its one edge.
const BESIDE: f32 = PAD_X * 2.0 + 1.0;

pub(super) struct Table {
    id: ElementId,
    rows: Rc<Vec<Vec<RichText>>>,
    head: bool,
    /// Each column's longest word and its longest cell on one line, its room beside them.
    columns: Vec<(f32, f32)>,
    sizes: Rc<RefCell<(Vec<f32>, Vec<f32>)>>,
}

impl Table {
    /// Its rows, the first of them the head when `head` says so.
    pub fn new(id: impl Into<ElementId>, rows: Vec<Vec<RichText>>, head: bool, window: &Window) -> Self {
        let count = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut columns = vec![(BESIDE, BESIDE); count];
        for row in &rows {
            for (column, cell) in columns.iter_mut().zip(row) {
                let (word, whole) = cell.widths(window);
                column.0 = column.0.max(word + BESIDE);
                column.1 = column.1.max(whole + BESIDE);
            }
        }
        Self {
            id: id.into(),
            rows: Rc::new(rows),
            head,
            columns,
            sizes: Rc::default(),
        }
    }

    /// The least width it takes: every column as wide as its longest word.
    pub fn least(&self) -> f32 {
        self.columns.iter().map(|c| c.0).sum::<f32>() + 1.0
    }
}

/// The columns' widths in `room`: what each asks where all fit, else each its least and a share of
/// what is left.
fn widths(columns: &[(f32, f32)], room: f32) -> Vec<f32> {
    let asked: f32 = columns.iter().map(|c| c.1).sum();
    if asked <= room + 0.5 {
        return columns.iter().map(|c| c.1).collect();
    }
    let least: f32 = columns.iter().map(|c| c.0).sum();
    let share = (room - least).max(0.0) / (asked - least).max(1.0);
    // rounded down, so the columns never add up past the room
    columns.iter().map(|c| c.0 + ((c.1 - c.0) * share).floor()).collect()
}

impl Element for Table {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Table)
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let asked: f32 = self.columns.iter().map(|c| c.1).sum();
        let style = Style {
            size: size(relative(1.0).into(), gpui::Length::Auto),
            min_size: size(px(self.least()).into(), gpui::Length::Auto),
            max_size: size(px(asked + 1.0).into(), gpui::Length::Auto),
            ..Default::default()
        };
        let (rows, columns, sizes) = (self.rows.clone(), self.columns.clone(), self.sizes.clone());
        let layout = window.request_measured_layout(style, move |known, available, window, _| {
            let room = known.width.map(f32::from).unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width.into(),
                _ => asked + 1.0,
            });
            let widths = widths(&columns, room - 1.0);
            let heights: Vec<f32> = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .zip(&widths)
                        .map(|(cell, width)| cell.height(width - BESIDE, window))
                        .fold(0.0, f32::max)
                        + PAD_Y * 2.0
                        + 1.0
                })
                .collect();
            let whole = size(
                px(widths.iter().sum::<f32>() + 1.0),
                px(heights.iter().sum::<f32>() + 1.0),
            );
            *sizes.borrow_mut() = (widths, heights);
            whole
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let (widths, heights) = self.sizes.borrow().clone();
        let mut cells = Vec::new();
        let mut top = bounds.top();
        for (row, height) in self.rows.iter().zip(&heights) {
            let mut left = bounds.left();
            for (cell, width) in row.iter().zip(&widths) {
                if !cell.is_empty() {
                    let mut cell = cell.clone().into_any_element();
                    let room = size(px(width - BESIDE), px(height - PAD_Y * 2.0 - 1.0));
                    cell.layout_as_root(room.map(AvailableSpace::Definite), window, cx);
                    cell.prepaint_at(point(left + px(1.0 + PAD_X), top + px(1.0 + PAD_Y)), window, cx);
                    cells.push(cell);
                }
                left += px(*width);
            }
            top += px(*height);
        }
        cells
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        cells: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let t = tokens(window, cx);
        let (widths, heights) = self.sizes.borrow().clone();
        let edge = t.color("border");
        let whole = size(
            px(widths.iter().sum::<f32>() + 1.0),
            px(heights.iter().sum::<f32>() + 1.0),
        );
        if self.head
            && let Some(height) = heights.first()
        {
            let ground = Bounds::new(bounds.origin, size(whole.width, px(*height)));
            window.paint_quad(fill(ground, t.color("muted")));
        }
        let mut at = px(0.0);
        for height in heights.iter().map(|h| px(*h)).chain([px(0.0)]) {
            let line = Bounds::new(point(bounds.left(), bounds.top() + at), size(whole.width, px(1.0)));
            window.paint_quad(fill(line, edge));
            at += height;
        }
        let mut at = px(0.0);
        for width in widths.iter().map(|w| px(*w)).chain([px(0.0)]) {
            let line = Bounds::new(point(bounds.left() + at, bounds.top()), size(px(1.0), whole.height));
            window.paint_quad(fill(line, edge));
            at += width;
        }
        for cell in cells {
            cell.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::widths;

    #[test]
    fn columns_keep_their_longest_word_and_share_the_rest() {
        let columns = [(60.0, 80.0), (100.0, 400.0)];
        assert_eq!(widths(&columns, 600.0), [80.0, 400.0]);
        assert_eq!(widths(&columns, 320.0), [70.0, 250.0]);
        assert_eq!(widths(&columns, 100.0), [60.0, 100.0]);
    }
}

//! Rows drawn only where they are in view, whatever scrolls around them.

use std::ops::Range;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    ScrollHandle, Style, Window, point, px, relative, size,
};

/// Drawn beyond what is in view, so a quick scroll meets rows and not the ground.
const BEYOND: Pixels = px(160.0);

/// How tall each row of a column is.
#[derive(Clone, Debug)]
pub enum RowHeights {
    /// So many, each this tall.
    Even(usize, Pixels),
    /// Where each row starts, and at last where they end.
    Starts(Vec<Pixels>),
}

impl RowHeights {
    pub fn each(heights: impl IntoIterator<Item = Pixels>) -> Self {
        let mut starts = vec![px(0.0)];
        for height in heights {
            starts.push(starts[starts.len() - 1] + height);
        }
        Self::Starts(starts)
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Even(count, _) => *count,
            Self::Starts(starts) => starts.len() - 1,
        }
    }

    pub fn start(&self, row: usize) -> Pixels {
        match self {
            Self::Even(count, height) => *height * row.min(*count) as f32,
            Self::Starts(starts) => starts[row.min(starts.len() - 1)],
        }
    }

    pub fn height(&self, row: usize) -> Pixels {
        self.start(row + 1) - self.start(row)
    }

    pub fn total(&self) -> Pixels {
        self.start(self.count())
    }

    /// The row that holds `y`; the nearest one beyond the ends, `None` without rows.
    pub fn at(&self, y: Pixels) -> Option<usize> {
        let last = self.count().checked_sub(1)?;
        Some(match self {
            Self::Even(_, height) => ((y / *height).floor().max(0.0) as usize).min(last),
            Self::Starts(starts) => starts.partition_point(|start| *start <= y).saturating_sub(1).min(last),
        })
    }

    fn within(&self, from: Pixels, to: Pixels) -> Range<usize> {
        match (self.at(from), self.at(to)) {
            (Some(first), Some(last)) if to > px(0.0) && from < self.total() => first..last + 1,
            _ => 0..0,
        }
    }
}

type Measured = Box<dyn Fn(usize, Pixels, &mut Window, &mut App)>;
type Draw = Box<dyn FnOnce(Range<usize>, Pixels, &mut Window, &mut App) -> Vec<AnyElement>>;

/// A column as wide as its room and as tall as `heights` says, which asks `draw` for the rows in
/// view alone, given the width they have.
pub fn rows_in_view(
    heights: RowHeights,
    draw: impl FnOnce(Range<usize>, Pixels, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> RowsInView {
    RowsInView {
        heights,
        draw: Some(Box::new(draw)),
        reveal: None,
        measured: None,
    }
}

pub struct RowsInView {
    heights: RowHeights,
    draw: Option<Draw>,
    reveal: Option<(usize, ScrollHandle)>,
    measured: Option<Measured>,
}

impl RowsInView {
    /// Rows stand at their own heights, and `told` hears of each that is not as tall as `heights`
    /// says, for the next frame to place the others by.
    pub fn measured(mut self, told: impl Fn(usize, Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.measured = Some(Box::new(told));
        self
    }

    /// Scrolls until `row` is in view.
    pub fn reveal(mut self, row: Option<usize>, scroll: &ScrollHandle) -> Self {
        self.reveal = row.map(|row| (row, scroll.clone()));
        self
    }
}

impl Element for RowsInView {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.0).into(), self.heights.total().into()),
            flex_shrink: 0.0,
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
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
        let view = window.content_mask().bounds;
        if let Some((row, scroll)) = self.reveal.take() {
            let (top, bottom) = (self.heights.start(row), self.heights.start(row + 1));
            let (from, to) = (view.top() - bounds.top(), view.bottom() - bounds.top());
            let by = if top < from {
                from - top
            } else {
                (to - bottom).min(px(0.0))
            };
            if by != px(0.0) {
                scroll.set_offset(scroll.offset() + point(px(0.0), by));
                cx.notify(window.current_view());
            }
        }
        let shown = self.heights.within(
            view.top() - bounds.top() - BEYOND,
            view.bottom() - bounds.top() + BEYOND,
        );
        let first = shown.start;
        let Some(draw) = self.draw.take() else {
            return Vec::new();
        };
        let mut rows = draw(shown, bounds.size.width, window, cx);
        let mut top = self.heights.start(first);
        for (nth, row) in rows.iter_mut().enumerate() {
            let at = first + nth;
            let said = self.heights.height(at);
            let mut room = size(bounds.size.width, said).map(AvailableSpace::Definite);
            if self.measured.is_some() {
                room.height = AvailableSpace::MinContent;
            }
            let drawn = row.layout_as_root(room, window, cx).height;
            row.prepaint_at(bounds.origin + point(px(0.0), top), window, cx);
            top += match &self.measured {
                Some(told) => {
                    if (drawn - said).abs() > px(0.5) {
                        told(at, drawn, window, cx);
                    }
                    drawn
                }
                None => said,
            };
        }
        rows
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in rows {
            row.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_finds_its_row_and_a_view_its_rows() {
        let even = RowHeights::Even(100, px(40.0));
        assert_eq!(even.at(px(79.0)), Some(1));
        assert_eq!(even.at(px(-5.0)), Some(0));
        assert_eq!(even.within(px(100.0), px(200.0)), 2..6);
        assert_eq!(even.within(px(5000.0), px(6000.0)), 0..0);
        let each = RowHeights::each([px(20.0), px(60.0), px(20.0)]);
        assert_eq!(each.total(), px(100.0));
        assert_eq!(each.height(1), px(60.0));
        assert_eq!(each.at(px(20.0)), Some(1));
        assert_eq!(each.within(px(30.0), px(50.0)), 1..2);
        assert_eq!(RowHeights::Even(0, px(40.0)).within(px(0.0), px(100.0)), 0..0);
    }
}

//! Rows that are drawn only where they are visible, in any container that scrolls.

use std::ops::Range;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    ScrollHandle, Style, Window, point, px, relative, size,
};

/// Drawn beyond what is in view, so a quick scroll meets rows and not the ground.
const BEYOND: Pixels = px(160.0);

/// The heights of the rows of a column.
#[derive(Clone, Debug)]
pub enum RowHeights {
    /// The number of rows, and the height of each one.
    Even(usize, Pixels),
    /// The start of each row, and last the end of all the rows.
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

    /// The row at `y`. Beyond the ends, it is the nearest row, and `None` if there are no rows.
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
type DrawOne = Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>;
type DrawUnseen = Box<dyn FnMut(Range<usize>, &mut Window, &mut App) -> AnyElement>;

struct Steady {
    sure: Box<dyn Fn(usize, Pixels, &App) -> bool>,
    scroll: Option<ScrollHandle>,
}

/// A column as wide as its container and as high as `heights` tells. It calls `draw` for only the visible rows, with
/// their width.
pub fn rows_in_view(
    heights: RowHeights,
    draw: impl FnOnce(Range<usize>, Pixels, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> RowsInView {
    RowsInView {
        heights,
        draw: Some(Box::new(draw)),
        reveal: None,
        measured: None,
        steady: None,
        kept: None,
        unseen: None,
    }
}

pub struct RowsInView {
    heights: RowHeights,
    draw: Option<Draw>,
    reveal: Option<(usize, ScrollHandle)>,
    measured: Option<Measured>,
    steady: Option<Steady>,
    kept: Option<(Vec<usize>, DrawOne)>,
    unseen: Option<DrawUnseen>,
}

impl RowsInView {
    /// Lets the rows have their own heights. `told` is called for each row whose height is different from the one in
    /// `heights`. The next frame can then put the others in the correct positions.
    pub fn measured(mut self, told: impl Fn(usize, Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.measured = Some(Box::new(told));
        self
    }

    /// For heights that are estimates until the row is drawn, together with [`Self::measured`]. `sure` tells whether
    /// the height of a row comes from a draw at the given width. The visible rows stay in their place while the heights
    /// above them change, and the code adjusts `scroll` for this. `told` is called for every row whose height is not
    /// certain yet.
    pub fn steady(
        mut self,
        sure: impl Fn(usize, Pixels, &App) -> bool + 'static,
        scroll: Option<ScrollHandle>,
    ) -> Self {
        let sure = Box::new(sure);
        self.steady = Some(Steady { sure, scroll });
        self
    }

    /// The rows that are always drawn, at any position, such as the row that has the focus.
    pub fn keeping(
        mut self,
        mut rows: Vec<usize>,
        draw: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        rows.sort_unstable();
        rows.dedup();
        rows.retain(|row| *row < self.heights.count());
        self.kept = Some((rows, Box::new(draw)));
        self
    }

    /// An element for each group of rows that is not drawn. It uses no space, and is drawn among the other rows at the
    /// place of its group.
    pub fn unseen(mut self, draw: impl FnMut(Range<usize>, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.unseen = Some(Box::new(draw));
        self
    }

    /// Scrolls until `row` is visible.
    pub fn reveal(mut self, row: Option<usize>, scroll: &ScrollHandle) -> Self {
        self.reveal = row.map(|row| (row, scroll.clone()));
        self
    }

    fn stand_in(
        &mut self,
        rows: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let draw = self.unseen.as_mut().filter(|_| !rows.is_empty())?;
        let mut element = draw(rows, window, cx);
        element.layout_as_root(size(px(0.0), px(0.0)).map(AvailableSpace::Definite), window, cx);
        element.prepaint_at(bounds.origin, window, cx);
        Some(element)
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
        let (from, to) = (view.top() - bounds.top(), view.bottom() - bounds.top());
        let shown = self.heights.within(from - BEYOND, to + BEYOND);
        let Some(draw) = self.draw.take() else {
            return Vec::new();
        };
        let width = bounds.size.width;
        let mut rows: Vec<(usize, AnyElement)> = shown.clone().zip(draw(shown.clone(), width, window, cx)).collect();
        if let Some((kept, draw)) = &mut self.kept {
            kept.retain(|row| !shown.contains(row));
            rows.extend(kept.iter().map(|row| (*row, draw(*row, window, cx))));
            rows.sort_by_key(|(row, _)| *row);
        }

        let sure = |row, cx: &App| self.steady.as_ref().is_none_or(|steady| (steady.sure)(row, width, cx));
        // how tall each row is, and how much taller than it was said to be
        let sizes: Vec<(Pixels, Pixels)> = rows
            .iter_mut()
            .map(|(row, element)| {
                let said = self.heights.height(*row);
                let mut room = size(width, said).map(AvailableSpace::Definite);
                if self.measured.is_some() {
                    room.height = AvailableSpace::MinContent;
                }
                let drawn = element.layout_as_root(room, window, cx).height;
                let Some(told) = &self.measured else {
                    return (said, px(0.0));
                };
                if (drawn - said).abs() <= px(0.5) && sure(*row, cx) {
                    return (drawn, px(0.0));
                }
                told(*row, drawn, window, cx);
                (drawn, drawn - said)
            })
            .collect();

        // the row that stays where it is: the first the reader sees at the height it had
        let mut seen = shown.clone().filter(|row| self.heights.start(row + 1) > from);
        let still = match &self.steady {
            Some(_) => seen.clone().find(|row| sure(*row, cx)).or_else(|| seen.next()),
            None => None,
        };
        let still = still.unwrap_or(shown.start);
        let mut top = self.heights.start(shown.start);
        let mut above = px(0.0);
        for ((row, _), (_, grown)) in rows.iter().zip(&sizes).filter(|((row, _), _)| *row < still) {
            above += *grown;
            if shown.contains(row) {
                top -= *grown;
            }
        }
        if above != px(0.0)
            && let Some(scroll) = self.steady.as_ref().and_then(|steady| steady.scroll.clone())
        {
            // with the heights told, which move all below by as much
            window.defer(cx, move |_, _| {
                scroll.set_offset(scroll.offset() - point(px(0.0), above));
            });
        }

        let mut out = Vec::with_capacity(rows.len());
        let mut next = 0;
        let end = self.heights.count();
        for ((row, mut element), (drawn, _)) in rows.into_iter().zip(sizes) {
            out.extend(self.stand_in(next..row, bounds, window, cx));
            next = row + 1;
            let at = if shown.contains(&row) {
                top += drawn;
                top - drawn
            } else {
                self.heights.start(row)
            };
            element.prepaint_at(bounds.origin + point(px(0.0), at), window, cx);
            out.push(element);
        }
        out.extend(self.stand_in(next..end, bounds, window, cx));
        out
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

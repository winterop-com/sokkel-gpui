//! Tiles in equal columns, as many as fit with none narrower than the least (the web's `Columns`,
//! `fill`), one of them taken large where there is the room.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    Point, Size, Style, Window, point, px, relative, size,
};

/// From this width a tile may stand two columns wide and two rows tall.
const LARGE_FROM: Pixels = px(672.0);

/// How much taller than the others a tile is at a width.
pub(crate) type More = Rc<dyn Fn(usize, Pixels, &Window) -> Pixels>;

#[derive(Clone)]
pub(crate) struct Tiling {
    pub min: Pixels,
    pub gap: Pixels,
    /// Between the rows, where that is not `gap`.
    pub row_gap: Option<Pixels>,
    /// How tall a tile is at a width.
    pub height: Rc<dyn Fn(Pixels) -> Pixels>,
    /// What a tile needs over that at a width: its row grows with it. Asked of every tile, so for
    /// grids of a few hundred, none of them large.
    pub more: Option<More>,
    /// The one taken large, which comes first.
    pub large: Option<usize>,
}

impl Tiling {
    /// How `count` tiles stand in a room this wide.
    pub fn arrange(&self, count: usize, width: Pixels) -> Arranged {
        let columns = (((width + self.gap) / (self.min + self.gap)).floor() as usize).max(1);
        let wide = (width - self.gap * (columns - 1) as f32) / columns as f32;
        let large = self.large.filter(|large| *large < count);
        // the large one is worth four places, so three more than it stands for
        let spans = large.is_some() && columns >= 2 && width >= LARGE_FROM;
        let cells = count + if spans { 3 } else { 0 };
        let rows = cells.div_ceil(columns).max(if spans { 2 } else { 0 });
        let tall = (self.height)(wide);
        let row_gap = self.row_gap.unwrap_or(self.gap);
        let large_cell = spans.then(|| {
            let side = wide * 2.0 + self.gap;
            size(side, (self.height)(side))
        });
        // the large one keeps its shape, a little less than two tiles and the gap between them: with
        // no tile in the second row beside it, the two rows are as tall as it is
        let slack = large_cell
            .filter(|_| columns == 2 || count < columns)
            .map_or(px(0.0), |large| tall * 2.0 + row_gap - large.height);
        Arranged {
            columns,
            cell: size(wide, tall),
            large_cell,
            slack,
            gap: self.gap,
            row_gap,
            large,
            count,
            rows: Vec::new(),
            tall: (tall * rows as f32 + row_gap * (rows as f32 - 1.0) - slack).max(px(0.0)),
        }
    }

    /// The same with each row as tall as its tallest tile.
    fn fitted(&self, count: usize, width: Pixels, window: &Window) -> Arranged {
        let mut arranged = self.arrange(count, width);
        let Some(more) = &self.more else {
            return arranged;
        };
        let mut top = px(0.0);
        for first in (0..count).step_by(arranged.columns) {
            let row = first..(first + arranged.columns).min(count);
            let taller = row.map(|nth| more(nth, arranged.cell.width, window));
            let tall = arranged.cell.height + taller.fold(px(0.0), Pixels::max);
            arranged.rows.push((top, tall));
            top += tall + arranged.row_gap;
        }
        arranged.tall = (top - arranged.row_gap).max(px(0.0));
        arranged
    }
}

/// Where each tile stands, reckoned as it is asked for: a gallery may hold thousands.
pub(crate) struct Arranged {
    columns: usize,
    cell: Size<Pixels>,
    /// The large one's size, where there is room for it to be large.
    large_cell: Option<Size<Pixels>>,
    /// How much less than two rows of tiles its two rows are.
    slack: Pixels,
    gap: Pixels,
    row_gap: Pixels,
    large: Option<usize>,
    count: usize,
    /// Where each row starts and how tall it is, where they are not all alike.
    rows: Vec<(Pixels, Pixels)>,
    /// How tall they are together.
    pub tall: Pixels,
}

impl Arranged {
    /// The row and the column of the tile that comes `nth` after the large one, or of all.
    fn place(&self, nth: usize) -> (usize, usize) {
        if self.large_cell.is_none() {
            return (nth / self.columns, nth % self.columns);
        }
        // beside the large one, two columns less in each of two rows
        let beside = self.columns - 2;
        if nth < beside * 2 {
            (nth / beside, 2 + nth % beside)
        } else {
            let after = nth - beside * 2;
            (2 + after / self.columns, after % self.columns)
        }
    }

    pub fn tile(&self, nth: usize) -> Bounds<Pixels> {
        if let Some(large) = self.large_cell.filter(|_| self.large == Some(nth)) {
            return Bounds::new(Point::default(), large);
        }
        let (row, column) = match (self.large, self.large_cell) {
            (Some(large), Some(_)) => self.place(nth - usize::from(nth > large)),
            (Some(large), None) if nth == large => (0, 0),
            (Some(large), None) => self.place(nth + usize::from(nth < large)),
            _ => self.place(nth),
        };
        let step = self.cell + size(self.gap, self.row_gap);
        let left = step.width * column as f32;
        match self.rows.get(row) {
            Some((top, tall)) => Bounds::new(point(left, *top), size(self.cell.width, *tall)),
            None => {
                let under = if row > 1 { self.slack } else { px(0.0) };
                Bounds::new(point(left, step.height * row as f32 - under), self.cell)
            }
        }
    }

    /// The tiles any of which shows between two heights.
    pub fn within(&self, from: Pixels, to: Pixels) -> Vec<usize> {
        let shows = |nth: &usize| {
            let at = self.tile(*nth);
            at.bottom() > from && at.top() < to
        };
        let step = self.cell.height + self.row_gap;
        if !self.rows.is_empty() || step <= px(0.0) {
            return (0..self.count).filter(shows).collect();
        }
        let first = ((from / step).floor().max(0.0) as usize).min(self.count);
        let last = ((to + self.slack) / step).ceil().max(0.0) as usize;
        // a row holds `columns` tiles, or fewer beside the large one, which comes before its place
        let start = (first * self.columns).saturating_sub(4);
        let end = (last * self.columns + 1).min(self.count);
        let near = (start..end.max(start)).filter(|nth| Some(*nth) != self.large);
        let near = self.large.into_iter().chain(near);
        near.filter(shows).collect()
    }
}

type Draw = Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>;

pub(crate) struct Tiles {
    tiling: Tiling,
    count: usize,
    draw: Draw,
}

/// `count` tiles, of which only those in view are drawn, each once.
pub(crate) fn tiles(
    tiling: Tiling,
    count: usize,
    draw: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> Tiles {
    Tiles {
        tiling,
        count,
        draw: Box::new(draw),
    }
}

impl Element for Tiles {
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
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        let (tiling, count) = (self.tiling.clone(), self.count);
        let layout = window.request_measured_layout(style, move |known, room, window, _| {
            let width = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent => tiling.min,
                AvailableSpace::MaxContent => (tiling.min + tiling.gap) * count.max(1) as f32,
            });
            size(width, tiling.fitted(count, width, window).tall)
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
        let arranged = self.tiling.fitted(self.count, bounds.size.width, window);
        let view = window.content_mask().bounds;
        // a row more on either side, for the next Tab
        let more = arranged.cell.height + arranged.row_gap;
        let shown = arranged.within(view.top() - bounds.top() - more, view.bottom() - bounds.top() + more);
        let drawn = shown.into_iter().map(|nth| {
            let at = arranged.tile(nth);
            let mut tile = (self.draw)(nth, window, cx);
            tile.layout_as_root(at.size.map(AvailableSpace::Definite), window, cx);
            tile.prepaint_at(bounds.origin + at.origin, window, cx);
            tile
        });
        drawn.collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        tiles: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for tile in tiles {
            tile.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(large: Option<usize>) -> Tiling {
        Tiling {
            min: px(160.0),
            gap: px(8.0),
            row_gap: None,
            height: Rc::new(|width| width * 0.5),
            more: None,
            large,
        }
    }

    /// Each tile's box, and how tall they are together.
    fn boxes(tiling: &Tiling, count: usize, width: f32) -> (Vec<Bounds<Pixels>>, Pixels) {
        let arranged = tiling.arrange(count, px(width));
        ((0..count).map(|nth| arranged.tile(nth)).collect(), arranged.tall)
    }

    #[test]
    fn as_many_columns_as_fit() {
        let (boxes_of_four, height) = boxes(&wall(None), 4, 520.0);
        let cell = boxes_of_four[0].size;
        assert_eq!(boxes_of_four[2].origin.x, cell.width * 2.0 + px(16.0));
        assert_eq!(boxes_of_four[3].origin, point(px(0.0), cell.height + px(8.0)));
        assert_eq!(height, cell.height * 2.0 + px(8.0));
        // never none, however narrow
        assert_eq!(boxes(&wall(None), 1, 90.0).0[0].size.width, px(90.0));
        assert_eq!(boxes(&wall(None), 0, 520.0).1, px(0.0));
    }

    #[test]
    fn the_large_one_comes_first_and_the_rest_fill_in_around_it() {
        let wall = wall(Some(2));
        let (wide, height) = boxes(&wall, 4, 700.0);
        let cell = wide[0].size;
        assert_eq!(wide[2].origin, point(px(0.0), px(0.0)));
        assert_eq!(wide[2].size.width, cell.width * 2.0 + px(8.0));
        assert_eq!(wide[0].origin.x, (cell.width + px(8.0)) * 2.0);
        assert_eq!(wide[3].origin.y, cell.height + px(8.0));
        assert_eq!(height, cell.height * 2.0 + px(8.0));
        // under it, the rows are whole again
        assert_eq!(
            boxes(&wall, 6, 700.0).0[5].origin,
            point(px(0.0), (cell.height + px(8.0)) * 2.0)
        );
        // with none beside its second row, the wall ends where it does
        let (few, height) = boxes(&wall, 3, 1200.0);
        assert_eq!(height, few[2].size.height);
        assert!(height < few[0].size.height * 2.0 + px(8.0));
        // and so do the rows under it where it fills the wall
        let wall_of_two = Tiling {
            min: px(300.0),
            ..wall.clone()
        };
        let (two, _) = boxes(&wall_of_two, 4, 700.0);
        assert_eq!(two[0].origin, point(px(0.0), two[2].size.height + px(8.0)));
        // too narrow a wall only moves it to the front
        let (narrow, _) = boxes(&wall, 4, 400.0);
        assert_eq!(narrow[2].size.width, narrow[0].size.width);
        assert_eq!(narrow[2].origin.x, px(0.0));
    }

    #[test]
    fn only_the_tiles_in_view_are_found_of_ten_thousand() {
        for large in [None, Some(2), Some(9_000)] {
            let arranged = wall(large).arrange(10_000, px(700.0));
            let (from, to) = (px(3_000.0), px(3_400.0));
            let shows = |nth: &usize| arranged.tile(*nth).bottom() > from && arranged.tile(*nth).top() < to;
            let mut found = arranged.within(from, to);
            found.sort();
            assert_eq!(found, (0..10_000).filter(shows).collect::<Vec<_>>());
            assert!(found.len() < 40);
        }
    }
}

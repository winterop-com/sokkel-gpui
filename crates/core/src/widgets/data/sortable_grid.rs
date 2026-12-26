//! Sortable grid (sokkel-design `parts/sortable-grid`): cards that the user puts in order, with a drag or from the
//! keyboard.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Pixels, Point, Render, Role, SharedString, Window, div, prelude::*, px,
};

use super::pieces::grip;
use crate::widgets::frame::own_width;
use crate::widgets::sortable::Moves;
use crate::{Moved, PaintExt, Sorting, focus, focus_outline, phrase, probe, ring, tokens};

const GAP: f32 = 12.0;

/// The position of a card, given to the function that draws it.
pub struct SortableCell {
    /// The place of the card in the grid, counted from 0.
    pub place: usize,
    pub dragged: bool,
    /// The copy that follows the pointer.
    pub copy: bool,
    grip: Option<AnyElement>,
}

impl SortableCell {
    /// The grip, for a grid with [`SortableGrid::by_grip`]. The card draws it at the place that it chooses.
    pub fn grip(&mut self) -> Option<AnyElement> {
        self.grip.take()
    }
}

type Draw = Rc<dyn Fn(&mut SortableCell, &mut Window, &mut App) -> AnyElement>;

/// One card of a [`SortableGrid`]: its key, which stays the same after a move, its name, and the function that draws
/// it.
#[derive(Clone)]
pub struct SortableItem {
    key: SharedString,
    label: SharedString,
    draw: Draw,
}

impl SortableItem {
    pub fn new<E: IntoElement>(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        draw: impl Fn(&mut SortableCell, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            draw: Rc::new(move |cell, window, cx| draw(cell, window, cx).into_any_element()),
        }
    }
}

#[derive(IntoElement)]
pub struct SortableGrid {
    id: ElementId,
    items: Vec<SortableItem>,
    label: SharedString,
    kind: SharedString,
    least: Pixels,
    by_grip: bool,
    disabled: bool,
    moved: Option<Moves>,
}

impl SortableGrid {
    /// `label` tells what the grid contains.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        items: impl IntoIterator<Item = SortableItem>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().collect(),
            label: label.into(),
            kind: "card".into(),
            least: px(192.0),
            by_grip: false,
            disabled: false,
            moved: None,
        }
    }

    /// Called when the user moves a card from one place to another. The grid shows the order that the app gives.
    pub fn on_move(mut self, moved: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    /// The user drags a card by the grip that the card draws ([`SortableCell::grip`]), not by the full card.
    pub fn by_grip(mut self) -> Self {
        self.by_grip = true;
        self
    }

    /// The minimum width of a cell. A row has as many cells as fit.
    pub fn min_item_width(mut self, width: impl Into<Pixels>) -> Self {
        self.least = width.into();
        self
    }

    /// The kind of the cards for a drop place outside the grid ([`DragData::kind`](crate::DragData::kind)).
    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = kind.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// How many cells of at least `least` stand side by side in `width`.
fn across(width: Pixels, least: Pixels) -> usize {
    let fit = (f32::from(width) + GAP) / (f32::from(least) + GAP);
    (fit.floor() as usize).max(1)
}

/// What follows the pointer: the card as it is, as large as its cell.
struct SortCopy {
    draw: Draw,
    place: usize,
    size: gpui::Size<Pixels>,
    shift: Point<Pixels>,
}

impl Render for SortCopy {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut cell = SortableCell {
            place: self.place,
            dragged: false,
            copy: true,
            grip: None,
        };
        div()
            .relative()
            .left(self.shift.x)
            .top(self.shift.y)
            .flex()
            .w(self.size.width)
            .h(self.size.height)
            .rounded(t.radius("surface"))
            .elevation(&t, "pop")
            .child(div().flex_1().min_w_0().child((self.draw)(&mut cell, window, cx)))
    }
}

impl RenderOnce for SortableGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let columns = width.map_or(1, |width| across(width, self.least));
        let movable = self.moved.is_some() && !self.disabled;
        let whole = movable && !self.by_grip;
        let names = self.items.iter().map(|item| (item.key.clone(), item.label.clone()));
        let mut sorting = Sorting::new(self.id.clone(), names, window, cx).grid().kind(self.kind);
        if let Some(moved) = self.moved {
            sorting = sorting.on_move(move |to, window, cx| moved(to, window, cx));
        }
        let radius = t.radius("surface");

        let order = sorting.order(cx).into_iter().enumerate();
        let cells: Vec<_> = order
            .map(|(place, at)| {
                let item = &self.items[at];
                let id = sorting.key(at);
                let own = focus(id.clone(), window, cx);
                let dragged = sorting.moving(at, cx);
                let mut cell = SortableCell {
                    place,
                    dragged,
                    copy: false,
                    grip: None,
                };
                let lifts = |el| {
                    let draw = item.draw.clone();
                    sorting.handle_as(at, el, &own.handle, move |_, stands, held, window, cx| {
                        // from what it is held by, its grip or itself, back to its own corner
                        let shift = stands.origin - (window.mouse_position() - held);
                        let (draw, size) = (draw.clone(), stands.size);
                        cx.new(|_| SortCopy {
                            draw,
                            place,
                            size,
                            shift,
                        })
                    })
                };
                if movable && self.by_grip {
                    let words = phrase(cx, "sortable.move", &[("item", (&item.label).into())]);
                    let grip = lifts(grip((id.clone(), "grip"), words, &own, None, &t));
                    cell.grip = Some(grip.into_any_element());
                }
                let content = (item.draw)(&mut cell, window, cx);
                let el = sorting
                    .item(at, div())
                    .id(id)
                    .aria_label(item.label.clone())
                    .flex()
                    .min_w_0()
                    .when(dragged, |el| el.opacity(0.4))
                    .child(div().flex_1().min_w_0().child(content));
                if !whole {
                    return el.role(Role::ListItem);
                }
                lifts(el)
                    .role(Role::Button)
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .child(probe(item.label.clone()))
                    .when(own.visible, |el| el.child(ring(focus_outline(&t), radius, px(0.0))))
            })
            .collect();
        sorting
            .area(div(), cx)
            .role(Role::List)
            .aria_label(self.label)
            .w_full()
            .grid()
            .grid_cols(columns as u16)
            .gap(px(GAP))
            .children(cells)
            .child(ruler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_across_as_fit() {
        assert_eq!(across(px(192.0 * 3.0 + 24.0), px(192.0)), 3);
        assert_eq!(across(px(192.0 * 3.0 + 23.0), px(192.0)), 2);
        assert_eq!(across(px(100.0), px(192.0)), 1);
    }
}

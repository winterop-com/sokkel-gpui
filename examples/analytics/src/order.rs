//! A list a person puts in order, as a funnel's steps or a report's panels: each row dragged by its
//! grip to its place, or taken out, with a menu of what can be added under it.

use std::rc::Rc;

use gpui::{App, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Button, Cell, Column, ControlSize, IconButton, Menu, MenuItem, Moved, StackPlace, Table, icons};

use crate::app::Hand;

/// One row: what it is called, which no other of the list is, and its figure.
struct Line {
    place: usize,
    name: &'static str,
    figure: SharedString,
}

/// What a person did to the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reorder {
    Move { from: usize, to: usize },
    Remove(usize),
}

impl Reorder {
    pub fn apply<T: Clone>(self, items: &[T]) -> Vec<T> {
        let mut items = items.to_vec();
        match self {
            Self::Move { from, to } => {
                let item = items.remove(from);
                items.insert(to, item);
            }
            Self::Remove(at) => {
                items.remove(at);
            }
        }
        items
    }
}

/// The items in order, numbered; `figure` heads a column of figures after the name.
pub fn list(
    noun: &'static str,
    figure: Option<&'static str>,
    items: impl IntoIterator<Item = (&'static str, String)>,
    empty: &'static str,
    change: impl Fn(Reorder, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let lines = items.into_iter().enumerate().map(|(place, (name, figure))| Line {
        place,
        name,
        figure: figure.into(),
    });
    let change = Rc::new(change);
    let moves = change.clone();
    let number = Column::new("place", "#", |line: &Line| {
        Cell::text((line.place + 1).to_string()).muted()
    })
    .width(px(40.0))
    .end()
    // stacked on a phone, the number leads each row's name
    .stack(StackPlace::Lead);
    let name = Column::new("name", noun, |line: &Line| line.name).share(px(144.0), 1.0);
    let figure = figure.map(|head| {
        Column::new("figure", head, |line: &Line| line.figure.clone())
            .width(px(112.0))
            .end()
    });
    let remove = Column::drawn("remove", "", move |line: &Line, _, _| {
        let (change, place) = (change.clone(), line.place);
        Cell::element(
            IconButton::new("remove", icons::X, format!("Take {} out", line.name))
                .size(ControlSize::Xs)
                .on_click(move |_, window, cx| change(Reorder::Remove(place), window, cx)),
        )
    });
    let columns = [
        Some(number),
        Some(name),
        figure,
        Some(remove.width(px(40.0)).end().fixed()),
    ];
    Table::new(
        "order",
        noun,
        lines.collect::<Vec<_>>(),
        |line: &Line| line.name.into(),
        columns.into_iter().flatten(),
    )
    .list()
    .stack_below(px(360.0))
    .compact()
    .empty(empty)
    .on_move(move |moved: &Moved, window, cx| {
        let (from, to) = (moved.from, moved.to);
        moves(Reorder::Move { from, to }, window, cx);
    })
}

/// The button under the list, with what is not in it yet.
pub fn add<T: Copy + 'static>(
    label: &'static str,
    left: impl IntoIterator<Item = (T, &'static str)>,
    add: impl Fn(&mut crate::app::Analytics, T) + Clone + 'static,
    hand: &Hand,
) -> impl IntoElement {
    let items = left.into_iter().map(|(item, name)| {
        let add = add.clone();
        MenuItem::action(name, hand.press(move |app, _, _| add(app, item))).into()
    });
    let items: Vec<MenuItem> = items.collect();
    let none = items.is_empty();
    let menu = Menu::new("add", items).trigger(move |menu, _, cx| {
        Button::new("add", label)
            .outline()
            .size(ControlSize::Sm)
            .icon(icons::PLUS)
            .disabled(none)
            .menu(menu.is_open(cx))
            .on_click(menu.toggles())
    });
    div().flex().child(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_reordered_by_place() {
        let list = ['a', 'b', 'c', 'd'];
        assert_eq!(Reorder::Move { from: 0, to: 2 }.apply(&list), ['b', 'c', 'a', 'd']);
        assert_eq!(Reorder::Move { from: 3, to: 0 }.apply(&list), ['d', 'a', 'b', 'c']);
        assert_eq!(Reorder::Remove(1).apply(&list), ['a', 'c', 'd']);
    }
}

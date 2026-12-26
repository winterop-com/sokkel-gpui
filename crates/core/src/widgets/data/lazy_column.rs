//! A long column of elements of any height. It draws only the visible part.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, ScrollHandle, SharedString, Window, prelude::*, px};

use super::{RowHeights, rows_in_view};
use crate::innermost;

/// What a row not drawn yet is taken to be tall.
const GUESS: Pixels = px(200.0);

type DrawRow = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// Rows, one below the other, in any container that scrolls, such as the answers of a long conversation. When a row
/// grows, only that row needs a new layout, not the column. The state inside a row starts again when the row comes back
/// into view, so the app must keep the state that it needs.
#[derive(IntoElement)]
pub struct LazyColumn {
    id: ElementId,
    keys: Vec<SharedString>,
    draw: DrawRow,
}

impl LazyColumn {
    /// `keys` names each row, and the column keeps the height of a row by its key. `draw` is called with the index of a
    /// row. For space between rows, give the rows padding.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        keys: impl IntoIterator<Item = SharedString>,
        draw: impl Fn(usize, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            keys: keys.into_iter().collect(),
            draw: Rc::new(move |nth, window, cx| draw(nth, window, cx).into_any_element()),
        }
    }
}

impl RenderOnce for LazyColumn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let known = window.use_keyed_state(self.id.clone(), cx, |_, _| HashMap::<SharedString, Pixels>::new());
        let heights = {
            let known = known.read(cx);
            RowHeights::each(self.keys.iter().map(|key| known.get(key).copied().unwrap_or(GUESS)))
        };
        let scroll = innermost::<ScrollHandle>(cx);
        let (draw, keys, id) = (self.draw, self.keys.clone(), self.id);
        let (all, sure) = (Rc::new(self.keys), known.clone());
        let known_key = all.clone();
        rows_in_view(heights, move |shown, _, window, cx| {
            window.with_id(id, |window| {
                shown
                    .map(|nth| {
                        let row = window.with_id(keys[nth].clone(), |window| draw(nth, window, cx));
                        gpui::div().id(keys[nth].clone()).w_full().child(row).into_any_element()
                    })
                    .collect()
            })
        })
        .steady(move |nth, _, cx| sure.read(cx).contains_key(&known_key[nth]), scroll)
        .measured(move |nth, height, window, cx| {
            let (known, key) = (known.clone(), all[nth].clone());
            window.defer(cx, move |_, cx| {
                known.update(cx, |known, cx| {
                    known.insert(key, height);
                    cx.notify();
                });
            });
        })
    }
}

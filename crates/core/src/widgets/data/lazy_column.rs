//! A long column of things of any height, drawn only where it is in view.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, ScrollHandle, SharedString, Window, point, prelude::*, px};

use super::{RowHeights, rows_in_view};
use crate::innermost;

/// What a row not drawn yet is taken to be tall.
const GUESS: Pixels = px(200.0);

type DrawRow = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// Rows under one another in whatever scrolls around them, such as the answers of a long
/// conversation: one that grows costs itself, not the column. What stands in a row starts afresh
/// when it comes back into view, so state that should last belongs to the app.
#[derive(IntoElement)]
pub struct LazyColumn {
    id: ElementId,
    keys: Vec<SharedString>,
    draw: DrawRow,
}

impl LazyColumn {
    /// `keys` names each row, by which its height is kept; `draw` is asked for the row of so many.
    /// A space between rows is the row's own padding.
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
        let (all, starts) = (Rc::new(self.keys), heights.clone());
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
        .measured(move |nth, height, window, cx| {
            let grown = height - starts.height(nth);
            let above = scroll.clone().filter(|scroll| {
                let top = scroll.bounds().top() - scroll.offset().y;
                // a first guess set right over the reader's eyes must not move what they read
                starts.start(nth) < top - scroll.bounds().top() && !known.read(cx).contains_key(&all[nth])
            });
            let (known, key) = (known.clone(), all[nth].clone());
            window.defer(cx, move |_, cx| {
                known.update(cx, |known, cx| {
                    known.insert(key, height);
                    cx.notify();
                });
                if let Some(scroll) = above {
                    scroll.set_offset(scroll.offset() - point(px(0.0), grown));
                }
            });
        })
    }
}

//! Columns (sokkel-ui `Columns`): sections side by side, as wide and as tall as each other.

use gpui::{AnyElement, App, Pixels, Window, div, prelude::*, px};

use crate::tokens;

/// Side by side from a width of the window up, and one under the other below it.
#[derive(IntoElement)]
pub struct Columns {
    count: u16,
    from: Pixels,
    children: Vec<AnyElement>,
}

impl Columns {
    pub fn new(count: u16) -> Self {
        Self {
            count,
            from: px(768.0),
            children: Vec::new(),
        }
    }

    /// The window's width they stand side by side from, 768 without it.
    pub fn from(mut self, width: impl Into<Pixels>) -> Self {
        self.from = width.into();
        self
    }
}

impl ParentElement for Columns {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Columns {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wide = window.viewport_size().width >= self.from;
        div()
            .grid()
            .grid_cols(if wide { self.count } else { 1 })
            .w_full()
            .min_w_0()
            .gap(tokens(window, cx).density("section-gap"))
            .children(self.children)
    }
}

//! App bar (sokkel-ui `AppBar`): the bar along the top of a screen drawn without a
//! [`crate::Shell`], in the look the shell gives its own.

use gpui::{AnyElement, App, Window, div, prelude::*};

use crate::{TopBar, desktop, tokens};

/// A [`TopBar`] over a screen of its own, such as a public page. In a window without a title bar the
/// window is dragged by it, and it leaves room for the window's buttons. Its children are drawn over
/// it, such as a [`crate::LoadingBar`] along its foot.
#[derive(IntoElement)]
pub struct AppBar {
    bar: TopBar,
    over: Vec<AnyElement>,
}

impl AppBar {
    pub fn new(bar: TopBar) -> Self {
        Self { bar, over: Vec::new() }
    }
}

impl ParentElement for AppBar {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.over.extend(children);
    }
}

impl RenderOnce for AppBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut bar = self.bar;
        if desktop::buttons_over(window, cx) {
            bar.drags = true;
            bar.start = tokens(window, cx).length("spacing-traffic-lights");
        }
        div().relative().flex_none().w_full().child(bar).children(self.over)
    }
}

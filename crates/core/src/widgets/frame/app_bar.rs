//! App bar (sokkel-ui `AppBar`): the bar at the top of a screen without a [`crate::Shell`], with the look of the
//! shell's own bar.

use gpui::{AnyElement, App, Window, div, prelude::*};

use crate::{TopBar, desktop, tokens};

/// A [`TopBar`] above a screen of its own, such as a public page. In a window without a title bar, the user drags the
/// window by this bar, and the bar has space for the window's buttons. The children are on top of the bar, such as a
/// [`crate::LoadingBar`] at its bottom edge.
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

//! Slide (sokkel-design `parts/slide`): a kicker, a headline and the app's own content.

use gpui::{AnyElement, App, SharedString, Window, prelude::*};
use sokkel_gpui::{col, tokens};

use super::{Header, slide_frame};
use crate::SlideView;

#[derive(IntoElement, Default)]
pub struct Slide {
    header: Header,
    body: Option<AnyElement>,
}

impl Slide {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.header.kicker = Some(kicker.into());
        self
    }

    pub fn headline(mut self, headline: impl Into<SharedString>) -> Self {
        self.header.headline = Some(headline.into());
        self
    }

    /// Sets the content that fills the slide below its header, in a column with its own height.
    /// Give sizes through [`SlideView::px`] of the stage.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }
}

impl RenderOnce for Slide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        slide_frame(&view, 32.0)
            .children(self.header.draw(&view, &t, cx))
            .children(
                self.body
                    .map(|body| col().relative().flex_1().min_h_0().w_full().child(body)),
            )
    }
}

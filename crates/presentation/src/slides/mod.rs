//! The slide layouts. Each reads the stage that contains it (`SlideView::of`), and has its layout
//! at the stage's own size.

mod comparison;
mod free;
mod picture;
mod quote;
mod statement;
mod steps;
mod title;

pub use comparison::ComparisonSlide;
pub use free::Slide;
pub use picture::{PictureFit, PictureSlide};
pub use quote::QuoteSlide;
pub use statement::StatementSlide;
pub use steps::{StepState, StepsLater, StepsSlide, step_states};
pub use title::TitleSlide;

use gpui::{App, Div, Role, SharedString, prelude::*};
use sokkel_gpui::{Kicker, TextRole, Tokens, Weight, col};

use crate::SlideView;
use crate::lines::Lines;
use crate::stage::{SLIDE_PADDING, SLIDE_WIDTH};

/// The width a slide's lines have, on the canvas.
pub(crate) const ROOM: f32 = SLIDE_WIDTH - 2.0 * SLIDE_PADDING;

/// A slide's own box: all of the stage, clear at its edges.
fn slide_frame(view: &SlideView, gap: f32) -> Div {
    col().size_full().p(view.px(SLIDE_PADDING)).gap(view.px(gap))
}

/// A line of the slide's, read as a heading of `level`.
fn heading(
    view: &SlideView,
    lines: Lines,
    words: &SharedString,
    level: usize,
    t: &Tokens,
    cx: &App,
) -> impl IntoElement + use<> {
    let line = lines.draw(words, ROOM, view.scale, t, cx);
    view.read("headline", Role::Heading, words, line).aria_level(level)
}

/// The kicker and the headline at a slide's top.
#[derive(Default)]
struct Header {
    kicker: Option<SharedString>,
    headline: Option<SharedString>,
}

impl Header {
    fn draw(self, view: &SlideView, t: &Tokens, cx: &App) -> Option<Div> {
        if self.kicker.is_none() && self.headline.is_none() {
            return None;
        }
        let ink = t.paint("slide.base.rest.headline").ink;
        let large = Lines::new(t, TextRole::Display, Weight::Bold, ink).balance();
        let header = col()
            .flex_none()
            .gap(view.px(8.0))
            .children(self.kicker.map(|kicker| Kicker::new(kicker).scale(view.scale)))
            .children(self.headline.map(|headline| heading(view, large, &headline, 2, t, cx)));
        Some(header)
    }
}

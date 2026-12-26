//! Quote slide (sokkel-design `parts/quote-slide`): a quotation and its speaker.

use gpui::{App, Role, SharedString, Window, div, prelude::*};
use sokkel_gpui::{Kicker, TextRole, Weight, tokens};

use super::{ROOM, slide_frame};
use crate::SlideView;
use crate::lines::Lines;

#[derive(IntoElement)]
pub struct QuoteSlide {
    quote: SharedString,
    name: Option<SharedString>,
    role: Option<SharedString>,
    kicker: Option<SharedString>,
}

impl QuoteSlide {
    /// A quotation, without quotation marks. The slide draws its own marks.
    pub fn new(quote: impl Into<SharedString>) -> Self {
        Self {
            quote: quote.into(),
            name: None,
            role: None,
            kicker: None,
        }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the role of the speaker, or the place of the quotation.
    pub fn role(mut self, role: impl Into<SharedString>) -> Self {
        self.role = Some(role.into());
        self
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.kicker = Some(kicker.into());
        self
    }
}

impl RenderOnce for QuoteSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        let ink = |piece: &str| t.paint(&format!("quote-slide.base.rest.{piece}")).ink;
        let large = Lines::new(&t, TextRole::Display, Weight::Bold, ink("mark")).times(2.5, 1.0);
        let quote = Lines::new(&t, TextRole::Display, Weight::Semibold, ink("quote")).balance();
        let name = Lines::new(&t, TextRole::Page, Weight::Bold, ink("quote"));
        let role = Lines::new(&t, TextRole::Base, Weight::Regular, ink("credit"));
        // the mark's glyph stands in the upper half of its line, which the words sit up under
        let mark = div()
            .flex_none()
            .h(view.px(large.spec().size / 2.0))
            .mb(view.px(-16.0))
            .child(large.draw(&"\u{201c}".into(), ROOM, view.scale, &t, cx));
        let words = quote.draw(&self.quote, ROOM * 5.0 / 6.0, view.scale, &t, cx);
        let dropped = f32::from(name.spec().baseline() - role.spec().baseline());
        let credited = self.name.is_some() || self.role.is_some();
        let named = self.name.is_some();
        let credit = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_x(view.px(12.0))
            .gap_y(view.px(4.0))
            .children(self.name.map(|who| {
                let line = name.draw(&who, ROOM, view.scale, &t, cx);
                view.read("name", Role::Label, &who, line)
            }))
            .children(self.role.map(|what| {
                let line = role.draw(&what, ROOM, view.scale, &t, cx);
                let line = line.when(named, |line| line.mt(view.px(dropped)));
                view.read("role", Role::Label, &what, line)
            }));
        slide_frame(&view, 20.0)
            .id("quote")
            .role(Role::Figure)
            .justify_center()
            .children(self.kicker.map(|kicker| Kicker::new(kicker).scale(view.scale)))
            .child(mark)
            .child(view.read("words", Role::Blockquote, &self.quote, words))
            .when(credited, |slide| slide.child(credit))
    }
}

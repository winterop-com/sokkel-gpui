//! Title slide (sokkel-design `parts/title-slide`): the first slide of a talk or a section.

use gpui::{App, Role, SharedString, Window, prelude::*};
use sokkel_gpui::{Kicker, TextRole, Weight, tokens};

use super::{ROOM, heading, slide_frame};
use crate::SlideView;
use crate::lines::Lines;

#[derive(IntoElement)]
pub struct TitleSlide {
    headline: SharedString,
    kicker: Option<SharedString>,
    subtitle: Option<SharedString>,
}

impl TitleSlide {
    pub fn new(headline: impl Into<SharedString>) -> Self {
        Self {
            headline: headline.into(),
            kicker: None,
            subtitle: None,
        }
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.kicker = Some(kicker.into());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
}

impl RenderOnce for TitleSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        let ink = |piece: &str| t.paint(&format!("title-slide.base.rest.{piece}")).ink;
        let title = Lines::new(&t, TextRole::Display, Weight::Bold, ink("headline"))
            .times(1.5, 1.25)
            .balance();
        let under = Lines::new(&t, TextRole::Page, Weight::Regular, ink("subtitle"));
        slide_frame(&view, 16.0)
            .justify_center()
            .children(self.kicker.map(|kicker| Kicker::new(kicker).scale(view.scale)))
            .child(heading(&view, title, &self.headline, 2, &t, cx))
            .children(self.subtitle.map(|words| {
                let line = under.draw(&words, ROOM * 0.8, view.scale, &t, cx);
                view.read("subtitle", Role::Label, &words, line)
            }))
    }
}

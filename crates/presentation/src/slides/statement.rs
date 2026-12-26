//! Statement slide (sokkel-design `parts/statement-slide`): one large statement, or a large number.

use gpui::{App, Role, SharedString, Window, prelude::*};
use sokkel_gpui::{Kicker, TextRole, Weight, tokens};

use super::{ROOM, slide_frame};
use crate::SlideView;
use crate::lines::Lines;

#[derive(IntoElement)]
pub struct StatementSlide {
    statement: SharedString,
    figure: Option<SharedString>,
    kicker: Option<SharedString>,
    detail: Option<SharedString>,
}

impl StatementSlide {
    pub fn new(statement: impl Into<SharedString>) -> Self {
        Self {
            statement: statement.into(),
            figure: None,
            kicker: None,
            detail: None,
        }
    }

    /// Sets a large number, such as 99.8%. The statement then tells what it counts.
    pub fn figure(mut self, figure: impl Into<SharedString>) -> Self {
        self.figure = Some(figure.into());
        self
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.kicker = Some(kicker.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl RenderOnce for StatementSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        let ink = |piece: &str| t.paint(&format!("statement-slide.base.rest.{piece}")).ink;
        let line = |id, words: SharedString, lines: Lines, width: f32| {
            let drawn = lines.center().draw(&words, width, view.scale, &t, cx);
            view.read(id, Role::Label, &words, drawn)
        };
        let (role, weight) = match self.figure {
            Some(_) => (TextRole::Stat, Weight::Semibold),
            None => (TextRole::Display, Weight::Bold),
        };
        let statement = Lines::new(&t, role, weight, ink("statement")).balance();
        let number = Lines::new(&t, TextRole::Display, Weight::Bold, ink("figure"))
            .times(2.5, 1.0)
            .tabular();
        let detail = Lines::new(&t, TextRole::Page, Weight::Regular, ink("detail"));
        slide_frame(&view, 16.0)
            .items_center()
            .justify_center()
            .children(self.kicker.map(|kicker| Kicker::new(kicker).scale(view.scale)))
            .children(self.figure.map(|words| line("figure", words, number, ROOM)))
            .child(line("statement", self.statement, statement, ROOM * 0.8))
            .children(self.detail.map(|words| line("detail", words, detail, ROOM * 0.75)))
    }
}

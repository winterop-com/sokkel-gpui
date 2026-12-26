//! Comparison slide (sokkel-design `parts/comparison-slide`): the states before and after a change,
//! side by side.

use gpui::{App, Hsla, Role, SharedString, Window, div, prelude::*};
use sokkel_gpui::{PaintExt, TextRole, Weight, col, icons, row, tokens, word};

use super::{Header, ROOM, slide_frame};
use crate::SlideView;
use crate::lines::Lines;
use sokkel_gpui::eased;

const ARROW: f32 = 48.0;
const GAP: f32 = 24.0;
const PAD: f32 = 32.0;
const BAR: f32 = 4.0;
/// A side's width: what the arrow and its gaps leave, halved.
const SIDE: f32 = (ROOM - ARROW - 2.0 * GAP) / 2.0;

#[derive(IntoElement)]
pub struct ComparisonSlide {
    before: SharedString,
    after: SharedString,
    header: Header,
    revealed: Option<bool>,
}

impl ComparisonSlide {
    pub fn new(before: impl Into<SharedString>, after: impl Into<SharedString>) -> Self {
        Self {
            before: before.into(),
            after: after.into(),
            header: Header::default(),
            revealed: None,
        }
    }

    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.header.kicker = Some(kicker.into());
        self
    }

    pub fn headline(mut self, headline: impl Into<SharedString>) -> Self {
        self.header.headline = Some(headline.into());
        self
    }

    /// Whether the side after the change shows. It replaces the second step of the deck slide.
    pub fn revealed(mut self, revealed: bool) -> Self {
        self.revealed = Some(revealed);
        self
    }
}

impl RenderOnce for ComparisonSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        let shown = self.revealed.unwrap_or_else(|| view.second_step_shown());
        let amount = eased("after", f32::from(u8::from(shown)), window, cx);
        let paint = |piece: &str| t.paint(&format!("comparison-slide.base.rest.{piece}"));
        let (panel, accent) = (paint("panel"), paint("arrow").ink);
        let radius = t.radius("surface") * view.scale;
        let side = |id: &'static str, label: SharedString, ink: Option<Hsla>, words: SharedString, bar: f32| {
            let width = SIDE - 2.0 * PAD - bar;
            let named = Lines::new(&t, TextRole::Base, Weight::Semibold, ink).capitals(&t);
            let said = Lines::new(&t, TextRole::Stat, Weight::Semibold, panel.ink).balance();
            let read = format!("{label}: {words}").into();
            let el = col()
                .relative()
                .flex_none()
                .w(view.px(SIDE))
                .p(view.px(PAD))
                .pl(view.px(PAD + bar))
                .gap(view.px(16.0))
                .rounded(radius)
                .paint(panel)
                .child(named.draw(&label, width, view.scale, &t, cx))
                .child(said.draw(&words, width, view.scale, &t, cx));
            (id, read, el)
        };
        let (id, read, before) = side(
            "before",
            word(cx, "comparisonSlide.before"),
            Some(t.color("terminal-muted")),
            self.before,
            0.0,
        );
        let before = view.read(id, Role::Section, &read, before);
        let (id, read, after) = side("after", word(cx, "comparisonSlide.after"), accent, self.after, BAR);
        // the panel's own shape in the accent, all but its start edge cut away
        let edge = div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(view.px(BAR))
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(view.px(SIDE))
                    .rounded(radius)
                    .when_some(paint("bar").mark, |bar, mark| bar.bg(mark)),
            );
        let after = after.opacity(amount).child(edge);
        let after = if shown {
            view.read(id, Role::Section, &read, after).into_any_element()
        } else {
            after.into_any_element()
        };
        let sides = row()
            .my_auto()
            .flex_none()
            .items_stretch()
            .gap(view.px(GAP))
            .child(before)
            .child(
                row()
                    .flex_none()
                    .opacity(amount)
                    .child(icons::ARROW_RIGHT.size(view.px(ARROW)).ink(accent)),
            )
            .child(after);
        slide_frame(&view, 32.0)
            .children(self.header.draw(&view, &t, cx))
            .child(col().flex_1().min_h_0().child(sides))
    }
}

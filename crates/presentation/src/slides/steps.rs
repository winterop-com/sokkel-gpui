//! Steps slide (sokkel-design `parts/steps-slide`): numbered steps that show one by one.

use gpui::{App, Role, SharedString, Window, accesskit::AriaCurrent, div, prelude::*};
use sokkel_gpui::{PaintExt, TextRole, Weight, col, noted, row, tokens};

use super::{Header, ROOM, slide_frame};
use crate::SlideView;
use crate::lines::Lines;
use crate::motion::mixed;
use sokkel_gpui::eased;

/// How the slide draws the steps after the current one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepsLater {
    #[default]
    Dimmed,
    /// Hides the steps in their places, so the list does not move when they appear.
    Hidden,
}

/// The state of a step relative to the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Current,
    Later,
}

/// The state of each of `count` steps while the step at `current` is the current one. Without a
/// current step, every step is done.
pub fn step_states(count: usize, current: Option<usize>) -> Vec<StepState> {
    (0..count)
        .map(|index| match current {
            Some(current) if index == current => StepState::Current,
            Some(current) if index > current => StepState::Later,
            _ => StepState::Done,
        })
        .collect()
}

/// More steps than this are drawn a size down, so that seven still fit.
const ROOMY: usize = 4;

#[derive(IntoElement)]
pub struct StepsSlide {
    items: Vec<SharedString>,
    header: Header,
    step: Option<usize>,
    later: StepsLater,
}

impl StepsSlide {
    pub fn new(items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            items: items.into_iter().map(Into::into).collect(),
            header: Header::default(),
            step: None,
            later: StepsLater::default(),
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

    /// The current step, counted from 0, in place of the step of the deck.
    pub fn step(mut self, step: usize) -> Self {
        self.step = Some(step);
        self
    }

    pub fn later(mut self, later: StepsLater) -> Self {
        self.later = later;
        self
    }
}

impl RenderOnce for StepsSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let view = SlideView::of(cx);
        let count = self.items.len();
        let states = step_states(count, self.step.or(view.step));
        let (tile, number, gap, between, text) = if count <= ROOMY {
            (56.0, TextRole::Page, 24.0, 16.0, TextRole::Stat)
        } else {
            (44.0, TextRole::Base, 20.0, 12.0, TextRole::Page)
        };
        let resting = t.paint("steps-slide.base.rest.tile");
        let telling = t.paint("steps-slide.base.current.tile");
        let words = Lines::new(&t, text, Weight::Semibold, t.paint("steps-slide.base.rest.text").ink);
        let lit_from = |a: Option<gpui::Hsla>, b: Option<gpui::Hsla>, lit: f32| Some(mixed(a?, b?, lit));
        let radius = t.radius("surface") * view.scale;
        let mut rows = Vec::with_capacity(count);
        for (index, (item, state)) in self.items.into_iter().zip(states).enumerate() {
            let hidden = self.later == StepsLater::Hidden;
            let least = if hidden { 0.0 } else { 0.4 };
            let shown = if state == StepState::Later { least } else { 1.0 };
            let shown = eased(("shown", index), shown, window, cx);
            let lit = f32::from(u8::from(state == StepState::Current));
            let lit = eased(("lit", index), lit, window, cx);
            let numbered = Lines::new(&t, number, Weight::Bold, lit_from(resting.ink, telling.ink, lit)).tabular();
            let square = row()
                .square(view.px(tile))
                .justify_center()
                .rounded(radius)
                .when_some(lit_from(resting.ground, telling.ground, lit), |el, ground| {
                    el.bg(ground)
                })
                .child(numbered.draw(&(index + 1).to_string().into(), tile, view.scale, &t, cx));
            let line = row()
                .flex_none()
                .gap(view.px(gap))
                .opacity(shown)
                .child(square)
                .child(words.draw(&item, ROOM - tile - gap, view.scale, &t, cx))
                .id(("step", index));
            let silent = view.preview || (hidden && state == StepState::Later);
            let line = line.when(!silent, |line| {
                line.role(Role::ListItem)
                    .aria_label(item)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
            });
            rows.push(noted(line, move |node| {
                if state == StepState::Current {
                    node.set_aria_current(AriaCurrent::Step);
                }
            }));
        }
        // in the middle of the room under the header; one too tall for it starts at its top
        let list = div()
            .id("steps")
            .role(Role::List)
            .my_auto()
            .flex_none()
            .flex()
            .flex_col()
            .gap(view.px(between))
            .children(rows);
        slide_frame(&view, 32.0)
            .children(self.header.draw(&view, &t, cx))
            .child(col().flex_1().min_h_0().child(list))
    }
}

#[cfg(test)]
mod tests {
    use super::{StepState::*, step_states};

    #[test]
    fn steps_are_done_current_or_later() {
        assert_eq!(step_states(4, Some(1)), [Done, Current, Later, Later]);
        assert_eq!(step_states(3, None), [Done, Done, Done]);
    }
}

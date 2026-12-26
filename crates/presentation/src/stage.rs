//! The stage of a slide: a dark 16:9 box. The slide has its layout at one size, and the stage draws
//! it at the size of the box.

use gpui::{
    AnyElement, App, Div, ElementId, Pixels, Role, SharedString, Stateful, Window, container_query, div, prelude::*, px,
};
use sokkel_gpui::{PaintExt, in_the_dark, innermost, tokens, within};

/// The width of the canvas of a slide. Every size of a slide is a length on this canvas.
pub const SLIDE_WIDTH: f32 = 1024.0;
pub const SLIDE_HEIGHT: f32 = 576.0;
/// The space that a slide keeps clear at its edges, as in a broadcast.
pub const SLIDE_PADDING: f32 = 48.0;

/// The step of a slide and the size at which it is drawn. gpui has no scale for elements, so a
/// slide multiplies its lengths by `scale` itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlideView {
    pub scale: f32,
    /// The current step of the slide, counted from 0. Outside a deck, it is `None`, and all content
    /// shows.
    pub step: Option<usize>,
    pub steps: usize,
    /// The space that the stage keeps at its bottom for captions, on the canvas. A lower third
    /// stays above it.
    pub held: f32,
    /// The corner of the stage, for content that fills it to its edges.
    pub corner: Pixels,
    /// Whether this is a small preview of another slide, which a screen reader ignores.
    pub preview: bool,
}

impl Default for SlideView {
    fn default() -> Self {
        Self {
            scale: 1.0,
            step: None,
            steps: 1,
            held: 0.0,
            corner: px(0.0),
            preview: false,
        }
    }
}

impl SlideView {
    /// The view of the stage around the content that is drawn now. Without a stage, it is the
    /// slide's own size.
    pub fn of(cx: &App) -> Self {
        innermost(cx).unwrap_or_default()
    }

    /// The drawn size of a length on the canvas.
    pub fn px(&self, length: f32) -> Pixels {
        px(length * self.scale)
    }

    /// Whether the content for the second step of a slide with two steps shows.
    pub fn second_step_shown(&self) -> bool {
        self.step.is_none_or(|step| self.steps < 2 || step >= 1)
    }

    /// `el` read as `role`, saying `words`; a preview says nothing.
    pub(crate) fn read(&self, id: &'static str, role: Role, words: &SharedString, el: Div) -> Stateful<Div> {
        let el = el.id(id);
        if self.preview {
            return el;
        }
        el.role(role).aria_label(words.clone())
    }
}

/// How much smaller or larger than itself a slide is drawn to fit `width` by `height`.
fn fit(width: f32, height: f32) -> f32 {
    (width / SLIDE_WIDTH).min(height / SLIDE_HEIGHT).max(0.0)
}

type Draw = Box<dyn FnOnce(&SlideView, &mut Window, &mut App) -> AnyElement>;

/// One slide on its own stage. The stage is 16:9 at its width, or fills its box with the slide in
/// the center.
#[derive(IntoElement)]
pub struct Stage {
    id: ElementId,
    draw: Draw,
    fills: bool,
    square: bool,
    view: SlideView,
}

impl Stage {
    /// A stage for a slide. `draw` returns the slide: one of the layouts, or any content that uses
    /// the scale of the view.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        draw: impl FnOnce(&SlideView, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            draw: Box::new(|view, window, cx| draw(view, window, cx).into_any_element()),
            fills: false,
            square: false,
            view: SlideView::default(),
        }
    }

    /// Sets the current step, counted from 0, and the number of steps.
    pub fn step(mut self, step: usize, steps: usize) -> Self {
        (self.view.step, self.view.steps) = (Some(step), steps.max(1));
        self
    }

    /// Makes the stage as tall as its box, in place of 16:9.
    pub fn fill(mut self) -> Self {
        self.fills = true;
        self
    }

    /// Removes the round corners, as for a full screen.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Sets the space that the stage keeps at its bottom, on the canvas.
    pub fn held(mut self, held: f32) -> Self {
        self.view.held = held;
        self
    }

    pub fn preview(mut self) -> Self {
        self.view.preview = true;
        self
    }
}

impl RenderOnce for Stage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let radius = if self.square {
            px(0.0)
        } else {
            tokens(window, cx).radius("surface")
        };
        let (mut view, draw) = (self.view, self.draw);
        let stage = container_query(move |room, window, cx| {
            let t = tokens(window, cx);
            view.scale = fit(room.width.into(), room.height.into());
            let (width, height) = (view.px(SLIDE_WIDTH), view.px(SLIDE_HEIGHT));
            // a slide with bars beside it does not reach the corners
            let bars = room.width - width > px(1.0) || room.height - height > px(1.0);
            view.corner = if bars { px(0.0) } else { radius };
            let slide = draw(&view, window, cx);
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(radius)
                .paint(t.paint("deck.base.rest.stage"))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(width)
                        .h(height)
                        .overflow_hidden()
                        .child(within(view, slide)),
                )
        });
        div()
            .id(self.id)
            .w_full()
            .map(|b| {
                if self.fills {
                    b.h_full()
                } else {
                    b.aspect_ratio(SLIDE_WIDTH / SLIDE_HEIGHT)
                }
            })
            .child(in_the_dark(stage, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_fits_the_smaller_of_its_two_shares() {
        assert_eq!(fit(512.0, 400.0), 0.5);
        assert_eq!(fit(2000.0, 288.0), 0.5);
        assert_eq!(fit(-4.0, 10.0), 0.0);
    }

    #[test]
    fn the_second_step_is_held_back_in_a_deck_only() {
        let alone = SlideView::default();
        assert!(alone.second_step_shown());
        let first = SlideView {
            step: Some(0),
            steps: 2,
            ..alone
        };
        assert!(!first.second_step_shown());
        assert!(SlideView { step: Some(1), ..first }.second_step_shown());
        assert!(SlideView { steps: 1, ..first }.second_step_shown());
    }
}

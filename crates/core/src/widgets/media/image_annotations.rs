//! Image annotations (sokkel-ui `ImageAnnotations`): a picture with boxes on top of it, such as the things that a
//! detector found in it.

use std::rc::Rc;

use gpui::{
    App, Context, ElementId, ImageSource, Pixels, Point, Role, SharedString, Size, Subscription, Window, div, point,
    prelude::*, px, relative,
};

use crate::numbers::percent;
use crate::parts::wide_picture;
use crate::widgets::values::{Change, DragPhase, drag_area};
use crate::{TextExt, TextRole, Tokens, Weight, noted, probe, tokens, word};

/// A rectangle on a picture, as shares of the picture's size from its top left corner. Each share is from 0 to 1, so
/// the rectangle is correct at any size of the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl ImageRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle two corners span, whichever way the drag between them ran.
    fn between(from: Point<f32>, to: Point<f32>) -> Self {
        Self {
            x: from.x.min(to.x),
            y: from.y.min(to.y),
            w: (to.x - from.x).abs(),
            h: (to.y - from.y).abs(),
        }
    }

    /// Whether it can be seen on a picture drawn this large.
    fn seen(&self, room: Size<Pixels>) -> bool {
        room.width * self.w >= px(LEAST) && room.height * self.h >= px(LEAST)
    }
}

/// A box on a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageBox {
    id: SharedString,
    rect: ImageRect,
    label: Option<SharedString>,
    confidence: Option<f32>,
}

impl ImageBox {
    pub fn new(id: impl Into<SharedString>, rect: ImageRect) -> Self {
        Self {
            id: id.into(),
            rect,
            label: None,
            confidence: None,
        }
    }

    /// The name of the thing in the box, shown on its tag.
    pub fn label(mut self, label: impl Into<Option<SharedString>>) -> Self {
        self.label = label.into();
        self
    }

    /// The confidence of the detector, from 0 to 1, shown on the tag after the label.
    pub fn confidence(mut self, share: impl Into<Option<f32>>) -> Self {
        self.confidence = share.into();
        self
    }

    /// What its tag says, `at` its place among the boxes where they are numbered.
    fn tag(&self, at: Option<usize>, cx: &App) -> SharedString {
        let number = at.map(|at| (at + 1).to_string());
        let label = self.label.as_ref().map(ToString::to_string);
        let sure = self.confidence.map(|share| percent(f64::from(share), cx));
        let parts: Vec<String> = [number, label, sure]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        parts.join(" ").into()
    }
}

/// A box that starts this near the picture's top has its tag inside it.
const TOP: f32 = 0.08;
/// The least a drawn box is each way; a press or a smaller drag draws nothing.
const LEAST: f32 = 6.0;

/// A picture as wide as its container, with a box around each thing in it. The tag of a box shows its number, its label
/// and the confidence of the detector. With [`ImageAnnotations::on_draw`], a drag on the picture draws a new box, and
/// Escape drops it.
#[derive(IntoElement)]
pub struct ImageAnnotations {
    id: ElementId,
    source: ImageSource,
    name: SharedString,
    boxes: Vec<ImageBox>,
    numbered: bool,
    active: Option<SharedString>,
    hear_active: Option<Change<Option<SharedString>>>,
    draw: Option<Change<ImageRect>>,
}

impl ImageAnnotations {
    pub fn new(
        id: impl Into<ElementId>,
        source: impl Into<ImageSource>,
        name: impl Into<SharedString>,
        boxes: impl IntoIterator<Item = ImageBox>,
    ) -> Self {
        Self {
            id: id.into(),
            source: source.into(),
            name: name.into(),
            boxes: boxes.into_iter().collect(),
            numbered: false,
            active: None,
            hear_active: None,
            draw: None,
        }
    }

    /// Starts each tag with the position of its box among them, counted from 1.
    pub fn numbered(mut self) -> Self {
        self.numbered = true;
        self
    }

    /// The box with a tint, while the others are faint. Use it while the pointer is on the row for the box, in a list
    /// beside the picture.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    /// Called with the box below the pointer, and with `None` when the pointer leaves.
    pub fn on_active(mut self, hear: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.hear_active = Some(Rc::new(hear));
        self
    }

    /// Lets the user draw boxes. Called with the rectangle of each new box, and the app must add and name it.
    pub fn on_draw(mut self, draw: impl Fn(&ImageRect, &mut Window, &mut App) + 'static) -> Self {
        self.draw = Some(Rc::new(draw));
        self
    }
}

/// The boxes alone, laid over a picture that is `relative()`.
#[derive(IntoElement)]
pub(super) struct ImageBoxes {
    boxes: Vec<ImageBox>,
    numbered: bool,
    active: Option<SharedString>,
    hear_active: Option<Change<Option<SharedString>>>,
}

impl ImageBoxes {
    pub fn new(boxes: Vec<ImageBox>, numbered: bool) -> Self {
        Self {
            boxes,
            numbered,
            active: None,
            hear_active: None,
        }
    }

    fn boxed(&self, at: usize, one: &ImageBox, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
        let tag = one.tag(self.numbered.then_some(at), cx);
        let active = self.active.as_ref() == Some(&one.id);
        let aside = self.active.is_some() && !active;
        let hear = self.hear_active.clone();
        let id = one.id.clone();
        placed(one.rect)
            .id(one.id.clone())
            .rounded(t.radius("mini"))
            .border_2()
            .border_color(t.color("primary"))
            .when(active, |el| el.bg(t.color_at("primary", 0.2)))
            .when(aside, |el| el.opacity(0.4))
            .when_some(hear, |el, hear| {
                el.on_hover(move |over, window, cx| hear(&over.then(|| id.clone()), window, cx))
            })
            .when(!tag.is_empty(), |el| {
                let line = px(16.0);
                el.child(
                    div()
                        .absolute()
                        .left(px(-2.0))
                        .top(if one.rect.y < TOP { px(0.0) } else { -line - px(2.0) })
                        .h(line)
                        .px(px(4.0))
                        .rounded(t.radius("mini"))
                        .bg(t.color("primary"))
                        .text_color(t.color("primary-foreground"))
                        .text_role(t, TextRole::TwoXs)
                        .line_height(line)
                        .weight(t, Weight::Medium)
                        .tabular()
                        .whitespace_nowrap()
                        .child(tag),
                )
            })
    }
}

impl RenderOnce for ImageBoxes {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let boxes = self.boxes.iter().enumerate();
        let boxes: Vec<_> = boxes
            .map(|(at, one)| self.boxed(at, one, &t, cx).into_any_element())
            .collect();
        div().absolute().inset_0().children(boxes)
    }
}

fn placed(rect: ImageRect) -> gpui::Div {
    let held = |share: f32| if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
    div()
        .absolute()
        .left(relative(held(rect.x)))
        .top(relative(held(rect.y)))
        .w(relative(held(rect.w)))
        .h(relative(held(rect.h)))
}

/// What a drag over a picture draws: its two corners in shares of the picture, and what hears Escape.
#[derive(Default)]
struct Draft {
    corners: Option<(Point<f32>, Point<f32>)>,
    _escape: Option<Subscription>,
}

impl Draft {
    fn start(&mut self, at: Point<f32>, cx: &mut Context<Self>) {
        self.corners = Some((at, at));
        let this = cx.weak_entity();
        self._escape = Some(cx.intercept_keystrokes(move |event, _, cx| {
            if event.keystroke.key != "escape" {
                return;
            }
            let dropped = this.update(cx, |draft, cx| draft.end(cx));
            if dropped.ok().flatten().is_some() {
                // a dialog or a panel around it stays open
                cx.stop_propagation();
            }
        }));
        cx.notify();
    }

    fn follow(&mut self, at: Point<f32>, cx: &mut Context<Self>) {
        if let Some((_, to)) = &mut self.corners {
            *to = at;
            cx.notify();
        }
    }

    fn end(&mut self, cx: &mut Context<Self>) -> Option<ImageRect> {
        cx.notify();
        self._escape = None;
        let (from, to) = self.corners.take()?;
        Some(ImageRect::between(from, to))
    }
}

impl RenderOnce for ImageAnnotations {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let radius = t.length("radius-md");
        let boxes = ImageBoxes {
            boxes: self.boxes,
            numbered: self.numbered,
            active: self.active,
            hear_active: self.hear_active,
        };
        let pen = self.draw.map(|draw| {
            let id = ElementId::from((self.id.clone(), "draft"));
            let draft = window.use_keyed_state(id, cx, |_, _| Draft::default());
            let drawn = draft.read(cx).corners;
            let area = drag_area((self.id.clone(), "pen"), window, cx, move |drag, window, cx| {
                let (x, y) = drag.share();
                let at = point(x, y);
                match drag.phase {
                    DragPhase::Start => {
                        // the page's words are not selected as a box is drawn
                        window.prevent_default();
                        draft.update(cx, |draft, cx| draft.start(at, cx));
                    }
                    DragPhase::Move => draft.update(cx, |draft, cx| draft.follow(at, cx)),
                    DragPhase::End => {
                        let room = drag.bounds.size;
                        let rect = draft.update(cx, |draft, cx| draft.end(cx));
                        if let Some(rect) = rect.filter(|rect| rect.seen(room)) {
                            draw(&rect, window, cx);
                        }
                    }
                }
            });
            (area, drawn)
        });
        let hint = pen.is_some().then(|| word(cx, "imageAnnotations.draw"));
        let (area, drawn) = pen.unzip();
        let drawn = drawn.flatten().map(|(from, to)| {
            let primary = t.color("primary");
            placed(ImageRect::between(from, to))
                .rounded(t.radius("mini"))
                .border_2()
                .border_dashed()
                .border_color(primary)
                .bg(t.color_at("primary", 0.1))
        });
        let shown = wide_picture(self.source, radius, window, cx);
        let picture = div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(self.name.clone())
            .relative()
            .w_full()
            .when(hint.is_some(), |el| el.cursor_crosshair())
            .child(probe(self.name))
            .child(shown)
            .child(boxes)
            .children(area)
            .children(drawn);
        noted(picture, move |node| {
            if let Some(hint) = &hint {
                node.set_description(hint.as_ref());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn a_box_spans_its_corners_whichever_way_it_was_drawn() {
        let rect = ImageRect::between(point(0.75, 0.5), point(0.25, 0.75));
        assert_eq!(rect, ImageRect::new(0.25, 0.5, 0.5, 0.25));
        assert!(rect.seen(size(px(400.0), px(250.0))));
        assert!(!rect.seen(size(px(400.0), px(20.0))), "too low to see");
    }
}

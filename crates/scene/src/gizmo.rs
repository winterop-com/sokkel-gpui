//! `axis-gizmo`: the axes of a 3D viewport, turned as its camera.

use std::rc::Rc;

use gpui::{App, ElementId, Hsla, PathBuilder, Rgba, Role, Window, canvas, div, point, prelude::*, px};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{ControlSize, PaintExt, TextExt, TextRole, Weight, col, probe, spoken, tokens, word};

use crate::context::{SceneContext, Tell, tell};
use crate::view::{GizmoEnd, Orientation, SceneView, gizmo_ends, look_orientation};

/// The face's radius in its own units, with a margin of 2 around it, and how far out the ends stand.
const FACE: f32 = 35.0;
const MARGIN: f32 = 2.0;
const REACH: f32 = 26.0;

const AXES: [(&str, &str); 3] = [("axis-x", "X"), ("axis-y", "Y"), ("axis-z", "Z")];

/// The axes X, Y and Z on a round face, turned as the camera. The far ends are faint. A press on an
/// end turns the view to that axis. The name of the view is below the face.
///
/// On top of a [`crate::SceneCanvas`], the gizmo follows the camera of the canvas and turns it. In
/// other places, it controls the view itself, or follows `view`.
#[derive(IntoElement)]
pub struct AxisGizmo {
    id: ElementId,
    view: Option<SceneView>,
    default_view: SceneView,
    orientation: Option<Orientation>,
    hide_label: bool,
    size: ControlSize,
    change: Tell<SceneView>,
}

impl AxisGizmo {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            view: None,
            default_view: SceneView::Persp,
            orientation: None,
            hide_label: false,
            size: ControlSize::Md,
            change: None,
        }
    }

    /// The view with its name below the gizmo, when the app controls it with [`Self::on_change`].
    pub fn view(mut self, view: SceneView) -> Self {
        self.view = Some(view);
        self
    }

    pub fn default_view(mut self, view: SceneView) -> Self {
        self.default_view = view;
        self
    }

    /// The turn of the camera, which turns the axes. The default is that of the canvas, or of the
    /// gizmo's own view.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = Some(orientation);
        self
    }

    /// Hides the name of the view below the face.
    pub fn hide_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// Sets the size. The face is 56 wide when small, and 72 at the other sizes.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SceneView, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for AxisGizmo {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let scene = SceneContext::current(cx);
        let own = window.use_keyed_state((self.id.clone(), "view"), cx, |_, _| self.default_view);
        let shown = self
            .view
            .or(scene.as_ref().map(SceneContext::view))
            .unwrap_or(*own.read(cx));
        let turn = self
            .orientation
            .or(scene.as_ref().map(SceneContext::orientation))
            .unwrap_or_else(|| look_orientation(shown.direction()));
        let held = self.view.is_some();
        let change = self.change;
        let look = move |view: SceneView, window: &mut Window, cx: &mut App| {
            match &scene {
                _ if held => {}
                Some(scene) => scene.set_view(view, window, cx),
                None => own.update(cx, |own, cx| {
                    *own = view;
                    cx.notify();
                }),
            }
            tell(&change, &view, window, cx);
        };

        let width = match self.size {
            ControlSize::Xs | ControlSize::Sm => 56.0,
            ControlSize::Md | ControlSize::Lg => 72.0,
        };
        let unit = width / ((FACE + MARGIN) * 2.0);
        let word_of = |view: SceneView, cx: &App| word(cx, &format!("axisGizmo.{}", view.name()));
        let mut face = div()
            .id("face")
            .role(Role::Group)
            .aria_label(word(cx, "axisGizmo.label"))
            .relative()
            .square(px(width))
            .child(
                div()
                    .absolute()
                    .inset(px((MARGIN - 0.5) * unit))
                    .rounded_full()
                    .border_1()
                    .occlude()
                    .paint(t.paint("axis-gizmo.base.rest.face")),
            );
        for end in gizmo_ends(turn, REACH) {
            let (color, letter) = AXES[end.axis];
            let color = t.color(color);
            let near = end.sign == 1;
            // the edge of an end stands half in it and half around it
            let radius = if near { 8.0 } else { 5.0 } * unit;
            let at = |v: f32| px(width / 2.0 + v * unit - radius);
            let look = look.clone();
            let (press, focus) = pressable(end.view.name(), word_of(end.view, cx), window, cx);
            let outline = t.paint("axis-gizmo.base.focus.end").ring;
            let press = press
                .absolute()
                .left(at(end.x))
                .top(at(end.y))
                .size(px(radius * 2.0))
                .rounded_full()
                .occlude()
                .on_click(move |_, window, cx| look(end.view, window, cx))
                .map(|b| match near {
                    true => b
                        .flex()
                        .items_center()
                        .justify_center()
                        .border(px(unit))
                        .border_color(t.color("popover"))
                        .bg(color)
                        .hover(|b| b.bg(brighter(color)))
                        .text_role(&t, TextRole::TwoXs)
                        .weight(&t, Weight::Semibold)
                        .text_color(t.color("on-fill"))
                        .child(letter),
                    false => {
                        let faint = |state: &str| {
                            let paint = t.paint(&format!("axis-gizmo.base.{state}.opposite"));
                            color.opacity(paint.opacity.unwrap_or(1.0))
                        };
                        let hot = faint("hover");
                        b.bg(faint("rest")).hover(move |b| b.bg(hot))
                    }
                })
                .children(outline.filter(|_| focus.visible).map(|(ink, width)| {
                    let out = if near { width + px(unit) } else { width };
                    div()
                        .absolute()
                        .inset(-out)
                        .rounded_full()
                        .border(width)
                        .border_color(ink)
                }));
            if near {
                face = face.child(axis_line(end, unit, color));
            }
            face = face.child(press);
        }
        let label = t.paint("axis-gizmo.base.rest.label");
        col()
            .id(self.id)
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .child(face)
            .when(!self.hide_label, |b| {
                let name = word_of(shown, cx);
                b.child(
                    div()
                        .relative()
                        .flex_none()
                        .occlude()
                        .px(px(6.0))
                        .border_1()
                        .corner(&t, "mini")
                        .paint(label)
                        .text_role(&t, TextRole::TwoXs)
                        .line_height(px(16.0))
                        .whitespace_nowrap()
                        .child(probe("the view's name"))
                        .child(spoken("view", name.clone()).changes().around(name)),
                )
            })
    }
}

/// The line from the middle toward an end, over what stands farther from the viewer.
fn axis_line(end: GizmoEnd, unit: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let mut line = PathBuilder::stroke(px(2.0 * unit));
            line.move_to(center);
            line.line_to(center + point(px(end.x * 0.72 * unit), px(end.y * 0.72 * unit)));
            if let Ok(line) = line.build() {
                window.paint_path(line, color);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A color a tenth brighter, as the web's `brightness(1.1)`.
fn brighter(color: Hsla) -> Hsla {
    let color = Rgba::from(color);
    let up = |c: f32| (c * 1.1).min(1.0);
    Rgba {
        r: up(color.r),
        g: up(color.g),
        b: up(color.b),
        a: color.a,
    }
    .into()
}

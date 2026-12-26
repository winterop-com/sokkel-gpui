//! Tour (sokkel-design `parts/tour`): shows a page one part at a time. The page is dim except for the part, and a card
//! is beside the part. Mark a part with [`tour_target`], and draw the [`Tour`] at the end of the window's root while it
//! is open.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnimationExt as _, AnyElement, App, Bounds, ElementId, Global, PathBuilder, Pixels, Role, ScrollHandle,
    SharedString, Size, Window, WindowId, canvas, div, point, prelude::*, px,
};

use crate::widgets::dialog::{Close, DialogState, backdrop, closing};
use crate::widgets::surface::bring_into_view;
use crate::widgets::values::Change;
use crate::within::around;
use crate::{
    Align, Button, ControlSize, DialogClose, Focus, Layer, Place, Side, TextExt, TextRole, Tokens, Weight, attach,
    focus, over_window, phrase, popup_surface, prose, row, tokens, word,
};

/// How far the light goes past its target.
const ROOM: Pixels = px(4.0);

/// Where a marked part was drawn, and what scrolls around it, the nearest first.
#[derive(Default)]
struct Mark {
    at: Cell<Bounds<Pixels>>,
    scrolls: RefCell<Vec<ScrollHandle>>,
}

impl Mark {
    /// Scrolls it into view; whether anything moved.
    fn show(&self) -> bool {
        let was = self.at.get();
        for scroll in self.scrolls.borrow().iter() {
            let at = self.at.get();
            self.at.set(at + bring_into_view(scroll, at.dilate(ROOM)));
        }
        self.at.get() != was
    }
}

type Spot = Rc<Mark>;

/// The marked parts drawn now, by name.
#[derive(Default)]
struct Targets(HashMap<(WindowId, SharedString), Spot>);

impl Global for Targets {}

/// Marks its parent box, which must be `relative()`, as a part that a tour can show. When its step comes, each
/// [`crate::scroll_area`] around it scrolls to it, with the shell's own scroll area included.
pub fn tour_target(name: impl Into<SharedString>) -> TourTarget {
    TourTarget {
        name: name.into(),
        scrolls: None,
    }
}

#[derive(IntoElement)]
pub struct TourTarget {
    name: SharedString,
    scrolls: Option<ScrollHandle>,
}

impl TourTarget {
    /// The app's own scroll area around the part.
    pub fn scrolls_in(mut self, scroll: &ScrollHandle) -> Self {
        self.scrolls = Some(scroll.clone());
        self
    }
}

impl RenderOnce for TourTarget {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = (window.window_handle().window_id(), self.name);
        let own = window.use_keyed_state(
            ElementId::from((ElementId::from("tour"), key.1.clone())),
            cx,
            |_, cx| {
                let bounds = Spot::default();
                let (key, held) = (key.clone(), bounds.clone());
                cx.default_global::<Targets>().0.insert(key.clone(), bounds.clone());
                cx.on_release(move |_: &mut Spot, cx| {
                    let targets = &mut cx.default_global::<Targets>().0;
                    // another of its name may have come since
                    if targets.get(&key).is_some_and(|now| Rc::ptr_eq(now, &held)) {
                        targets.remove(&key);
                    }
                })
                .detach();
                bounds
            },
        );
        let mark = own.read(cx).clone();
        mark.scrolls
            .replace(self.scrolls.into_iter().chain(around::<ScrollHandle>(cx)).collect());
        canvas(move |at, _, _| mark.at.set(at), |_, _, _, _| {})
            .absolute()
            .inset_0()
    }
}

#[derive(Clone)]
pub struct TourStep {
    title: SharedString,
    body: SharedString,
    target: Option<SharedString>,
    side: Side,
    interactive: bool,
}

impl TourStep {
    /// A step. If it has no target, its card is in the center of the dim page.
    pub fn new(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            target: None,
            side: Side::Bottom,
            interactive: false,
        }
    }

    /// The part for the step, by its name from [`tour_target`].
    pub fn target(mut self, name: impl Into<SharedString>) -> Self {
        self.target = Some(name.into());
        self
    }

    /// The side of the part for the card. The default is below the part. If there is no space, the card goes to the
    /// opposite side.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// The user can press the part. The other content of the page still accepts no press.
    pub fn interactive(mut self) -> Self {
        self.interactive = true;
        self
    }
}

#[derive(IntoElement)]
pub struct Tour {
    id: ElementId,
    steps: Vec<TourStep>,
    step: Option<usize>,
    default_step: usize,
    change: Option<Change<usize>>,
    close: Close,
}

impl Tour {
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = TourStep>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
            step: None,
            default_step: 0,
            change: None,
            close: Rc::new(|_, _, _| {}),
        }
    }

    /// Called when the tour asks to close: at its end, on a skip, or on Escape. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Rc::new(close);
        self
    }

    /// The current step, counted from 0, when the app controls it. Without it, the tour controls the step itself.
    pub fn step(mut self, step: impl Into<Option<usize>>) -> Self {
        self.step = step.into();
        self
    }

    /// The step at the start.
    pub fn default_step(mut self, step: usize) -> Self {
        self.default_step = step;
        self
    }

    pub fn on_step(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// Where the light was, to move from, and the step it is on.
#[derive(Clone, Copy, Default)]
struct Light {
    step: Option<usize>,
    from: Option<Bounds<Pixels>>,
    at: Option<Bounds<Pixels>>,
}

impl RenderOnce for Tour {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state((self.id.clone(), "tour"), cx, DialogState::new);
        let own = window.use_keyed_state((self.id.clone(), "step"), cx, |_, _| self.default_step);
        let light = window.use_keyed_state((self.id.clone(), "light"), cx, |_, _| Light::default());
        over_window(Layer::Dialog, move |room, window, cx| {
            let last = self.steps.len().saturating_sub(1);
            let at = self.step.unwrap_or(*own.read(cx)).min(last);
            let trap = state.read(cx).focus.clone();
            let Some(step) = self.steps.get(at).cloned() else {
                return div().into_any_element();
            };
            let t = tokens(window, cx);
            let mark = step.target.as_ref().and_then(|name| {
                let key = (window.window_handle().window_id(), name.clone());
                cx.try_global::<Targets>()?.0.get(&key).cloned()
            });
            let was = *light.read(cx);
            if was.step != Some(at) && mark.as_ref().is_some_and(|mark| mark.show()) {
                window.defer(cx, |window, _| window.refresh());
            }
            let target = mark.map(|mark| mark.at.get().dilate(ROOM));
            let from = if was.step == Some(at) { was.from } else { was.at };
            light.update(cx, |light, _| {
                *light = Light {
                    step: Some(at),
                    from,
                    at: target,
                }
            });

            let next = focus((self.id.clone(), "next"), window, cx);
            if was.step != Some(at) {
                let next = next.handle.clone();
                window.defer(cx, move |window, cx| window.focus(&next, cx));
            }
            let held = self.step.is_some();
            let change = self.change;
            let go: Rc<dyn Fn(usize, &mut Window, &mut App)> = Rc::new(move |to, window, cx| {
                if !held {
                    own.update(cx, |step, cx| {
                        *step = to;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(&to, window, cx);
                }
            });
            let interactive = step.interactive;
            let side = step.side;
            let card = card(step, at, last, next, go, &self.close, window, cx);

            let shade = shade(target, from, room, at, interactive, &t);
            let card = match target {
                Some(target) => div()
                    .absolute()
                    .left(target.left() + ROOM)
                    .top(target.top() + ROOM)
                    .w(target.size.width - ROOM * 2.0)
                    .h(target.size.height - ROOM * 2.0)
                    .child(
                        attach(div().size_full())
                            .place(Place::new(side, Align::Center).gap(px(12.0)))
                            .popup(move |_, _, _| card),
                    )
                    .into_any_element(),
                None => card,
            };
            let sheet = div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(shade)
                .child(card);
            backdrop(
                self.id,
                &trap,
                room,
                &t,
                false,
                None,
                Some(closing(&self.close, DialogClose::Escape)),
                sheet.into_any_element(),
            )
            .into_any_element()
        })
    }
}

/// The dim over the page with the target cut out of it, moving there from the step before.
fn shade(
    target: Option<Bounds<Pixels>>,
    from: Option<Bounds<Pixels>>,
    room: Size<Pixels>,
    step: usize,
    interactive: bool,
    t: &Tokens,
) -> AnyElement {
    let scrim = t.color("scrim");
    let Some(target) = target else {
        return div().absolute().inset_0().occlude().bg(scrim).into_any_element();
    };
    let (radius, ring) = (t.radius("control"), t.paint("tour.base.rest.spotlight").ring);
    let from = from.unwrap_or(target);
    let motion = gpui::Animation::new(t.duration("motion-base")).with_easing(gpui::ease_out_quint());
    let light = div()
        .absolute()
        .inset_0()
        .with_animation(("light", step), motion, move |light, share| {
            let between = |a: Pixels, b: Pixels| a + (b - a) * share;
            let hole = Bounds {
                origin: point(between(from.left(), target.left()), between(from.top(), target.top())),
                size: gpui::size(
                    between(from.size.width, target.size.width),
                    between(from.size.height, target.size.height),
                ),
            };
            let light = light.child(
                canvas(
                    |_, _, _| {},
                    move |all, _, window, _| {
                        if let Some(path) = but(all, hole, radius) {
                            window.paint_path(path, scrim);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
            light.when_some(ring, |light, (color, width)| {
                light.child(
                    div()
                        .absolute()
                        .left(hole.left() - width)
                        .top(hole.top() - width)
                        .w(hole.size.width + width * 2.0)
                        .h(hole.size.height + width * 2.0)
                        .rounded(radius + width)
                        .border(width)
                        .border_color(color),
                )
            })
        });
    let blocks = if interactive {
        let block = |left: Pixels, top: Pixels, right: Pixels, bottom: Pixels| {
            div()
                .absolute()
                .left(left)
                .top(top)
                .w((right - left).max(px(0.0)))
                .h((bottom - top).max(px(0.0)))
                .occlude()
        };
        let none = px(0.0);
        vec![
            block(none, none, room.width, target.top()),
            block(none, target.bottom(), room.width, room.height),
            block(none, target.top(), target.left(), target.bottom()),
            block(target.right(), target.top(), room.width, target.bottom()),
        ]
    } else {
        vec![div().absolute().inset_0().occlude()]
    };
    div()
        .absolute()
        .inset_0()
        .children(blocks)
        .child(light)
        .into_any_element()
}

/// `all` but the rounded `hole`.
fn but(all: Bounds<Pixels>, hole: Bounds<Pixels>, radius: Pixels) -> Option<gpui::Path> {
    let radius = radius.min(hole.size.width / 2.0).min(hole.size.height / 2.0);
    let round = point(radius, radius);
    let mut path = PathBuilder::fill();
    path.move_to(all.origin);
    path.line_to(all.top_right());
    path.line_to(all.bottom_right());
    path.line_to(all.bottom_left());
    path.close();
    let (l, t, r, b) = (hole.left(), hole.top(), hole.right(), hole.bottom());
    path.move_to(point(l + radius, t));
    path.line_to(point(r - radius, t));
    path.arc_to(round, px(0.0), false, true, point(r, t + radius));
    path.line_to(point(r, b - radius));
    path.arc_to(round, px(0.0), false, true, point(r - radius, b));
    path.line_to(point(l + radius, b));
    path.arc_to(round, px(0.0), false, true, point(l, b - radius));
    path.line_to(point(l, t + radius));
    path.arc_to(round, px(0.0), false, true, point(l + radius, t));
    path.close();
    path.build().ok()
}

fn card(
    step: TourStep,
    at: usize,
    last: usize,
    next: Focus,
    go: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    close: &Close,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let t = tokens(window, cx);
    let muted = t.color("muted-foreground");
    let progress = phrase(
        cx,
        "tour.progress",
        &[("step", (at + 1).into()), ("steps", (last + 1).into())],
    );
    let drop = t.role(TextRole::Sm).baseline() - t.role(TextRole::Xs).baseline();
    let (skip, done, back) = (
        closing(close, DialogClose::Cancel),
        closing(close, DialogClose::Done),
        go.clone(),
    );
    let done_words = if at == last { "tour.done" } else { "tour.next" };
    popup_surface(&t)
        .id("card")
        .role(Role::Dialog)
        .aria_label(step.title.clone())
        .occlude()
        .w(px(320.0))
        .p(px(10.0))
        .gap(px(12.0))
        .text_role(&t, TextRole::Sm)
        .child(
            row()
                .items_start()
                .justify_between()
                .gap(px(8.0))
                .child(div().min_w_0().weight(&t, Weight::Medium).child(step.title))
                .child(
                    div()
                        .flex_none()
                        .mt(drop)
                        .text_role(&t, TextRole::Xs)
                        .tabular()
                        .text_color(muted)
                        .child(progress),
                ),
        )
        .child(div().text_color(muted).child(prose(step.body)))
        .child(
            row()
                .gap(px(8.0))
                .child(
                    Button::new("skip", word(cx, "tour.skip"))
                        .ghost()
                        .size(ControlSize::Sm)
                        .on_click(move |_, window, cx| skip(window, cx)),
                )
                .child(div().flex_1())
                .when(at > 0, |r| {
                    r.child(
                        Button::new("back", word(cx, "tour.back"))
                            .outline()
                            .size(ControlSize::Sm)
                            .on_click(move |_, window, cx| back(at - 1, window, cx)),
                    )
                })
                .child(
                    Button::new("next", word(cx, done_words))
                        .size(ControlSize::Sm)
                        .focus(next.handle)
                        .on_click(move |_, window, cx| {
                            if at == last {
                                done(window, cx)
                            } else {
                                go(at + 1, window, cx)
                            }
                        }),
                ),
        )
        .into_any_element()
}

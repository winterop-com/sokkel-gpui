//! The drag of an event. This file follows a press on a grid until the release. It also has the control of an event,
//! with its drag, its keys and the handle at its end. The copy that follows the pointer is also here.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Role, ScrollHandle, SharedString, Window, canvas, div, prelude::*, px,
};

use super::change::{KeyView, key_change};
use super::opening::{Opening, Shown};
use super::{CalendarChange, CalendarSlot};
use crate::dates::{clock_time, on_clock};
use crate::widgets::data::press;
use crate::widgets::surface::Glide;
use crate::{
    Arg, CalendarEvent, Layer, PaintExt, Tokens, Zone, focus, focus_outline, over_window, phrase, ring, tokens, word,
};

/// How far a press goes before it is a drag.
const SLACK: f64 = 4.0;

pub(super) type OnChange = Rc<dyn Fn(&CalendarChange, &mut Window, &mut App)>;
pub(super) type OnCreate = Rc<dyn Fn(&CalendarSlot, &mut Window, &mut App)>;
pub(super) type May = Rc<dyn Fn(&CalendarEvent) -> bool>;

/// An event picked up: where its control stood, and where in it the pointer took it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Taken {
    pub bounds: Bounds<Pixels>,
    pub at: Point<Pixels>,
    /// By its end, not as a whole.
    pub end: bool,
}

pub(super) struct Press<A> {
    pub act: A,
    from: Point<Pixels>,
    pub at: Point<Pixels>,
    /// It has gone far enough to be a drag.
    pub moved: bool,
}

/// The press a grid follows, and what it last said.
pub(super) struct Hold<A> {
    press: Option<Press<A>>,
    /// The click that ends a drag, or comes after one was put back, is no press.
    spent: bool,
    glide: Glide,
    said: SharedString,
    times: usize,
}

impl<A> Default for Hold<A> {
    fn default() -> Self {
        Self {
            press: None,
            spent: false,
            glide: Glide::default(),
            said: SharedString::default(),
            times: 0,
        }
    }
}

impl<A: Clone + 'static> Hold<A> {
    pub fn take(&mut self, act: A, at: Point<Pixels>) {
        self.press = Some(Press {
            act,
            from: at,
            at,
            moved: false,
        });
    }

    /// What is being dragged.
    pub fn dragged(&self) -> Option<&Press<A>> {
        self.press.as_ref().filter(|press| press.moved)
    }

    pub fn spent(&self) -> bool {
        self.spent
    }

    /// The last change, for a screen reader.
    pub fn voice(&self) -> impl IntoElement + use<A> {
        crate::spoken("said", self.said.clone()).again(self.times)
    }
}

/// Escape puts back what is dragged. For the grid's own element.
pub(super) fn put_back<A: Clone + 'static>(
    hold: &Entity<Hold<A>>,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    let hold = hold.clone();
    move |event, _, cx| {
        if event.keystroke.key != "escape" || hold.read(cx).dragged().is_none() {
            return;
        }
        cx.stop_propagation();
        hold.update(cx, |hold, cx| {
            hold.press = None;
            hold.spent = true;
            cx.notify();
        });
    }
}

/// Follows the press over the window, scrolling `view` at its edges, and hears where a drag was let
/// go. A child of the grid.
pub(super) fn follow<A: Clone + 'static>(
    hold: &Entity<Hold<A>>,
    view: Option<ScrollHandle>,
    done: impl Fn(&A, Point<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hold = hold.clone();
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            if let Some((at, view)) = hold.read(cx).dragged().map(|press| press.at).zip(view) {
                hold.update(cx, |hold, cx| hold.glide.step([&view], at, window, cx));
            }
            let moving = hold.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if !phase.capture() || moving.read(cx).press.is_none() {
                    return;
                }
                moving.update(cx, |hold, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        // it was let go where this window did not hear of it
                        hold.press = None;
                    } else if let Some(press) = &mut hold.press {
                        press.at = event.position;
                        press.moved |= (event.position - press.from).magnitude() >= SLACK;
                    }
                    cx.notify();
                });
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if !phase.capture() || event.button != MouseButton::Left {
                    return;
                }
                let press = hold.update(cx, |hold, cx| {
                    let press = hold.press.take()?;
                    cx.notify();
                    press.moved.then_some(press)
                });
                if let Some(press) = press {
                    hold.update(cx, |hold, _| hold.spent = true);
                    done(&press.act, event.position, window, cx);
                }
                if hold.read(cx).spent {
                    let hold = hold.clone();
                    window.defer(cx, move |_, cx| hold.update(cx, |hold, _| hold.spent = false));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// The end of an event that drags it longer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Bottom,
    Right,
}

/// What an event is called: when it is, its title and its line.
pub(in crate::widgets::data) fn event_name(event: &CalendarEvent, zone: &Zone, cx: &App) -> SharedString {
    let when = if event.all_day {
        word(cx, "calendar.allDay")
    } else {
        format!("{} {}", clock_time(event.start, zone), clock_time(event.end, zone)).into()
    };
    let name = [Some(when), Some(event.title.clone()), event.detail.clone()];
    name.into_iter().flatten().collect::<Vec<_>>().join(", ").into()
}

/// How a grid's events are taken: its handlers, and the press it follows.
pub(super) struct Hands<A: 'static> {
    pub part: ElementId,
    pub hold: Entity<Hold<A>>,
    pub opening: Opening,
    pub zone: Zone,
    pub view: KeyView,
    /// The minutes a change goes by.
    pub step: i64,
    pub moved: Option<OnChange>,
    pub resized: Option<OnChange>,
    pub may: Option<May>,
}

impl<A: Clone + 'static> Hands<A> {
    fn changes(&self, event: &CalendarEvent) -> bool {
        (self.moved.is_some() || self.resized.is_some()) && self.may.as_ref().is_none_or(|may| may(event))
    }

    /// An event's control: `face` as a button that opens its details, dragged as a whole or by the
    /// `end` it has here, and changed by its keys. `act` says what a grid follows from there.
    #[allow(clippy::too_many_arguments)]
    pub fn control(
        &self,
        shown: Shown,
        face: Div,
        radius: Pixels,
        end: Option<End>,
        act: impl Fn(Taken) -> A + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let event = shown.event;
        // its focus goes with it to another day
        let named = ElementId::from((self.part.clone(), event.id.clone()));
        let id = if shown.first {
            named
        } else {
            (named, shown.day.to_string()).into()
        };
        let own = focus(id.clone(), window, cx);
        let name = event_name(event, &self.zone, cx);
        let changes = self.changes(event);
        let (movable, end) = (
            changes && self.moved.is_some(),
            end.filter(|_| changes && self.resized.is_some()),
        );
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measure = {
            let bounds = bounds.clone();
            canvas(move |at, _, _| bounds.set(at), |_, _, _, _| {})
                .absolute()
                .inset_0()
        };
        let act = Rc::new(act);
        let take = {
            let (hold, act, bounds) = (self.hold.clone(), act.clone(), bounds.clone());
            move |event: &MouseDownEvent, by_end: bool, window: &mut Window, cx: &mut App| {
                let act = act(Taken {
                    bounds: bounds.get(),
                    at: event.position,
                    end: by_end,
                });
                window.prevent_default();
                hold.update(cx, |hold, _| hold.take(act, event.position));
            }
        };
        let handle = end.map(|end| {
            let (take, focus) = (take.clone(), own.handle.clone());
            let edge = div().id("end").absolute();
            let edge = match end {
                End::Bottom => edge.left_0().right_0().bottom_0().h(px(6.0)).cursor_row_resize(),
                End::Right => edge.top_0().bottom_0().right_0().w(px(6.0)).cursor_col_resize(),
            };
            edge.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                focus.focus(window, cx);
                take(event, true, window, cx);
            })
        });
        let keys = changes.then(|| {
            let (hold, zone, event) = (self.hold.clone(), self.zone.clone(), event.clone());
            let (view, step) = (self.view, self.step);
            let (moved, resized) = (self.moved.clone(), self.resized.clone());
            move |key: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let held = key.keystroke.modifiers;
                if !held.alt || held.platform || held.control {
                    return;
                }
                let made = key_change(&event, &key.keystroke.key, held.shift, view, step, &zone);
                let Some((change, end)) = made else {
                    return;
                };
                let hear = if end { &resized } else { &moved };
                let Some(hear) = hear else {
                    return;
                };
                cx.stop_propagation();
                hear(&change, window, cx);
                let words = changed_words(&event, &change, &zone, cx);
                hold.update(cx, |hold, cx| {
                    hold.said = words;
                    hold.times += 1;
                    cx.notify();
                });
            }
        });
        let describe = changes.then(|| word(cx, "calendar.changeKeys"));
        let (hold, focus, visible) = (self.hold.clone(), own.handle.clone(), own.visible);
        let open_ring = crate::Outline {
            color: t.color("ring"),
            width: px(2.0),
            offset: px(0.0),
        };
        let outline = focus_outline(&t);
        let line = move |open: bool, click: crate::widgets::button::Click| {
            let spent = hold.clone();
            let click = Rc::new(move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if !spent.read(cx).spent() {
                    click(event, window, cx);
                }
            });
            press(face, id, Role::Button, name, &own, click)
                .aria_expanded(open)
                .when_some(describe, |el, words| el.aria_description(words))
                .when_some(keys, |el, keys| el.on_key_down(keys))
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    // the empty time under it is not pressed
                    cx.stop_propagation();
                    if movable && hold.read(cx).press.is_none() {
                        focus.focus(window, cx);
                        take(event, false, window, cx);
                    }
                })
                .child(measure)
                .children(handle)
                .when(open, |el| el.child(ring(open_ring, radius, px(0.0))))
                .when(visible && !open, |el| el.child(ring(outline, radius, px(0.0))))
        };
        self.opening.draw(shown, line, window, cx)
    }
}

fn changed_words(event: &CalendarEvent, change: &CalendarChange, zone: &Zone, cx: &App) -> SharedString {
    let at = |at: i64| Arg::from(on_clock(at, zone));
    let whole = if event.all_day { "true" } else { "false" };
    phrase(
        cx,
        "calendar.changed",
        &[
            ("title", (&event.title).into()),
            ("allDay", whole.into()),
            ("start", at(change.start)),
            ("end", at(change.end)),
        ],
    )
}

/// What a grid draws under a new event, or where one that is carried lands.
pub(super) fn dashed(t: &Tokens, washed: bool) -> Div {
    div()
        .rounded(t.length("radius-md"))
        .border_2()
        .border_dashed()
        .border_color(t.color("primary"))
        .when(washed, |el| el.bg(t.color_at("primary", 0.05)))
}

/// The copy of an event that goes with the pointer, held where it was taken.
pub(super) fn copy(taken: Taken, at: Point<Pixels>, radius: Pixels, face: Div, t: &Tokens) -> impl IntoElement + use<> {
    let origin = at - (taken.at - taken.bounds.origin);
    let size = taken.bounds.size;
    let copy = div()
        .absolute()
        .left(origin.x)
        .top(origin.y)
        .w(size.width)
        .h(size.height)
        .rounded(radius)
        .elevation(t, "pop")
        .child(face.size_full());
    over_window(Layer::Popover, move |room, _, _| {
        div().w(room.width).h(room.height).child(copy)
    })
}

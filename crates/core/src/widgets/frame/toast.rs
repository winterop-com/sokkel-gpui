//! Toast (sokkel-design `parts/toast`): a short card at an edge of the window that tells the result of an action and
//! then goes away. Call `Toast::new("Saved").show(window, cx)` from any place. A [`Shell`](crate::Shell) draws the
//! toasts, and a window without a shell must draw a [`Toaster`] itself.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, DispatchPhase, Entity, FocusHandle, Global, KeyDownEvent, MouseButton,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, SharedString, Subscription, Task, WeakFocusHandle, Window,
    WindowId, div, point, prelude::*, px,
};
use gpui_base::motion::{Transition, TransitionState, transition};

use super::{Breakpoint, Shortcut, listen};
use crate::{
    Button, ControlSize, IconButton, Layer, PaintExt, TextExt, TextRole, Tokens, Weight, col, focus_outline, icons,
    over_window, probe, ring, row, spinner, spoken, tokens,
    widgets::{button::Click, values::Change},
    word,
};

/// The kind of the message. A toast without a kind has no mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastKind {
    #[default]
    Plain,
    Success,
    Info,
    Warning,
    Error,
    /// An action in progress. The app replaces or closes the toast when the action ends.
    Loading,
}

/// Where the toasts are in the window. At the top, the stack grows down, and a swipe up closes a toast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPlace {
    #[default]
    BottomEnd,
    /// The middle of the bottom edge.
    Bottom,
    TopEnd,
    /// The middle of the top edge.
    Top,
}

impl ToastPlace {
    fn is_top(self) -> bool {
        matches!(self, Self::TopEnd | Self::Top)
    }

    fn is_end(self) -> bool {
        matches!(self, Self::BottomEnd | Self::TopEnd)
    }
}

/// The id of a toast, to replace it or close it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

pub struct Toast {
    title: SharedString,
    description: Option<SharedString>,
    kind: ToastKind,
    action: Option<(SharedString, Click)>,
    timeout: Duration,
    high: bool,
    closed: Option<Change<ToastId>>,
}

impl Toast {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            kind: ToastKind::Plain,
            action: None,
            timeout: Duration::from_secs(5),
            high: false,
            closed: None,
        }
    }

    pub fn kind(mut self, kind: ToastKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The one action of the toast. It also closes the toast.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(act)));
        self
    }

    /// The time that the toast stays while the user is not on the toasts. The default is 5 seconds. With zero, it stays
    /// until it is closed.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// A screen reader reads the toast immediately.
    pub fn high_priority(mut self) -> Self {
        self.high = true;
        self
    }

    /// Called when the toast closes, for any reason.
    pub fn on_close(mut self, closed: impl Fn(&ToastId, &mut Window, &mut App) + 'static) -> Self {
        self.closed = Some(Rc::new(closed));
        self
    }

    pub fn show(self, window: &mut Window, cx: &mut App) -> ToastId {
        let queue = queue(window, cx);
        queue.update(cx, |queue, cx| {
            queue.next += 1;
            let id = ToastId(queue.next);
            queue.shown.push(Shown::new(id, self, cx));
            cx.notify();
            id
        })
    }

    /// Replaces a toast that shows now, and starts its time again. Use it for the end of a loading toast.
    pub fn replace(self, id: ToastId, window: &mut Window, cx: &mut App) {
        let queue = queue(window, cx);
        queue.update(cx, |queue, cx| {
            if let Some(shown) = queue.shown.iter_mut().find(|shown| shown.id == id && !shown.leaving) {
                *shown = Shown {
                    focus: shown.focus.clone(),
                    height: shown.height.clone(),
                    motion: shown.motion.clone(),
                    entered: true,
                    ..Shown::new(id, self, cx)
                };
                cx.notify();
            }
        });
    }
}

/// Closes a toast that shows now.
pub fn close_toast(id: ToastId, window: &mut Window, cx: &mut App) {
    queue(window, cx).update(cx, |queue, cx| queue.close(id, window, cx));
}

struct Shown {
    id: ToastId,
    toast: Toast,
    /// The time it still has, counted while its timer runs.
    left: Duration,
    since: Option<Instant>,
    timer: Option<Task<()>>,
    leaving: bool,
    focus: FocusHandle,
    /// Its own, as last drawn; none yet at zero.
    height: Rc<Cell<Pixels>>,
    /// How many stand in front of it, and how far from the edge it is in the open column.
    place: (usize, Pixels),
    entered: bool,
    /// How far the pointer carries it, and the way it is swiped.
    carried: Point<Pixels>,
    way: Option<Way>,
    motion: Motion,
}

/// Where a toast is on the way to where it belongs.
#[derive(Clone, Default)]
struct Motion {
    place: TransitionState<f32>,
    along: TransitionState<Pixels>,
    by: TransitionState<Point<Pixels>>,
    seen: TransitionState<f32>,
}

/// The ways a toast is swiped off.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Past the edge of the window that the toasts are at.
    Edge,
    End,
}

/// A toast held by the pointer, from where it was taken.
struct Swipe {
    id: ToastId,
    from: Point<Pixels>,
}

impl Shown {
    fn new(id: ToastId, toast: Toast, cx: &mut Context<Queue>) -> Self {
        Self {
            id,
            left: toast.timeout,
            toast,
            since: None,
            timer: None,
            leaving: false,
            focus: cx.focus_handle(),
            height: Rc::default(),
            place: (0, px(0.0)),
            entered: false,
            carried: Point::default(),
            way: None,
            motion: Motion::default(),
        }
    }
}

/// The toasts of one window, the newest last.
struct Queue {
    next: u64,
    /// As its toaster was last drawn.
    place: ToastPlace,
    shown: Vec<Shown>,
    hovered: bool,
    swipe: Option<Swipe>,
    focus: FocusHandle,
    /// Where the focus was before it came to the toasts.
    before: Option<WeakFocusHandle>,
    inside: bool,
    /// What had the focus when Tab was pressed, until another key.
    tabbed: Option<WeakFocusHandle>,
    _heard: [Subscription; 3],
}

#[derive(Default)]
struct Toasts(HashMap<WindowId, Entity<Queue>>);

impl Global for Toasts {}

fn queue(window: &mut Window, cx: &mut App) -> Entity<Queue> {
    let own = window.window_handle().window_id();
    if let Some(queue) = cx.default_global::<Toasts>().0.get(&own) {
        return queue.clone();
    }
    let open: Vec<WindowId> = cx.windows().iter().map(|window| window.window_id()).collect();
    let queue = cx.new(|cx| {
        let focus = cx.focus_handle();
        let active = cx.observe_window_activation(window, |_, _, cx| cx.notify());
        // Tab past the last goes back to where the focus came from. A dialog or a palette that takes the
        // focus keeps it, so only the element that Tab left counts.
        let out = cx.on_focus_out(&focus, window, |queue: &mut Queue, event, window, cx| {
            queue.inside = false;
            if queue.tabbed.take().is_some_and(|from| from == event.blurred) {
                queue.go_back(window, cx);
            }
            cx.notify();
        });
        let this = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != own {
                return;
            }
            let from = window.focused(cx).filter(|_| event.keystroke.key == "tab");
            this.update(cx, |queue, _| queue.tabbed = from.map(|from| from.downgrade()))
                .ok();
        });
        Queue {
            next: 0,
            place: ToastPlace::default(),
            shown: Vec::new(),
            hovered: false,
            swipe: None,
            focus,
            before: None,
            inside: false,
            tabbed: None,
            _heard: [active, out, keys],
        }
    });
    let toasts = &mut cx.global_mut::<Toasts>().0;
    toasts.retain(|window, _| open.contains(window));
    toasts.insert(own, queue.clone());
    queue
}

/// How long a toast takes to slide in and out, and the stack to open and close.
const SLIDE: Duration = Duration::from_millis(500);
/// Between toasts in the open column, and how far each shows past the one in front in the stack.
const GAP: Pixels = px(12.0);
const PEEK: Pixels = px(12.0);
/// A card's height until it is drawn once.
const FIRST: Pixels = px(54.0);
/// How far a swipe goes before it closes the toast, and before it is one.
const SWIPED: Pixels = px(40.0);
const HELD: Pixels = px(3.0);

impl Queue {
    fn close(&mut self, id: ToastId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.iter_mut().find(|shown| shown.id == id && !shown.leaving) else {
            return;
        };
        shown.leaving = true;
        shown.since = None;
        let slide = if cx.reduce_motion() { Duration::ZERO } else { SLIDE };
        shown.timer = Some(cx.spawn(async move |queue, cx| {
            cx.background_executor().timer(slide).await;
            queue
                .update(cx, |queue, cx| {
                    queue.shown.retain(|shown| shown.id != id);
                    queue.hovered &= !queue.shown.is_empty();
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
        if let Some(closed) = shown.toast.closed.clone() {
            window.defer(cx, move |window, cx| closed(&id, window, cx));
        }
    }

    fn height(&self, id: ToastId) -> Option<Pixels> {
        let shown = self.shown.iter().find(|shown| shown.id == id)?;
        Some(shown.height.get()).filter(|height| *height > px(0.0))
    }

    /// Carries the toast held to the pointer, past the edge or toward the end, whichever it set out for.
    fn carry(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(swipe) = &self.swipe else { return };
        let (id, by) = (swipe.id, at - swipe.from);
        let Some(shown) = self.shown.iter_mut().find(|shown| shown.id == id && !shown.leaving) else {
            self.swipe = None;
            return;
        };
        if shown.way.is_none() && by.x.abs().max(by.y.abs()) > HELD {
            shown.way = Some(if by.x.abs() > by.y.abs() { Way::End } else { Way::Edge });
        }
        shown.carried = match shown.way {
            Some(Way::End) => point(by.x.max(px(0.0)), px(0.0)),
            Some(Way::Edge) if self.place.is_top() => point(px(0.0), by.y.min(px(0.0))),
            Some(Way::Edge) => point(px(0.0), by.y.max(px(0.0))),
            None => Point::default(),
        };
        cx.notify();
    }

    /// Past the threshold the toast held closes the way it went, short of it it springs back.
    fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.swipe.take().map(|swipe| swipe.id) else {
            return;
        };
        cx.notify();
        let Some(shown) = self.shown.iter_mut().find(|shown| shown.id == id) else {
            return;
        };
        if shown.carried.x.max(shown.carried.y.abs()) > SWIPED {
            self.close(id, window, cx);
        } else {
            (shown.carried, shown.way) = (Point::default(), None);
        }
    }

    /// Runs the timers of the newest `limit`, unless the reader holds them.
    fn time(&mut self, limit: usize, held: bool, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let live = self.shown.iter_mut().rev().filter(|shown| !shown.leaving);
        for (i, shown) in live.enumerate() {
            let runs = i < limit && !held && !shown.toast.timeout.is_zero();
            match (runs, shown.since) {
                (true, None) => {
                    let (id, left) = (shown.id, shown.left);
                    shown.since = Some(now);
                    shown.timer = Some(cx.spawn_in(window, async move |queue, cx| {
                        cx.background_executor().timer(left).await;
                        queue
                            .update_in(cx, |queue, window, cx| queue.close(id, window, cx))
                            .ok();
                    }));
                }
                (false, Some(since)) => {
                    shown.left = shown.left.saturating_sub(now - since);
                    shown.since = None;
                    shown.timer = None;
                }
                _ => {}
            }
        }
    }

    /// Remembers where the focus stands while it is not on the toasts.
    fn watch(&mut self, window: &Window, cx: &App) {
        if self.focus.contains_focused(window, cx) {
            self.inside = true;
        } else if !self.inside {
            self.before = window.focused(cx).map(|focus| focus.downgrade());
        }
    }

    /// Hands the focus back to where it came from.
    fn go_back(&mut self, window: &mut Window, cx: &mut App) {
        match self.before.as_ref().and_then(WeakFocusHandle::upgrade) {
            Some(before) => window.focus(&before, cx),
            None => window.blur(cx),
        }
    }

    /// Closes the toast that has the focus: with the keyboard it goes to the newest left, else back
    /// to where it came from.
    fn dismiss(&mut self, id: ToastId, window: &mut Window, cx: &mut Context<Self>) {
        self.close(id, window, cx);
        let next = self.shown.iter().rev().find(|shown| !shown.leaving);
        match next.filter(|_| window.last_input_was_keyboard()) {
            Some(next) => window.focus(&next.focus.clone(), cx),
            None => self.go_back(window, cx),
        }
    }
}

/// The area for the toasts of the window. Draw one at the end of the root of a window.
#[derive(IntoElement)]
pub struct Toaster {
    limit: usize,
    place: ToastPlace,
}

impl Default for Toaster {
    fn default() -> Self {
        Self::new()
    }
}

impl Toaster {
    pub fn new() -> Self {
        Self {
            limit: 3,
            place: ToastPlace::default(),
        }
    }

    /// The maximum number of visible toasts. An older one waits.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }

    /// Where the toasts are. The default is the bottom corner at the end. Use the top when the bottom
    /// has controls that a toast must not cover, such as those of a video.
    pub fn place(mut self, place: ToastPlace) -> Self {
        self.place = place;
        self
    }
}

impl RenderOnce for Toaster {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let queue = queue(window, cx);
        let newest = {
            let live = queue.read(cx).shown.iter().rev().find(|shown| !shown.leaving);
            live.map(|shown| shown.focus.clone())
        };
        let keys = newest.map(|newest| {
            Shortcut::new("f6", move |window, cx| window.focus(&newest, cx))
                .in_fields()
                .in_dialogs()
        });
        listen("toasts", keys.into_iter().collect(), window, cx);
        queue.update(cx, |queue, cx| {
            queue.place = self.place;
            queue.watch(window, cx)
        });
        // the focus a press leaves on a toast's button holds nothing
        let within = window.last_input_was_keyboard() && queue.read(cx).focus.contains_focused(window, cx);
        let held = queue.read(cx).hovered || queue.read(cx).swipe.is_some() || within || !window.is_window_active();
        queue.update(cx, |queue, cx| queue.time(self.limit, held, window, cx));
        let limit = self.limit;
        over_window(Layer::Toast, move |room, window, cx| {
            region(&queue, limit, within, room.width, window, cx)
        })
    }
}

/// Everything one card is drawn by this frame.
struct Card {
    id: ToastId,
    place: f32,
    along: Pixels,
    height: Pixels,
    by: Point<Pixels>,
    seen: f32,
    index: usize,
    leaving: bool,
}

/// Moves every card on toward where it belongs, the oldest first: how many stand in front of it,
/// how far from the edge it is in the open column, and how far it is carried off its place.
fn cards(queue: &mut Queue, limit: usize, width: Pixels, window: &mut Window, cx: &mut App) -> Vec<Card> {
    let still = cx.reduce_motion();
    let slide = |swiped: bool| {
        let time = if swiped { Duration::ZERO } else { SLIDE };
        Transition::new(time).ease(gpui::ease_out_quint())
    };
    let held = queue.swipe.as_ref().map(|swipe| swipe.id);
    let (mut index, mut along) = (0, px(0.0));
    let mut cards = Vec::new();
    for shown in queue.shown.iter_mut().rev() {
        let height = match shown.height.get() {
            tall if tall > px(0.0) => tall,
            _ => FIRST,
        };
        if !shown.leaving {
            shown.place = (index, along);
            index += 1;
            along += height + GAP;
            // the oldest over the limit wait out of view
            if index > limit {
                continue;
            }
        }
        let past = height + GAP;
        let past = point(px(0.0), if queue.place.is_top() { -past } else { past });
        let enters = !shown.entered && !still && shown.place.0 == 0;
        shown.entered = true;
        let (by, seen) = match (shown.leaving, shown.way) {
            (true, Some(Way::End)) => (point(width + px(16.0), px(0.0)), 0.0),
            (true, _) => (past, 0.0),
            _ if enters => (past, 0.0),
            _ => (shown.carried, 1.0),
        };
        if enters {
            window.request_animation_frame();
        }
        let motion = &shown.motion;
        cards.push(Card {
            id: shown.id,
            place: motion
                .place
                .sample(shown.place.0 as f32, slide(false), window, cx)
                .value,
            along: motion.along.sample(shown.place.1, slide(false), window, cx).value,
            by: motion.by.sample(by, slide(held == Some(shown.id)), window, cx).value,
            seen: motion.seen.sample(seen, slide(false), window, cx).value,
            height,
            index: shown.place.0,
            leaving: shown.leaving,
        });
    }
    cards.reverse();
    cards
}

fn region(
    queue: &Entity<Queue>,
    limit: usize,
    within: bool,
    room: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let full = room - px(32.0);
    let width = if room < Breakpoint::Sm.width(&t) {
        full
    } else {
        px(384.0).min(full)
    };
    let cards = queue.update(cx, |queue, cx| cards(queue, limit, width, window, cx));
    let (open, focus, swiping, place) = {
        let queue = queue.read(cx);
        let open = queue.hovered || within || queue.swipe.is_some();
        (open, queue.focus.clone(), queue.swipe.is_some(), queue.place)
    };
    let ease = || Transition::new(SLIDE).ease(gpui::ease_out_quint());
    let share = transition("open", if open { 1.0 } else { 0.0 }, ease(), window, cx);
    // in the stack each takes the height of the one in front
    let front = cards.iter().find(|card| !card.leaving && card.index == 0);
    let front = transition("front", front.map_or(FIRST, |card| card.height), ease(), window, cx);
    let between = |stacked: Pixels, column: Pixels| stacked + (column - stacked) * share;

    let mut tall = px(0.0);
    let mut layers: Vec<AnyElement> = Vec::new();
    for at in cards {
        let height = match at.index {
            0 => at.height,
            _ => between(front, at.height),
        };
        let along = between(PEEK * at.place, at.along);
        if !at.leaving {
            tall = tall.max(along + height);
        }
        // a tenth smaller for each in front of it
        let side = width * 0.05 * at.place * (1.0 - share);
        let shows = share.max(1.0 - at.place).clamp(0.0, 1.0);
        let known = queue.read(cx).height(at.id).is_some();
        let card = card(queue, at.id, width, shows, &t, window, cx)
            // Tab goes from the newest to the oldest
            .tab_group()
            .tab_index(at.index as isize)
            .left(side + at.by.x)
            .right(side - at.by.x)
            .map(|card| match place.is_top() {
                true => card.top(along + at.by.y),
                false => card.bottom(along - at.by.y),
            })
            .when(known, |card| card.h(height))
            .when(at.seen < 1.0, |card| card.opacity(at.seen));
        layers.push(card.into_any_element());
    }
    let over = queue.clone();
    div()
        .id("toasts")
        .role(Role::Region)
        .aria_label(word(cx, "toast.region"))
        .occlude()
        .tab_group()
        .track_focus(&focus)
        .absolute()
        .right(match place.is_end() {
            true => px(16.0),
            false => (room - width) / 2.0,
        })
        .map(|region| match place.is_top() {
            true => region.top(px(16.0)),
            false => region.bottom(px(16.0)),
        })
        .w(width)
        .h(tall)
        .on_hover(move |on, _, cx| {
            over.update(cx, |queue, cx| {
                queue.hovered = *on;
                cx.notify();
            })
        })
        .children(layers)
        .when(swiping, |region| region.child(follow(queue.clone())))
}

/// Hears the pointer wherever it goes while it carries a toast.
fn follow(queue: Entity<Queue>) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let moved = queue.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    moved.update(cx, |queue, cx| queue.carry(event.position, cx));
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    queue.update(cx, |queue, cx| queue.let_go(window, cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn frame(t: &Tokens) -> gpui::Div {
    div()
        .border_1()
        .rounded(t.radius("surface"))
        .paint(t.paint("toast.base.rest.toast"))
        .elevation(t, "pop")
}

/// One toast in its frame, `shows` of its content drawn: none of it where only its edge peeks out.
fn card(
    queue: &Entity<Queue>,
    id: ToastId,
    width: Pixels,
    shows: f32,
    t: &Rc<Tokens>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let radius = t.radius("surface");
    let (title, description, kind, action, high, focus, height) = {
        let shown = &queue.read(cx).shown;
        let shown = shown.iter().find(|shown| shown.id == id).expect("a toast shown");
        let toast = &shown.toast;
        (
            toast.title.clone(),
            toast.description.clone(),
            toast.kind,
            toast.action.clone(),
            toast.high,
            shown.focus.clone(),
            shown.height.clone(),
        )
    };
    let told = description.clone();
    let ink = |kind: &str| t.paint(&format!("toast.{kind}.rest.container")).mark;
    let mark = match kind {
        ToastKind::Plain => None,
        ToastKind::Success => Some(
            icons::CIRCLE_CHECK
                .size(px(16.0))
                .ink(ink("success"))
                .into_any_element(),
        ),
        ToastKind::Info => Some(icons::INFO.size(px(16.0)).ink(ink("info")).into_any_element()),
        ToastKind::Warning => Some(
            icons::TRIANGLE_ALERT
                .size(px(16.0))
                .ink(ink("warning"))
                .into_any_element(),
        ),
        ToastKind::Error => Some(icons::OCTAGON_X.size(px(16.0)).ink(ink("error")).into_any_element()),
        ToastKind::Loading => Some(spinner(("spin", id.0), px(16.0)).into_any_element()),
    };
    let visible = focus.is_focused(window) && window.last_input_was_keyboard();
    let leave = |queue: &Entity<Queue>| {
        let queue = queue.clone();
        move |window: &mut Window, cx: &mut App| {
            queue.update(cx, |queue, cx| {
                if queue.focus.contains_focused(window, cx) {
                    queue.dismiss(id, window, cx);
                } else {
                    queue.close(id, window, cx);
                }
            })
        }
    };
    let (escape, shut, done) = (leave(queue), leave(queue), leave(queue));
    // what a press on the buttons means is theirs
    let own = |button: AnyElement| {
        let own = div().flex_none().child(button);
        own.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    let ruler = gpui::canvas(
        move |bounds, window, cx| {
            let drawn = bounds.size.height + px(2.0);
            if height.replace(drawn) != drawn {
                window.defer(cx, |window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    let content = row()
        .relative()
        .flex_none()
        .w(width - px(2.0))
        .gap(px(12.0))
        .p(px(16.0))
        .when(shows == 0.0, |c| c.invisible())
        .opacity(shows)
        .child(ruler)
        .children(mark.map(|mark| div().flex_none().child(mark)))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(4.0))
                .text_role(t, TextRole::Body)
                .child(div().weight(t, Weight::Medium).child(title.clone()))
                .children(description.map(|words| div().paint(t.paint("toast.base.rest.description")).child(words))),
        )
        .children(action.map(|(label, act)| {
            let action = Button::new(("action", id.0), label)
                .outline()
                .size(ControlSize::Sm)
                .on_click(move |event, window, cx| {
                    done(window, cx);
                    act(event, window, cx);
                });
            own(action.into_any_element())
        }))
        .child(own(IconButton::new(("close", id.0), icons::X, word(cx, "toast.close"))
            .size(ControlSize::Sm)
            .ink(t.paint("toast.base.rest.close").ink)
            .on_click(move |_, window, cx| shut(window, cx))
            .into_any_element()));
    let taken = queue.clone();
    let mut said = title.to_string();
    if let Some(words) = &told {
        said = format!("{said}. {words}");
    }
    frame(t)
        .id(("toast", id.0))
        .role(if high { Role::AlertDialog } else { Role::Dialog })
        .aria_label(title.clone())
        .absolute()
        .track_focus(&focus.tab_stop(true))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                escape(window, cx);
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            let from = event.position;
            taken.update(cx, |queue, cx| {
                queue.swipe = Some(Swipe { id, from });
                cx.notify();
            })
        })
        .child(div().size_full().overflow_hidden().child(content))
        .when(visible, |c| c.child(ring(focus_outline(t), radius, px(1.0))))
        .child(probe(title))
        .child(spoken("said", said).urgent(high))
}

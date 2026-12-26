//! Run timeline (sokkel-design `parts/run-timeline`): jobs and their runs on one time axis.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Role, SharedString, Stateful, Window, anchored, canvas, div, point, prelude::*, px, relative,
};

use super::press;
use crate::dates::{clock_time, short_day};
use crate::parts::home_focus;
use crate::widgets::frame::own_width;
use crate::{
    Focus, Layer, PaintExt, TextExt, TextRole, TimeAxis, Tokens, Tooltip, Weight, Zone, col, focus, icons, locale,
    over_window, phrase, probe, ring, row, spoken, status_dot, status_look, tokens, word,
};

const MINUTE: i64 = 60_000;
/// How far the pointer goes before a press on the handle is a drag.
const SLACK: f32 = 4.0;

/// One run of a job. Its times are in milliseconds since the epoch.
#[derive(Clone, Debug)]
pub struct TimelineRun {
    id: SharedString,
    at: i64,
    end: Option<i64>,
    status: Option<SharedString>,
}

impl TimelineRun {
    pub fn new(id: impl Into<SharedString>, at: i64) -> Self {
        Self {
            id: id.into(),
            at,
            end: None,
            status: None,
        }
    }

    /// The end of the run. The run is then a bar as long as its duration.
    pub fn end(mut self, at: i64) -> Self {
        self.end = Some(at);
        self
    }

    /// The state of the run, by its name in the app's statuses.
    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }
}

/// One job of a [`RunTimeline`].
#[derive(Clone, Debug)]
pub struct TimelineLane {
    id: SharedString,
    name: SharedString,
    detail: Option<SharedString>,
    runs: Vec<TimelineRun>,
    total: bool,
}

impl TimelineLane {
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        runs: impl IntoIterator<Item = TimelineRun>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: None,
            runs: runs.into_iter().collect(),
            total: false,
        }
    }

    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }

    /// Shows the runs of all the jobs in one lane. It has a line above it, and the user cannot choose it.
    pub fn total(mut self) -> Self {
        self.total = true;
        self
    }

    fn upcoming(&self, now: Option<i64>) -> impl Iterator<Item = i64> {
        let after = now.unwrap_or(i64::MAX);
        self.runs.iter().map(|run| run.at).filter(move |at| *at > after)
    }
}

type Choose = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
/// A shift of all the upcoming runs of a lane together, by a number of milliseconds. A negative number shifts them
/// back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineShift {
    pub lane: SharedString,
    pub by: i64,
}

type Shift = Rc<dyn Fn(&TimelineShift, &mut Window, &mut App)>;

#[derive(Clone, Default)]
enum Legend {
    /// The states the runs show.
    #[default]
    Seen,
    Named(Vec<SharedString>),
    Hidden,
}

#[derive(IntoElement)]
pub struct RunTimeline {
    id: ElementId,
    lanes: Vec<TimelineLane>,
    from: i64,
    to: i64,
    now: Option<i64>,
    selected: Option<SharedString>,
    select: Option<Choose>,
    shift: Option<Shift>,
    snap: Option<i64>,
    legend: Legend,
    zone: Option<Zone>,
}

impl RunTimeline {
    /// The period on the axis, in milliseconds since the epoch.
    pub fn new(id: impl Into<ElementId>, from: i64, to: i64, lanes: impl IntoIterator<Item = TimelineLane>) -> Self {
        Self {
            id: id.into(),
            lanes: lanes.into_iter().collect(),
            from,
            to,
            now: None,
            selected: None,
            select: None,
            shift: None,
            snap: None,
            legend: Legend::default(),
            zone: None,
        }
    }

    /// The current time. Runs after it are upcoming.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The chosen lane, by its id.
    pub fn selected(mut self, lane: impl Into<Option<SharedString>>) -> Self {
        self.selected = lane.into();
        self
    }

    pub fn on_select(mut self, choose: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(choose));
        self
    }

    /// Lets the user shift the upcoming runs of the chosen lane together. They stay in their place until the app moves
    /// them.
    pub fn on_shift(mut self, shift: impl Fn(&TimelineShift, &mut Window, &mut App) + 'static) -> Self {
        self.shift = Some(Rc::new(shift));
        self
    }

    /// The step of a shift. The default is a quarter of the step between the ticks.
    pub fn snap(mut self, step: Duration) -> Self {
        self.snap = Some((step.as_millis() as i64).max(1));
        self
    }

    /// The states in the legend above the ruler, in place of the states of the runs.
    pub fn legend(mut self, states: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.legend = Legend::Named(states.into_iter().map(Into::into).collect());
        self
    }

    pub fn no_legend(mut self) -> Self {
        self.legend = Legend::Hidden;
        self
    }

    /// The time zone for the ruler and the times of the runs. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }
}

/// A shift as it is said: signed, in days, hours and minutes.
pub(super) fn shift_words(ms: i64) -> String {
    let sign = if ms < 0 { '-' } else { '+' };
    let minutes = (ms.abs() + MINUTE / 2) / MINUTE;
    let parts = [
        (minutes / (24 * 60), 'd'),
        (minutes / 60 % 24, 'h'),
        (minutes % 60, 'm'),
    ];
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count}{unit}"))
        .collect();
    if parts.is_empty() {
        format!("{sign}0m")
    } else {
        format!("{sign}{}", parts.join(" "))
    }
}

/// `raw` in whole steps, never so far back that the first run to come is before now.
fn held_shift(raw: f64, grain: i64, now: i64, first: i64) -> i64 {
    let snapped = (raw / grain as f64).round() as i64 * grain;
    let least = ((now - first) as f64 / grain as f64).ceil() as i64 * grain;
    snapped.max(least)
}

/// A drag of the handle under way: where it began, where the pointer is, and how far it shifts.
#[derive(Default)]
struct Carry {
    lane: SharedString,
    from: Option<Point<Pixels>>,
    at: Point<Pixels>,
    moved: bool,
    by: i64,
}

struct Draw {
    id: ElementId,
    axis: TimeAxis,
    now: Option<i64>,
    names: Pixels,
    track: Pixels,
    step: i64,
    grain: i64,
    carry: Entity<Carry>,
    t: Rc<Tokens>,
}

impl RenderOnce for RunTimeline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("run-timeline.base.{state}.{piece}"));
        let (own, ruler) = own_width(self.id.clone(), window, cx);
        let own = own.unwrap_or(px(640.0));
        let narrow = own < px(640.0);
        let mut axis = TimeAxis::new(self.from, self.to).zone(self.zone.unwrap_or_else(|| crate::zone(cx)));
        if let Some(now) = self.now {
            axis = axis.mark(now, word(cx, "runTimeline.now"));
        }
        let names = px(if narrow { 112.0 } else { 192.0 });
        let track = (own - names - px(2.0)).max(px(1.0));
        let step = axis.ticks(track).0;
        let draw = Draw {
            id: self.id.clone(),
            axis,
            now: self.now,
            names,
            track,
            step,
            grain: self.snap.unwrap_or(step / 4),
            carry: window.use_keyed_state((self.id.clone(), "carry"), cx, |_, _| Carry::default()),
            t: t.clone(),
        };
        let said = window.use_keyed_state((self.id.clone(), "said"), cx, |_, _| SharedString::default());
        let chosen = |lane: &TimelineLane| !lane.total && self.selected.as_ref() == Some(&lane.id);
        let coming = self.lanes.iter().any(|lane| lane.upcoming(self.now).next().is_some());
        let shift = self.shift.clone().filter(|_| {
            let lane = self.lanes.iter().find(|lane| chosen(lane));
            lane.is_some_and(|lane| lane.upcoming(self.now).next().is_some())
        });
        let shift = shift.map(|shift| -> Shift {
            let said = said.clone();
            let names: Vec<_> = self
                .lanes
                .iter()
                .map(|lane| (lane.id.clone(), lane.name.clone()))
                .collect();
            Rc::new(move |step, window, cx| {
                let name = names.iter().find(|(id, _)| *id == step.lane).map(|(_, name)| name);
                let args = [
                    ("lane", name.unwrap_or(&step.lane).into()),
                    ("amount", shift_words(step.by).into()),
                ];
                let words = phrase(cx, "runTimeline.shifted", &args);
                said.update(cx, |said, cx| {
                    *said = words;
                    cx.notify();
                });
                shift(step, window, cx);
            })
        });

        // the handle that would end a drag goes with the choice, and with the last run to come
        draw.carry.update(cx, |carry, _| {
            if carry.from.is_some() && (shift.is_none() || self.selected.as_ref() != Some(&carry.lane)) {
                *carry = Carry::default();
            }
        });

        let states = match &self.legend {
            Legend::Named(states) => states.clone(),
            Legend::Hidden => Vec::new(),
            Legend::Seen => {
                let mut seen: Vec<SharedString> = Vec::new();
                for run in self.lanes.iter().flat_map(|lane| &lane.runs) {
                    let past = self.now.is_none_or(|now| run.at <= now);
                    if let Some(status) = run.status.as_ref().filter(|status| past && !seen.contains(status)) {
                        seen.push(status.clone());
                    }
                }
                seen
            }
        };
        let hidden = matches!(self.legend, Legend::Hidden) || (states.is_empty() && !coming);
        let legend = (!hidden).then(|| {
            let look = paint("rest", "legend");
            let entry = |mark: AnyElement, words: SharedString| row().gap(px(6.0)).child(mark).child(words);
            let named = states.iter().map(|state| {
                let look = status_look(state, cx);
                let mark = status_dot((self.id.clone(), state.clone()), &look, px(8.0), &t);
                entry(mark, look.label.clone())
            });
            let scheduled = coming.then(|| {
                let edge = paint("upcoming", "run").edge.unwrap_or_default();
                let mark = div()
                    .flex_none()
                    .size(px(8.0))
                    .rounded_full()
                    .border_1()
                    .border_color(edge);
                entry(mark.into_any_element(), word(cx, "runTimeline.scheduled"))
            });
            let hint = shift.as_ref().filter(|_| !narrow).map(|_| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .child(word(cx, "runTimeline.hint"))
            });
            row()
                .flex_wrap()
                .gap_x(px(16.0))
                .gap_y(px(4.0))
                .px(px(12.0))
                .py(px(8.0))
                .border_b_1()
                .when_some(look.rule, |el, rule| el.border_color(rule))
                .text_role(&t, TextRole::Help)
                .paint(look)
                .children(named)
                .children(scheduled)
                .children(hint)
        });
        let ticks = row()
            .border_b_1()
            .border_color(paint("rest", "axis").rule.unwrap_or_default())
            .child(div().flex_none().w(names))
            .child(div().flex_1().min_w_0().child(draw.axis.labels()));

        let last = self.lanes.len().saturating_sub(1);
        let lanes: Vec<_> = self
            .lanes
            .iter()
            .enumerate()
            .map(|(nth, lane)| {
                let on = chosen(lane);
                let select = self.select.clone().filter(|_| !lane.total);
                let shift = shift.clone().filter(|_| on);
                draw.lane(lane, on, nth == last, select, shift, window, cx)
            })
            .collect();
        let card = {
            let carry = draw.carry.read(cx);
            carry.moved.then(|| draw.card(carry.at, carry.by, cx))
        };
        let home = home_focus(self.id.clone(), window, cx);
        col()
            .id(self.id)
            .track_focus(&home)
            .role(Role::Group)
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .border_1()
            .rounded(t.radius("surface"))
            .text_role(&t, TextRole::Body)
            .paint(paint("rest", "box"))
            .child(ruler)
            .children(legend)
            .child(ticks)
            .children(lanes)
            .children(card)
            .child(spoken("said", said.read(cx).clone()))
    }
}

impl Draw {
    fn paint(&self, state: &str, piece: &str) -> crate::Paint {
        self.t.paint(&format!("run-timeline.base.{state}.{piece}"))
    }

    #[allow(clippy::too_many_arguments)]
    fn lane(
        &self,
        lane: &TimelineLane,
        on: bool,
        last: bool,
        select: Option<Choose>,
        shift: Option<Shift>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = &self.t;
        let by = if on { self.carry.read(cx).by } else { 0 };
        let state = if on {
            "selected"
        } else if lane.total {
            "total"
        } else {
            "rest"
        };
        let look = self.paint(state, "lane");
        let words = div()
            .truncate()
            .map(|el| {
                if lane.total {
                    el.weight(t, Weight::Medium)
                } else {
                    el.code_role(t, TextRole::Body)
                        .font_family(t.mono(t.weight(Weight::Medium)))
                }
            })
            .child(lane.name.clone());
        let detail = lane.detail.clone().map(|words| {
            div()
                .truncate()
                .text_role(t, TextRole::Xs)
                .paint(self.paint("rest", "laneDetail"))
                .child(words)
        });
        let edge = self.paint(if on { "selected" } else { "rest" }, "name").edge;
        let name = col()
            .relative()
            .flex_none()
            .justify_center()
            .w(self.names)
            .px(px(12.0))
            .py(px(8.0))
            .border_l_2()
            .border_color(edge.unwrap_or_default())
            .child(words)
            .children(detail);
        let id = ElementId::from((self.id.clone(), lane.id.clone()));
        let name = match select.clone() {
            None => name.into_any_element(),
            Some(select) => {
                let own = focus(id.clone(), window, cx);
                let wash = self.paint(if on { "selected+hover" } else { "hover" }, "name").ground;
                let choose = lane.id.clone();
                let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    select(&choose, window, cx);
                });
                press(name, id.clone(), Role::Button, lane.name.clone(), &own, click)
                    .aria_toggled(on.into())
                    .when_some(wash, |el, wash| el.hover(|el| el.bg(wash)))
                    .when_some(self.inset(&own, "name"), |el, edge| el.child(edge))
                    .into_any_element()
            }
        };

        let marks: Vec<_> = lane
            .runs
            .iter()
            .flat_map(|run| self.run(&id, run, by, window, cx))
            .collect();
        let handle = shift.map(|shift| self.handle(&id, lane, by, shift, window, cx));
        let track = div()
            .id((id.clone(), "track"))
            .relative()
            .flex_1()
            .min_w_0()
            .min_h(px(48.0))
            .overflow_hidden()
            .when_some(select.filter(|_| !on), |el, select| {
                let wash = self.paint("hover", "track").ground.unwrap_or_default();
                let choose = lane.id.clone();
                el.cursor_pointer()
                    .hover(|el| el.bg(wash))
                    .on_click(move |_, window, cx| select(&choose, window, cx))
            })
            .child(self.axis.grid())
            .children(marks)
            .children(handle);
        let ruled = look.rule.unwrap_or_default();
        div()
            .id((id, "lane"))
            .flex()
            .paint(look)
            .border_color(if lane.total {
                ruled
            } else {
                self.paint("rest", "lane").rule.unwrap_or_default()
            })
            .when(lane.total, |el| el.border_t_1())
            .when(!last && !lane.total, |el| el.border_b_1())
            .child(name)
            .child(track)
    }

    /// The focus outline of a name or the handle, drawn inside it.
    fn inset(&self, own: &Focus, piece: &str) -> Option<Div> {
        let outline = self.paint("focus", piece).outline.filter(|_| own.visible)?;
        Some(ring(outline, self.t.radius("control"), px(0.0)))
    }

    /// A run where it fell, and where one being carried came from.
    fn run(&self, lane: &ElementId, run: &TimelineRun, by: i64, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let coming = self.now.is_some_and(|now| run.at > now);
        let by = if coming { by } else { 0 };
        let (at, end) = (run.at + by, run.end.map(|end| end + by));
        if at > self.axis.to || end.unwrap_or(at) < self.axis.from {
            return Vec::new();
        }
        let radius = self.t.radius("mini");
        let mark = |at: i64| {
            div()
                .absolute()
                .top(relative(0.5))
                .mt(px(-8.0))
                .h(px(16.0))
                .left(relative(self.axis.share(at)))
                .rounded(radius)
        };
        let ghost = (by != 0).then(|| {
            mark(run.at)
                .ml(px(-2.0))
                .w(px(4.0))
                .border_1()
                .border_dashed()
                .border_color(self.paint("rest", "ghost").edge.unwrap_or_default())
                .into_any_element()
        });
        let state = run.status.as_ref().map(|status| status_look(status, cx));
        let (day, time) = (
            short_day(self.axis.day(run.at), locale(cx)),
            clock_time(run.at, &self.axis.zone),
        );
        let moment = format!("{day}, {time}");
        let label = match &state {
            Some(look) => look.label.clone(),
            None => word(cx, "runTimeline.scheduled"),
        };
        let id = ElementId::from((lane.clone(), run.id.clone()));
        let drawn = mark(at).id(id.clone()).map(|el| match end {
            None => el.ml(px(-2.0)).w(px(4.0)),
            Some(end) => el
                .min_w(px(4.0))
                .w(relative(self.axis.share(end) - self.axis.share(at))),
        });
        let drawn = if coming {
            let edge = self.paint("upcoming", "run").edge.unwrap_or_default();
            drawn.border_1().border_color(edge)
        } else {
            let ink = state.map_or_else(|| self.t.color("muted-foreground"), |look| look.color.color(&self.t));
            drawn.bg(ink)
        };
        let drawn = Tooltip::new(format!("{label}, {moment}"))
            .on(id, false, drawn.child(probe(run.id.clone())), window, cx)
            .into_any_element();
        ghost.into_iter().chain([drawn]).collect()
    }

    fn handle(
        &self,
        id: &ElementId,
        lane: &TimelineLane,
        by: i64,
        shift: Shift,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let now = self.now.unwrap_or_default();
        let (first, last) = lane
            .upcoming(self.now)
            .fold((i64::MAX, i64::MIN), |(first, last), at| (first.min(at), last.max(at)));
        let (left, right) = (self.axis.share(now + by), self.axis.share(last + by));
        let name = phrase(cx, "runTimeline.upcoming", &[("lane", (&lane.name).into())]);
        let id = ElementId::from((id.clone(), "handle"));
        let own = focus(id.clone(), window, cx);
        let (look, hover) = (self.paint("rest", "handle"), self.paint("hover", "handle"));
        let grip = self.paint("rest", "grip").ink.unwrap_or_default();

        let carry = self.carry.clone();
        let dragging = carry.read(cx).from.is_some();
        let take = {
            let (carry, handle, lane) = (carry.clone(), own.handle.clone(), lane.id.clone());
            move |event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                window.prevent_default();
                handle.focus(window, cx);
                carry.update(cx, |carry, cx| {
                    *carry = Carry {
                        lane: lane.clone(),
                        from: Some(event.position),
                        at: event.position,
                        ..Default::default()
                    };
                    cx.notify();
                });
            }
        };
        let follow = {
            let (grain, span, width) = (self.grain, self.axis.to - self.axis.from, self.track);
            let (shift, lane) = (shift.clone(), lane.id.clone());
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    if !dragging {
                        return;
                    }
                    let moving = carry.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        let Some(from) = moving.read(cx).from.filter(|_| phase.capture()) else {
                            return;
                        };
                        if event.pressed_button != Some(MouseButton::Left) {
                            // it was let go where this window did not hear of it
                            put_back(&moving, cx);
                            return;
                        }
                        moving.update(cx, |carry, cx| {
                            let far = event.position.x - from.x;
                            carry.at = event.position;
                            carry.moved |= far.abs() >= px(SLACK);
                            if carry.moved {
                                let raw = f64::from(far / width) * span as f64;
                                carry.by = held_shift(raw, grain, now, first);
                            }
                            cx.notify();
                        });
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                        if !phase.capture() || carry.read(cx).from.is_none() {
                            return;
                        }
                        let by = put_back(&carry, cx);
                        if by != 0 {
                            let lane = lane.clone();
                            shift(&TimelineShift { lane, by }, window, cx);
                        }
                    });
                },
            )
        };
        let keys = {
            let (grain, step, lane, carry) = (self.grain, self.step, lane.id.clone(), self.carry.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let onward = match event.keystroke.key.as_str() {
                    "escape" if dragging => {
                        cx.stop_propagation();
                        put_back(&carry, cx);
                        return;
                    }
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                cx.stop_propagation();
                let by = onward * if event.keystroke.modifiers.shift { step } else { grain };
                if first + by > now {
                    let lane = lane.clone();
                    shift(&TimelineShift { lane, by }, window, cx);
                }
            }
        };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.clone())
            .track_focus(&own.handle.clone().tab_stop(true))
            .absolute()
            .top(px(4.0))
            .bottom(px(4.0))
            .left(relative(left))
            .w(self.track * (right - left).max(0.0) + px(8.0))
            .border_1()
            .border_dashed()
            .corner(&self.t, "control")
            .paint(look)
            .hover(|el| el.paint(hover))
            .cursor_grab()
            .occlude()
            .on_mouse_down(MouseButton::Left, take)
            .on_key_down(keys)
            .child(probe(name))
            .child(follow.absolute().size_0())
            .child(
                div()
                    .absolute()
                    .top(relative(0.5))
                    .mt(px(-7.0))
                    .left(px(2.0))
                    .child(icons::GRIP_VERTICAL.size(px(14.0)).ink(grip)),
            )
            .when_some(self.inset(&own, "handle"), |el, edge| el.child(edge))
    }

    /// How far the runs are carried, beside the pointer.
    fn card(&self, at: Point<Pixels>, by: i64, cx: &App) -> impl IntoElement + use<> {
        let t = &self.t;
        let words = phrase(cx, "runTimeline.by", &[("amount", shift_words(by).into())]);
        let card = div()
            .px(px(8.0))
            .py(px(4.0))
            .corner(t, "surface")
            .elevation(t, "pop")
            .paint(self.paint("rest", "card"))
            .text_color(t.color("card-foreground"))
            .code_role(t, TextRole::Help)
            .whitespace_nowrap()
            .child(probe(words.clone()))
            .child(words);
        let at = at + point(px(12.0), px(12.0));
        over_window(Layer::Popover, move |_, _, _| anchored().position(at).child(card))
    }
}

/// Lets go of what is carried, and says how far it had come.
fn put_back(carry: &Entity<Carry>, cx: &mut App) -> i64 {
    carry.update(cx, |carry, cx| {
        cx.notify();
        std::mem::take(carry).by
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 60 * MINUTE;

    #[test]
    fn a_shift_is_said_in_days_hours_and_minutes() {
        assert_eq!(shift_words(2 * HOUR), "+2h");
        assert_eq!(shift_words(-30 * HOUR), "-1d 6h");
        assert_eq!(shift_words(0), "+0m");
        assert_eq!(shift_words(24 * HOUR + 5 * MINUTE), "+1d 5m");
    }

    #[test]
    fn a_shift_snaps_and_stops_at_now() {
        let grain = 15 * MINUTE;
        assert_eq!(held_shift(20.0 * MINUTE as f64, grain, 0, HOUR), grain);
        assert_eq!(held_shift(-50.0 * MINUTE as f64, grain, 0, HOUR), -45 * MINUTE);
        assert_eq!(held_shift(-300.0 * MINUTE as f64, grain, 0, HOUR), -HOUR);
        assert_eq!(held_shift(-300.0 * MINUTE as f64, grain, 0, 50 * MINUTE), -45 * MINUTE);
    }

    #[test]
    fn runs_after_now_are_to_come() {
        let runs = [
            TimelineRun::new("a", 1),
            TimelineRun::new("b", 5),
            TimelineRun::new("c", 9),
        ];
        let lane = TimelineLane::new("l", "nightly-export", runs);
        assert_eq!(lane.upcoming(Some(4)).collect::<Vec<_>>(), [5, 9]);
        assert_eq!(lane.upcoming(None).count(), 0, "without a now nothing is");
    }
}

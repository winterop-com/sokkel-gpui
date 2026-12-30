//! Playback timeline (sokkel-design `parts/playback-timeline`): a period of time for playback. It
//! has a playhead that the user moves with a drag or the keys, a play button, and a button that
//! goes back to live.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, ElementId, KeyDownEvent, Pixels, Role, SharedString, Task, Window, canvas, div, fill,
    pattern_slash, point, prelude::*, px, relative, size,
};
use sokkel_gpui::dates::short_day;
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, DragAt, DragPhase, IconButton, PaintExt, TextExt, TextRole, TimeAxis, Tooltip,
    Zone, col, drag_area, focus, focus_outline, icons, locale, probe, ring, row, tokens, word,
};

/// How near the live edge a drag ends before it is live.
const LIVE_SNAP: Pixels = px(8.0);
/// How often playing moves the time on.
const FRAME: Duration = Duration::from_millis(250);
/// How many steps Page Up and Page Down move.
const PAGE: i64 = 10;
const STRIP: Pixels = px(32.0);
/// How far past the axis's ends a press is still on it: the playhead stands half over them.
const REACH: Pixels = px(8.0);

type Change = Rc<dyn Fn(&Option<i64>, &mut Window, &mut App)>;
type PlayingChange = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A playback timeline. Every time is in milliseconds since the epoch. The app holds the current
/// time.
#[derive(IntoElement)]
pub struct PlaybackTimeline {
    id: ElementId,
    from: i64,
    to: i64,
    live: i64,
    value: Option<i64>,
    playing: Option<bool>,
    rate: f64,
    step: i64,
    activity: Vec<f64>,
    label: Option<SharedString>,
    zone: Option<Zone>,
    change: Option<Change>,
    playing_change: Option<PlayingChange>,
}

impl PlaybackTimeline {
    pub fn new(id: impl Into<ElementId>, from: i64, to: i64) -> Self {
        Self {
            id: id.into(),
            from,
            to,
            live: to,
            value: None,
            playing: None,
            rate: 60.0,
            step: 60_000,
            activity: Vec::new(),
            label: None,
            zone: None,
            change: None,
            playing_change: None,
        }
    }

    /// The current time. `None` is live, which is also the default.
    pub fn value(mut self, value: impl Into<Option<i64>>) -> Self {
        self.value = value.into();
        self
    }

    /// The live edge, when it is not the end of the axis. There is no playback after it.
    pub fn live(mut self, live: i64) -> Self {
        self.live = live.min(self.to);
        self
    }

    /// Whether the timeline plays, when the app controls it. Without it, the timeline controls this
    /// itself.
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = Some(playing);
        self
    }

    /// The speed as a multiple of real time. At 60, one second plays one minute.
    pub fn rate(mut self, rate: f64) -> Self {
        self.rate = rate;
        self
    }

    /// The distance of one step. The default is one minute.
    pub fn step(mut self, step: Duration) -> Self {
        self.step = sokkel_gpui::millis(step);
        self
    }

    /// The counts for the axis, in bins of the same size.
    pub fn activity(mut self, counts: impl IntoIterator<Item = f64>) -> Self {
        self.activity = counts.into_iter().collect();
        self
    }

    /// The name of the content, for the name of the playhead.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The zone of the ticks and of the shown time. The default is the zone of the app.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Called with the new time after a drag, a step or during playback, and with `None` when it is
    /// live again.
    pub fn on_change(mut self, change: impl Fn(&Option<i64>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn on_playing_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.playing_change = Some(Rc::new(change));
        self
    }
}

/// The time under a point `x` along an axis `width` wide; `None` at the live edge or near it.
fn scrub_time(x: Pixels, width: Pixels, from: i64, to: i64, live: i64) -> Option<i64> {
    let span = (to - from).max(1) as f64;
    let live_at = width * ((live - from) as f64 / span) as f32;
    if x >= live_at - LIVE_SNAP {
        return None;
    }
    let share = f64::from((x / width.max(px(1.0))).clamp(0.0, 1.0));
    Some((from + (share * span).round() as i64).min(live))
}

/// The time a step from `value` lands on, held to the axis; `None` at the live edge.
fn step_time(value: Option<i64>, by: i64, from: i64, live: i64) -> Option<i64> {
    let next = value.unwrap_or(live) + by;
    (next < live).then_some(next.max(from))
}

/// `Nov 20, 12:30:00`, `20. nov., 12:30:00` in nb-NO.
fn readout(axis: &TimeAxis, at: i64, locale: &str) -> String {
    let seconds = (at + axis.zone.offset_at(at)).div_euclid(1000).rem_euclid(86_400);
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    format!("{}, {hour:02}:{minute:02}:{second:02}", short_day(axis.day(at), locale))
}

/// Playing, and what the last drawing gave to play with.
#[derive(Default)]
struct Play {
    /// Whether it plays, where the app does not hold it.
    own: bool,
    value: Option<i64>,
    live: i64,
    rate: f64,
    change: Option<Change>,
    playing_change: Option<PlayingChange>,
    running: Option<Task<()>>,
}

impl Play {
    fn set(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.own = on;
        cx.notify();
        if let Some(change) = self.playing_change.clone() {
            window.defer(cx, move |window, cx| change(&on, window, cx));
        }
    }

    fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.running = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let went_on = this.update_in(cx, |play, window, cx| play.advance(window, cx));
                if went_on.is_err() {
                    return;
                }
            }
        }));
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(value) = self.value else { return };
        let next = value + (FRAME.as_millis() as f64 * self.rate) as i64;
        let next = (next < self.live).then_some(next);
        if next.is_none() {
            self.set(false, window, cx);
        }
        if let Some(change) = self.change.clone() {
            window.defer(cx, move |window, cx| change(&next, window, cx));
        }
    }
}

impl RenderOnce for PlaybackTimeline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (from, to, live, value, step) = (self.from, self.to, self.live, self.value, self.step);
        let is_live = value.is_none();
        let shown = value.unwrap_or(live);
        let live_word = word(cx, "playbackTimeline.live");
        let axis = TimeAxis::new(from, to)
            .zone(self.zone.unwrap_or_else(|| sokkel_gpui::zone(cx)))
            .mark(live, live_word.clone());
        let said: SharedString = if is_live {
            live_word.clone()
        } else {
            readout(&axis, shown, locale(cx)).into()
        };
        let paint = |state: &str, piece: &str| t.paint(&format!("playback-timeline.base.{state}.{piece}"));

        let play = window.use_keyed_state((self.id.clone(), "play"), cx, |_, _| Play::default());
        let playing = !is_live && self.playing.unwrap_or(play.read(cx).own);
        play.update(cx, |play, cx| {
            play.value = value;
            play.live = live;
            play.rate = self.rate;
            play.change = self.change.clone();
            play.playing_change = self.playing_change.clone();
            if !playing {
                play.running = None;
            } else if play.running.is_none() {
                play.run(window, cx);
            }
        });
        let go: Change = {
            let (play, change) = (play.clone(), self.change.clone());
            Rc::new(move |next: &Option<i64>, window, cx| {
                if next.is_none() && playing {
                    play.update(cx, |play, cx| play.set(false, window, cx));
                }
                if *next != value
                    && let Some(change) = &change
                {
                    change(next, window, cx);
                }
            })
        };
        let stepping = |by: i64| {
            let go = go.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                go(&step_time(value, by, from, live), window, cx);
            }
        };

        let (play_icon, play_word) = if playing {
            (icons::PAUSE, "playbackTimeline.pause")
        } else {
            (icons::PLAY, "playbackTimeline.play")
        };
        let to_live = go.clone();
        let bar = row()
            .min_w_0()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .border_b_1()
            .border_color(paint("rest", "bar").rule.unwrap_or_default())
            .child(
                IconButton::new(
                    (self.id.clone(), "back"),
                    icons::STEP_BACK,
                    word(cx, "playbackTimeline.stepBack"),
                )
                .on_click(stepping(-step)),
            )
            .child(
                IconButton::new((self.id.clone(), "play"), play_icon, word(cx, play_word))
                    .disabled(is_live)
                    .on_click(move |_, window, cx| {
                        play.update(cx, |play, cx| play.set(!playing, window, cx));
                    }),
            )
            .child(
                IconButton::new(
                    (self.id.clone(), "forward"),
                    icons::STEP_FORWARD,
                    word(cx, "playbackTimeline.stepForward"),
                )
                .disabled(is_live)
                .on_click(stepping(step)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(px(4.0))
                    .code_role(&t, TextRole::Help)
                    .paint(paint(if is_live { "live" } else { "rest" }, "readout"))
                    .child(said.clone()),
            )
            .child(
                Button::new((self.id.clone(), "live"), live_word)
                    .size(ControlSize::Sm)
                    .variant(if is_live {
                        ButtonVariant::Ghost
                    } else {
                        ButtonVariant::Outline
                    })
                    .pressed(is_live)
                    .dot(t.color(if is_live { "good" } else { "faint" }), is_live)
                    .when(!is_live, |b| {
                        b.tooltip(Tooltip::new(word(cx, "playbackTimeline.goLive")))
                    })
                    .on_click(move |_, window, cx| to_live(&None, window, cx)),
            );

        let own = focus((self.id.clone(), "head"), window, cx);
        let head = own.handle.clone();
        let scrub = go.clone();
        let presses = drag_area(
            (self.id.clone(), "scrub"),
            window,
            cx,
            move |at: &DragAt, window, cx| {
                if at.phase == DragPhase::Start {
                    window.focus(&head, cx);
                    window.prevent_default();
                }
                if at.phase != DragPhase::End {
                    let x = at.position.x - at.bounds.left() - REACH;
                    let width = at.bounds.size.width - REACH * 2.0;
                    scrub(&scrub_time(x, width, from, to, live), window, cx);
                }
            },
        );
        let name = self.label.unwrap_or_else(|| word(cx, "playbackTimeline.position"));
        let look = paint(if is_live { "live" } else { "rest" }, "playhead").ground;
        let ground = look.unwrap_or_else(|| t.color("foreground"));
        let ticked = axis.clone();
        let playhead = div()
            .id((self.id.clone(), "head"))
            .role(Role::Slider)
            .aria_label(name.clone())
            .aria_min_numeric_value(from as f64)
            .aria_max_numeric_value(live as f64)
            .aria_numeric_value(shown as f64)
            .aria_value(said)
            .track_focus(&own.handle.clone().tab_stop(true))
            .cursor_ew_resize()
            .absolute()
            .top_0()
            .left(relative(axis.share(shown)))
            .ml(px(-6.0))
            .w(px(12.0))
            .h(STRIP)
            .child(div().absolute().top_0().bottom_0().left(px(5.0)).w(px(2.0)).bg(ground))
            .child(
                div()
                    .absolute()
                    .top(px(-5.0))
                    .left_0()
                    .size(px(14.0))
                    .ml(px(-1.0))
                    .rounded_full()
                    .border_2()
                    .border_color(t.color("card"))
                    .bg(ground),
            )
            .when(own.visible, |head| {
                let line = paint("focus", "playhead").outline.unwrap_or_else(|| focus_outline(&t));
                head.child(ring(line, t.radius("mini"), px(0.0)))
            })
            .child(probe(name));

        let (played, ahead) = (paint("rest", "barPlayed").ground, paint("rest", "barAhead").ground);
        let (counts, hatch) = (self.activity, t.color("border"));
        let bars_axis = axis.clone();
        let bars = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let width = bounds.size.width;
                let past = bounds.left() + width * bars_axis.share(live);
                if live < to {
                    let beyond = Bounds::from_corners(point(past, bounds.top()), bounds.bottom_right());
                    window.paint_quad(fill(beyond, pattern_slash(hatch, 1.0, 5.0)));
                }
                let tallest = counts.iter().copied().filter(|c| c.is_finite()).fold(1.0, f64::max);
                let bin = width / counts.len().max(1) as f32;
                for (nth, count) in counts.iter().enumerate() {
                    let tall = bounds.size.height * (count.clamp(0.0, tallest) / tallest) as f32;
                    let starts = from + (to - from) * nth as i64 / counts.len() as i64;
                    let at = point(bounds.left() + bin * (nth as f32 + 0.1), bounds.bottom() - tall);
                    let ground = if starts <= shown { played } else { ahead };
                    window.paint_quad(fill(Bounds::new(at, size(bin * 0.8, tall)), ground.unwrap_or_default()));
                }
            },
        )
        .absolute()
        .inset_0();
        let timeline = div()
            .relative()
            .cursor_pointer()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                // a tick is as wide as the axis is drawn, near enough to what it was last
                let tick = ticked.ticks(window.viewport_size().width.min(px(640.0))).0;
                let by = if event.keystroke.modifiers.shift { tick } else { step };
                let next = match event.keystroke.key.as_str() {
                    "left" | "down" => step_time(value, -by, from, live),
                    "right" | "up" => step_time(value, by, from, live),
                    "pagedown" => step_time(value, -by * PAGE, from, live),
                    "pageup" => step_time(value, by * PAGE, from, live),
                    "home" => Some(from),
                    "end" => None,
                    _ => return,
                };
                cx.stop_propagation();
                go(&next, window, cx);
            })
            .child(
                div()
                    .relative()
                    .h(STRIP)
                    .corner(&t, "mini")
                    .paint(paint("rest", "strip"))
                    .child(bars)
                    .child(axis.grid()),
            )
            .child(axis.labels())
            .child(div().absolute().inset_0().left(-REACH).right(-REACH).child(presses))
            .child(playhead);
        col()
            .min_w_0()
            .w_full()
            .corner(&t, "surface")
            .border_1()
            .paint(paint("rest", "container"))
            .child(bar)
            .child(div().px(px(12.0)).pt(px(8.0)).child(timeline))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrub_near_the_live_edge_is_live() {
        let at = |x: f32| scrub_time(px(x), px(100.0), 0, 1000, 1000);
        assert_eq!(at(50.0), Some(500));
        assert_eq!(at(93.0), None);
        assert_eq!(at(-5.0), Some(0));
    }

    #[test]
    fn a_step_is_held_to_the_axis_and_live_past_it() {
        assert_eq!(step_time(None, -60, 0, 1000), Some(940));
        assert_eq!(step_time(Some(950), 60, 0, 1000), None);
        assert_eq!(step_time(Some(30), -60, 0, 1000), Some(0));
    }

    #[test]
    fn the_readout_says_the_day_and_the_time() {
        let axis = TimeAxis::new(0, 1);
        let said = |locale: &str| readout(&axis, 1_795_177_800_000, locale);
        assert_eq!(said("en-US"), "Nov 20, 12:30:00");
        assert_eq!(said("nb-NO"), "20. nov., 12:30:00");
    }
}

//! Detection timeline (sokkel-design `parts/detection-timeline`): the times in a video when things
//! were seen. It has a lane for each kind of thing, a playhead at the current moment, and the time
//! along the bottom.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, KeyDownEvent, Pixels, Role, SharedString, Window, canvas, div, prelude::*, px, relative,
};
use sokkel_gpui::detections::{DetectionSpan, detection_color};
use sokkel_gpui::{
    DragAt, DragPhase, PaintExt, TextExt, TextRole, TrackAffiliation, Weight, col, drag_area, focus, focus_outline,
    phrase, probe, ring, row, tokens, word,
};

use crate::format_length;
use crate::video_follow::name_of;

/// How many steps Page Up and Page Down move.
const PAGE: f64 = 10.0;

/// A period when something was seen, in seconds of the video.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineSpan {
    pub id: String,
    pub label: Option<String>,
    pub affiliation: Option<TrackAffiliation>,
    pub start: f64,
    pub end: f64,
    /// Whether it needs attention. It is then in the lane for alerts.
    pub alert: bool,
}

impl From<DetectionSpan> for TimelineSpan {
    fn from(span: DetectionSpan) -> Self {
        Self {
            id: span.id,
            label: span.label,
            affiliation: span.affiliation,
            start: span.start,
            end: span.end,
            alert: false,
        }
    }
}

type Seek = Rc<dyn Fn(&f64, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DetectionTimeline {
    id: ElementId,
    spans: Vec<TimelineSpan>,
    duration: f64,
    time: Option<f64>,
    step: f64,
    labels: Option<Vec<String>>,
    seek: Option<Seek>,
}

impl DetectionTimeline {
    pub fn new(id: impl Into<ElementId>, spans: impl IntoIterator<Item = TimelineSpan>) -> Self {
        Self {
            id: id.into(),
            spans: spans.into_iter().collect(),
            duration: 0.0,
            time: None,
            step: 1.0,
            labels: None,
            seek: None,
        }
    }

    /// The length of the video, in seconds. Until it is known, there is no seek and no time shows.
    pub fn duration(mut self, seconds: f64) -> Self {
        self.duration = seconds;
        self
    }

    /// The current moment, in seconds.
    pub fn time(mut self, time: impl Into<Option<f64>>) -> Self {
        self.time = time.into();
        self
    }

    /// The distance that an arrow key moves the playhead, in seconds.
    pub fn step(mut self, seconds: f64) -> Self {
        self.step = seconds;
        self
    }

    /// The labels that have a lane, in this order. The default is all labels, in the order in which
    /// they are first seen.
    pub fn labels(mut self, labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.labels = Some(labels.into_iter().map(Into::into).collect());
        self
    }

    /// Makes the spans buttons that seek to their start. A press on a lane seeks to that moment,
    /// and the playhead is a slider for the keys.
    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.seek = Some(Rc::new(seek));
        self
    }
}

/// The steps the axis's ticks are placed at, in seconds: ones a reader counts in.
const STEPS: [f64; 17] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10_800.0, 21_600.0,
    43_200.0,
];

const DAY: f64 = 86_400.0;

/// The step between ticks, no more than six of them over the length.
fn tick_step(length: f64) -> f64 {
    let whole_days = || (length / 6.0 / DAY).ceil() * DAY;
    STEPS
        .into_iter()
        .find(|step| length / step <= 6.0)
        .unwrap_or_else(whole_days)
}

/// The lanes, the alerts' first: each its label and its spans, `None` for the alerts.
fn lanes<'a>(spans: &'a [TimelineSpan], labels: Option<&[String]>) -> Vec<(Option<String>, Vec<&'a TimelineSpan>)> {
    let label = |span: &TimelineSpan| span.label.clone().unwrap_or_default();
    let kinds = labels.map(<[String]>::to_vec).unwrap_or_else(|| {
        let mut kinds: Vec<String> = Vec::new();
        for span in spans {
            if !kinds.contains(&label(span)) {
                kinds.push(label(span));
            }
        }
        kinds
    });
    let alerts: Vec<_> = spans.iter().filter(|span| span.alert).collect();
    let mut lanes = Vec::new();
    if !alerts.is_empty() {
        lanes.push((None, alerts));
    }
    lanes.extend(kinds.into_iter().map(|kind| {
        let own = spans.iter().filter(|span| !span.alert && label(span) == kind).collect();
        (Some(kind), own)
    }));
    lanes
}

/// Where a key moves the playhead to.
fn key_moves(event: &KeyDownEvent, shown: f64, step: f64, tick: f64, length: f64) -> Option<f64> {
    let by = if event.keystroke.modifiers.shift { tick } else { step };
    let next = match event.keystroke.key.as_str() {
        "left" | "down" => shown - by,
        "right" | "up" => shown + by,
        "pagedown" => shown - by * PAGE,
        "pageup" => shown + by * PAGE,
        "home" => 0.0,
        "end" => length,
        _ => return None,
    };
    Some(next.clamp(0.0, length))
}

impl RenderOnce for DetectionTimeline {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let known = self.duration > 0.0 && self.duration.is_finite();
        self.seek = self.seek.filter(|_| known);
        self.time = self.time.filter(|time| time.is_finite());
        let length = self.length();
        let share = move |seconds: f64| (seconds / length).clamp(0.0, 1.0) as f32;
        let tick = tick_step(length);
        let shown = self.time.unwrap_or(0.0).clamp(0.0, length);
        let own = focus((self.id.clone(), "head"), window, cx);
        let radius = t.radius("mini");
        let finger = t.phone && self.seek.is_some();
        let height = if finger { t.length("spacing-finger") } else { px(20.0) };
        let gap = if finger { px(0.0) } else { px(4.0) };
        let lanes = lanes(&self.spans, self.labels.as_deref());
        let paint = |state: &str, piece: &str| t.paint(&format!("detection-timeline.base.{state}.{piece}"));

        let names = lanes.iter().map(|(label, _)| {
            let name = match label {
                Some(label) => SharedString::from(label.clone()),
                None => word(cx, "detectionTimeline.alerts"),
            };
            row()
                .h(height)
                .text_color(t.color("muted-foreground"))
                .when(label.is_none(), |n| {
                    n.text_color(t.color("critical-ink")).weight(&t, Weight::Medium)
                })
                .child(div().min_w_0().truncate().child(name))
        });
        let names = col().flex_none().max_w(relative(0.4)).gap(gap).children(names);

        let mut tracks = Vec::new();
        for (nth, (_, spans)) in lanes.iter().enumerate() {
            let spans: Vec<_> = spans
                .iter()
                .enumerate()
                .map(|(place, span)| self.span((nth, place), span, &t, window, cx))
                .collect();
            let head = self.time.map(|time| {
                div()
                    .absolute()
                    .top(px(-2.0))
                    .bottom(px(-2.0))
                    .left(relative(share(time)))
                    .ml(px(-1.0))
                    .w(px(2.0))
                    .rounded_full()
                    .paint(paint("rest", "playhead"))
            });
            tracks.push(
                row().h(height).child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(20.0))
                        .rounded(radius)
                        .paint(paint("rest", "lane"))
                        .children(spans)
                        .children(head),
                ),
            );
        }

        // the lanes' box as last drawn, by which the playhead's own drag is read too
        let lanes_box = window.use_keyed_state((self.id.clone(), "box"), cx, |_, _| {
            Rc::new(Cell::new(Bounds::default()))
        });
        let lanes_box = lanes_box.read(cx).clone();
        let scrub = self.seek.clone().map(|seek| {
            let (head, lanes_box) = (own.handle.clone(), lanes_box.clone());
            Rc::new(move |at: &DragAt, window: &mut Window, cx: &mut App| {
                if at.phase == DragPhase::Start {
                    window.focus(&head, cx);
                    window.prevent_default();
                }
                if at.phase != DragPhase::End {
                    let lanes: Bounds<Pixels> = lanes_box.get();
                    let share = (at.position.x - lanes.left()) / lanes.size.width.max(px(1.0));
                    seek(&(f64::from(share.clamp(0.0, 1.0)) * length), window, cx);
                }
            })
        });
        // under the spans, which take their own presses
        let presses = scrub.clone().map(|scrub| {
            drag_area((self.id.clone(), "scrub"), window, cx, move |at, window, cx| {
                scrub(at, window, cx)
            })
        });
        let slider = self
            .seek
            .clone()
            .zip(scrub)
            .filter(|_| !lanes.is_empty())
            .map(|(seek, scrub)| {
                let (step, name) = (self.step, word(cx, "detectionTimeline.position"));
                let drags = drag_area((self.id.clone(), "drag"), window, cx, move |at, window, cx| {
                    scrub(at, window, cx)
                });
                div()
                    .id((self.id.clone(), "head"))
                    .role(Role::Slider)
                    .aria_label(name.clone())
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(length)
                    .aria_numeric_value(shown)
                    .aria_value(format_length(shown))
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_key_down(move |event, window, cx| {
                        if let Some(next) = key_moves(event, shown, step, tick, length) {
                            cx.stop_propagation();
                            seek(&next, window, cx);
                        }
                    })
                    // it takes the press from a span under it
                    .occlude()
                    .cursor_ew_resize()
                    .absolute()
                    .top(if finger { px(10.0) } else { px(-2.0) })
                    .bottom(if finger { px(10.0) } else { px(-2.0) })
                    .left(relative(share(shown)))
                    .ml(px(-6.0))
                    .w(px(12.0))
                    .child(drags)
                    .when(own.visible, |s| {
                        let line = paint("focus", "playhead").outline.unwrap_or_else(|| focus_outline(&t));
                        s.child(ring(line, radius, px(0.0)))
                    })
                    .child(probe(name))
            });
        let measured = canvas(move |bounds, _, _| lanes_box.set(bounds), |_, _, _, _| ())
            .absolute()
            .inset_0();
        let count = if known { (length / tick) as usize + 1 } else { 0 };
        let ticks = (0..count).map(|nth| {
            let at = nth as f64 * tick;
            let stands = share(at);
            row()
                .absolute()
                .left(relative(stands))
                .w_0()
                .map(|label| {
                    if nth == 0 {
                        label
                    } else if stands > 0.97 {
                        label.justify_end()
                    } else {
                        label.justify_center()
                    }
                })
                .child(div().flex_none().whitespace_nowrap().child(format_length(at)))
        });
        row()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(word(cx, "detectionTimeline.timeline"))
            .w_full()
            .items_start()
            .gap(px(12.0))
            .text_role(&t, TextRole::Xs)
            .child(names)
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        div()
                            .relative()
                            .when(self.seek.is_some(), |lanes| lanes.cursor_pointer())
                            .child(measured)
                            .children(presses)
                            .child(col().gap(gap).children(tracks))
                            .children(slider),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(16.0))
                            .text_role(&t, TextRole::TwoXs)
                            .tabular()
                            .text_color(t.color("muted-foreground"))
                            .children(ticks),
                    ),
            )
    }
}

impl DetectionTimeline {
    /// How long the axis is.
    fn length(&self) -> f64 {
        if self.duration > 0.0 && self.duration.is_finite() {
            self.duration
        } else {
            1.0
        }
    }

    fn span(
        &self,
        (lane, nth): (usize, usize),
        span: &TimelineSpan,
        t: &sokkel_gpui::Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let length = self.length();
        let share = |seconds: f64| (seconds / length).clamp(0.0, 1.0) as f32;
        let color = if span.alert {
            t.color("critical")
        } else {
            detection_color(t, span.affiliation)
        };
        let radius = t.radius("mini");
        let id = ElementId::from((self.id.clone(), SharedString::from(format!("{lane}-{nth}"))));
        let own = focus(id.clone(), window, cx);
        let name = phrase(
            cx,
            "detectionTimeline.seek",
            &[
                ("name", name_of(span.label.as_deref(), &span.id).into()),
                ("time", format_length(span.start).into()),
            ],
        );
        let start = span.start;
        div()
            .id(id)
            .absolute()
            .top(px(4.0))
            .bottom(px(4.0))
            .left(relative(share(span.start)))
            .w(relative(share(span.end) - share(span.start)))
            .min_w(px(4.0))
            .rounded(radius)
            .bg(color)
            .opacity(0.85)
            .when_some(self.seek.clone(), |s, seek| {
                s.role(Role::Button)
                    .aria_label(name.clone())
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .occlude()
                    .cursor_pointer()
                    .hover(|s| s.opacity(1.0))
                    .on_click(move |_, window, cx| seek(&start, window, cx))
                    .when(own.visible, |s| s.child(ring(focus_outline(t), radius, px(0.0))))
                    .child(probe(name))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(id: &str, label: &str, alert: bool) -> TimelineSpan {
        TimelineSpan {
            id: id.into(),
            label: Some(label.into()),
            affiliation: None,
            start: 0.0,
            end: 1.0,
            alert,
        }
    }

    #[test]
    fn alerts_come_first_then_each_label_as_first_seen() {
        let spans = [
            span("a", "person", false),
            span("b", "vehicle", false),
            span("c", "person", true),
        ];
        let names = |labels: Option<&[String]>| -> Vec<(Option<String>, usize)> {
            lanes(&spans, labels)
                .into_iter()
                .map(|(name, own)| (name, own.len()))
                .collect()
        };
        assert_eq!(
            names(None),
            [(None, 1), (Some("person".into()), 1), (Some("vehicle".into()), 1)]
        );
        assert_eq!(
            names(Some(&["vehicle".into()])),
            [(None, 1), (Some("vehicle".into()), 1)]
        );
    }

    #[test]
    fn about_six_ticks() {
        assert_eq!(tick_step(12.0), 2.0);
        assert_eq!(tick_step(95.0), 30.0);
        assert_eq!(tick_step(50_000.0), 10_800.0);
        for days in [1.0, 30.0, 1e12] {
            let ticks = days * DAY / tick_step(days * DAY);
            assert!((1.0..=6.0).contains(&ticks), "{ticks} over {days} days");
        }
    }
}

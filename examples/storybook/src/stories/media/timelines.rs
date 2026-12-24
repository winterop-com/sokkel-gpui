use gpui::{AnyView, App, Context, Render, Window, prelude::*};
use sokkel_gpui::col;
use sokkel_gpui_media::PlaybackTimeline;

use crate::{Story, still};

const HOUR: i64 = 3_600_000;
/// 2026-12-03 14:30 UTC, the stories' now.
const NOW: i64 = 1_796_308_200_000;

/// How busy a camera was, a count for each stretch of the axis.
fn activity(bins: usize) -> Vec<f64> {
    let count = |nth: usize| {
        let x = nth as f64;
        ((x * 0.31).sin() * 4.0 + (x * 0.11).cos() * 5.0 + 4.0).max(0.0).round()
    };
    (0..bins).map(count).collect()
}

struct Playback {
    value: Option<i64>,
}

impl Render for Playback {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hear = cx.listener(|this, value: &Option<i64>, _, cx| {
            this.value = *value;
            cx.notify();
        });
        crate::page().child(
            PlaybackTimeline::new("gate", NOW - 6 * HOUR, NOW)
                .value(self.value)
                .activity(activity(72))
                .label("Harbor gate")
                .on_change(hear),
        )
    }
}

fn states(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let past = NOW - 2 * HOUR - 754_000;
    col()
        .w_full()
        .gap(gpui::px(16.0))
        .child(
            PlaybackTimeline::new("live", NOW - 6 * HOUR, NOW)
                .activity(activity(72))
                .on_change(|_, _, _| {}),
        )
        .child(
            PlaybackTimeline::new("past", NOW - 6 * HOUR, NOW)
                .value(past)
                .activity(activity(72))
                .playing(true)
                .on_change(|_, _, _| {}),
        )
        .child(
            PlaybackTimeline::new("days", NOW - 72 * HOUR, NOW + 12 * HOUR)
                .value(NOW - 30 * HOUR)
                .live(NOW)
                .activity(activity(96))
                .on_change(|_, _, _| {}),
        )
}

fn playback(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Playback { value: None }).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Playback timeline", "states", (720.0, 460.0), |_, cx| still(cx, states)),
        Story::new("Playback timeline", "held", (560.0, 170.0), playback)
            .light_only()
            .act("scrubbed", |s| {
                let at = s.find("Harbor gate");
                s.drag(at.center(), at.center() - gpui::point(gpui::px(200.0), gpui::px(0.0)));
            })
            .act("stepped", |s| s.keys("tab tab tab shift-left left")),
        Story::new("Playback timeline", "narrow", (320.0, 170.0), |_, cx| {
            still(cx, |_, _| {
                PlaybackTimeline::new("narrow", NOW - 6 * HOUR, NOW)
                    .value(NOW - 3 * HOUR)
                    .activity(activity(36))
            })
        })
        .light_only(),
    ]
}

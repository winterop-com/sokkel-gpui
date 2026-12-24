use std::time::Duration;

use gpui::{App, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{TextExt, TextRole, Weight, col, row, tokens};
use sokkel_gpui_media::{Artwork, SoundEffect, SoundKind, SoundRamp, SoundRampBy, SoundVisualizer};

use crate::{Stage, Story, still};

/// A chorus: loud at the bottom, thinner toward the top.
fn levels() -> Vec<f32> {
    let level = |band: usize| {
        let place = band as f32 / 63.0;
        let fall = 0.95 - 0.6 * place;
        (fall * (0.55 + 0.45 * (band as f32 * 0.9).sin()) * (0.8 + 0.2 * (band as f32 * 2.7).cos())).clamp(0.04, 1.0)
    };
    (0..64).map(level).collect()
}

fn samples() -> Vec<f32> {
    let sample = |at: usize| {
        let turn = at as f32 / 480.0 * std::f32::consts::TAU;
        0.5 * (turn * 3.0).sin() + 0.25 * (turn * 11.0).sin() + 0.12 * (turn * 29.0).sin()
    };
    (0..480).map(sample).collect()
}

/// A moment of what plays.
pub fn sound() -> SoundVisualizer {
    SoundVisualizer::new().levels(levels()).wave(samples())
}

/// Pictures side by side under their names, three to a line.
fn sheet(
    window: &mut Window,
    cx: &mut App,
    pictures: Vec<(&'static str, SoundVisualizer)>,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let pictures = pictures.into_iter().enumerate().map(|(nth, (name, picture))| {
        let name = SharedString::from(name);
        col()
            .id(nth)
            .gap(px(6.0))
            .child(
                div()
                    .text_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .child(name),
            )
            .child(div().w(px(260.0)).h(px(120.0)).child(picture))
    });
    row()
        .flex_wrap()
        .items_start()
        .gap(px(20.0))
        .p(px(20.0))
        .children(pictures.collect::<Vec<_>>())
}

fn kinds(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let kind = |kind| sound().kind(kind);
    let title = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_role(&tokens(window, cx), TextRole::Page)
        .weight(&tokens(window, cx), Weight::Semibold)
        .child("Low Tide");
    sheet(
        window,
        cx,
        vec![
            ("Spectrum", sound()),
            ("Area", kind(SoundKind::Area)),
            ("Wave", kind(SoundKind::Wave)),
            ("Ring", kind(SoundKind::Ring)),
            (
                "Ring round a cover",
                kind(SoundKind::Ring).middle(|side, _, _| Artwork::new("tides").rounded(side / 2.0)),
            ),
            ("Centered bars", sound().centered().bar_width(px(4.0))),
            ("Centered area", kind(SoundKind::Area).centered()),
            ("Behind a title", sound().backdrop().child(title)),
            ("At rest", SoundVisualizer::new()),
        ],
    )
}

fn colors(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let kind = |kind| sound().kind(kind);
    sheet(
        window,
        cx,
        vec![
            ("Heat by height", sound().ramp(SoundRamp::heat())),
            (
                "Cool by level",
                sound().ramp(SoundRamp::cool()).ramp_by(SoundRampBy::Level),
            ),
            ("Lagoon over its reflection", sound().ramp(SoundRamp::lagoon()).mirror()),
            ("Lagoon area", kind(SoundKind::Area).ramp(SoundRamp::lagoon())),
            (
                "Mirrored area",
                kind(SoundKind::Area).ramp(SoundRamp::primary()).mirror(),
            ),
            ("Cool wave", kind(SoundKind::Wave).ramp(SoundRamp::cool())),
            ("Cool ring", kind(SoundKind::Ring).ramp(SoundRamp::cool())),
            (
                "Glowing bars",
                sound().ramp(SoundRamp::heat()).effect(SoundEffect::Glow),
            ),
            ("Glowing wave", kind(SoundKind::Wave).effect(SoundEffect::Glow)),
        ],
    )
}

/// The effects, which stand still while motion is off, in a window where it is on.
fn effects(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let glow = |kind| sound().kind(kind).effect(SoundEffect::Glow);
    sheet(
        window,
        cx,
        vec![
            ("Bars", glow(SoundKind::Spectrum).ramp(SoundRamp::heat())),
            ("Area", glow(SoundKind::Area)),
            ("Wave", glow(SoundKind::Wave).ramp(SoundRamp::cool())),
            ("Ring", glow(SoundKind::Ring)),
        ],
    )
}

fn moving(stage: &mut Stage) {
    stage.update(|_, cx| {
        let moving = sokkel_gpui::Appearance {
            motion: sokkel_gpui::Motion::On,
            ..sokkel_gpui::appearance(cx).clone()
        };
        sokkel_gpui::set_appearance(moving, cx)
    });
    stage.advance(Duration::from_millis(50));
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Sound visualizer", "kinds", (920.0, 540.0), |_, cx| still(cx, kinds)),
        Story::new("Sound visualizer", "colors", (920.0, 540.0), |_, cx| still(cx, colors)),
        Story::new("Sound visualizer", "glow", (640.0, 380.0), |_, cx| still(cx, effects)).act("lit", moving),
    ]
}

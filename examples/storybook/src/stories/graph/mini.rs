//! Pipelines drawn small, in a list and as previews.

use std::time::Duration;

use gpui::{Div, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::{PaintExt, TextExt, TextRole, col, row, tokens};
use sokkel_gpui_graph::{GraphDirection, MiniAlign, MiniGraph, MiniGraphStep, MiniScale};

use super::data::{edited, failed, fan_out, large, long_chain, nightly_export, running};
use crate::{Story, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Mini graph", "Runs", (760.0, 330.0), |_, cx| still(cx, list)).act("pointed", |stage| {
            stage.hover("Split by region: running");
            stage.advance(Duration::from_secs(1));
        }),
        Story::new("Mini graph", "Previews", (900.0, 420.0), |_, cx| still(cx, previews)),
    ]
}

fn small<S>(steps: &[S]) -> Vec<MiniGraphStep>
where
    for<'a> MiniGraphStep: From<&'a S>,
{
    steps.iter().map(MiniGraphStep::from).collect()
}

/// A row for each run, all at one scale, so a longer strip is a longer pipeline.
fn list(window: &mut Window, cx: &mut gpui::App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let runs = [
        ("nightly-export", small(&running())),
        ("nightly-export", small(&failed())),
        ("import-orders", small(&fan_out())),
        ("archive-orders", small(&long_chain())),
        ("rebuild-index", small(&large())),
        ("send-digest", vec![MiniGraphStep::new("send").status("queued")]),
    ];
    let rows = runs.into_iter().enumerate().map(|(nth, (name, steps))| {
        let graph = MiniGraph::new(("run", nth), steps)
            .label(name)
            .scale(MiniScale::Natural)
            .align(MiniAlign::Start);
        row()
            .w_full()
            .gap(px(16.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(t.color("border"))
            .child(div().flex_none().w(px(128.0)).text_role(&t, TextRole::Sm).child(name))
            .child(div().flex_1().min_w_0().child(graph))
    });
    col().w_full().children(rows)
}

/// Each fills its card: running down, with a source, and with the edges other paths imply left out.
fn previews(window: &mut Window, cx: &mut gpui::App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let all = |steps: Vec<MiniGraphStep>| {
        // the last also needs every step before it
        let codes = ["fetch-orders", "fetch-inventory", "transform", "validate", "upload"];
        let mut steps = steps;
        steps[5] = MiniGraphStep::new("send-digest").needs(codes);
        steps
    };
    let card = |name: &'static str, graph: MiniGraph| -> Div {
        col()
            .w(px(260.0))
            .p(px(12.0))
            .gap(px(8.0))
            .border_1()
            .border_color(t.color("border"))
            .corner(&t, "surface")
            .bg(t.color("card"))
            .child(graph.height(px(110.0)).label(name))
            .child(div().text_role(&t, TextRole::Help).child(name))
    };
    let steps = || small(&nightly_export());
    row().flex_wrap().items_start().gap(px(16.0)).children([
        card("Filling its box", MiniGraph::new("fill", steps())),
        card(
            "Running down",
            MiniGraph::new("down", steps()).direction(GraphDirection::Down),
        ),
        card("From a source", MiniGraph::new("source", small(&edited()))),
        card("Needs every step", MiniGraph::new("every", all(steps()))),
        card("The same, reduced", MiniGraph::new("reduced", all(steps())).reduce()),
        card("Out for a run", MiniGraph::new("run", small(&failed()))),
    ])
}

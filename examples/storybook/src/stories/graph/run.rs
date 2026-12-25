use std::time::Duration;

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, prelude::*};
use sokkel_gpui_graph::{GraphDirection, GraphFrame, GraphOptioned, RunGraph, RunStep};

use super::data::{every_state, failed, fan_out, running};
use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Run graph", "Running", (1100.0, 330.0), |_, cx| Run::view(running, cx))
            .act("pressed", |stage| stage.click("validate, schema, queued")),
        Story::new("Run graph", "Failed", (1100.0, 330.0), |_, cx| Run::view(failed, cx)),
        Story::new("Run graph", "Fan-out", (1240.0, 360.0), |_, cx| Run::view(fan_out, cx)).act("hint", |stage| {
            stage.hover("Split by region, split · python, running, 12 s");
            stage.advance(Duration::from_secs(1));
        }),
        Story::new("Run graph", "States", (420.0, 760.0), |_, cx| {
            still(cx, |_, _| {
                RunGraph::new("states", every_state()).direction(GraphDirection::Right)
            })
        }),
        Story::new("Run graph", "Narrow", (420.0, 700.0), |_, cx| Run::view(running, cx)).light_only(),
        Story::new("Run graph", "Low", (360.0, 170.0), |_, cx| {
            still(cx, |_, _| {
                RunGraph::new("low", running()).direction(GraphDirection::Right)
            })
        })
        .light_only()
        .phone(),
    ]
}

/// A run in a fitted frame whose pressed step is chosen.
struct Run {
    steps: fn() -> Vec<RunStep>,
    selected: Option<SharedString>,
}

impl Run {
    fn view(steps: fn() -> Vec<RunStep>, cx: &mut App) -> AnyView {
        cx.new(|_| Self { steps, selected: None }).into()
    }
}

impl Render for Run {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let graph = RunGraph::new("run", (self.steps)())
            .frame(GraphFrame::Fitted)
            .label("nightly-export run")
            .selected(self.selected.clone())
            .on_select(cx.listener(|this, step: &Option<SharedString>, _, cx| {
                this.selected = step.clone();
                cx.notify();
            }));
        page().child(graph)
    }
}

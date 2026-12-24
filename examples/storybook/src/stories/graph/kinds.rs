//! Graphs of other kinds: a lineage, a state machine, a graph cut into rows, and the app's own
//! buttons among the canvas's.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, prelude::*};
use sokkel_gpui::{MenuItem, icons};
use sokkel_gpui_graph::{
    DependencyGraph, GraphControlButton, GraphDirection, GraphNodeWords, GraphOptioned, LineageNode, MachineState,
    MachineTransition, PipelineGraph, StateMachine,
};

use super::data::{long_chain, nightly_export, wide};
use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Dependency graph", "Lineage", (1100.0, 360.0), |_, cx| {
            Lineage::view(cx)
        })
        .act("chosen", |stage| stage.click("Orders by day, orders_daily · table")),
        Story::new("State machine", "Run", (1100.0, 360.0), |_, cx| {
            still(cx, |_, _| machine())
        }),
        Story::new("Pipeline graph", "Rows", (900.0, 560.0), |_, cx| {
            still(cx, |_, _| {
                PipelineGraph::new("steps", long_chain())
                    .label("archive-orders steps")
                    .wrap_to_canvas()
            })
        }),
        Story::new("Pipeline graph", "Rows of a width", (1100.0, 760.0), |_, cx| {
            still(cx, |_, _| {
                PipelineGraph::new("steps", long_chain())
                    .label("archive-orders steps")
                    .wrap_width(560.0)
            })
        })
        .light_only(),
        Story::new("Pipeline graph", "Cut ranks", (420.0, 560.0), |_, cx| {
            still(cx, |_, _| {
                PipelineGraph::new("steps", wide())
                    .label("sync-inventory steps")
                    .direction(GraphDirection::Down)
                    .wrap_to_canvas()
            })
        })
        .light_only(),
        Story::new("Graph canvas", "Own buttons", (760.0, 330.0), |_, cx| {
            still(cx, |_, _| own_buttons(nightly_export()))
        })
        .act("menu", |stage| stage.click("Export")),
        Story::new("Graph canvas", "Own buttons alone", (480.0, 260.0), |_, cx| {
            still(cx, |_, _| own_buttons(Vec::new()))
        })
        .light_only(),
    ]
}

struct Lineage {
    selected: Option<SharedString>,
}

impl Lineage {
    fn view(cx: &mut App) -> AnyView {
        cx.new(|_| Self { selected: None }).into()
    }
}

impl Render for Lineage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nodes = [
            LineageNode::dataset("raw_orders").name("Raw orders").kind("s3"),
            LineageNode::dataset("inventory").name("Inventory").kind("table"),
            LineageNode::job("nightly-export").kind("sql").status("succeeded"),
            LineageNode::job("sync-inventory").kind("http").status("running"),
            LineageNode::dataset("orders_daily").name("Orders by day").kind("table"),
            LineageNode::dataset("stock").name("Stock by harbor").kind("table"),
            LineageNode::job("send-digest").kind("email"),
        ];
        let edges = [
            ("raw_orders", "nightly-export"),
            ("inventory", "nightly-export"),
            ("inventory", "sync-inventory"),
            ("nightly-export", "orders_daily"),
            ("sync-inventory", "stock"),
            ("orders_daily", "send-digest"),
            ("stock", "send-digest"),
        ];
        let graph = DependencyGraph::new("lineage", nodes, edges)
            .label("Orders lineage")
            .selected(self.selected.clone())
            .on_select(cx.listener(|this, code: &Option<SharedString>, _, cx| {
                this.selected = code.clone();
                cx.notify();
            }));
        page().child(graph)
    }
}

/// The states of a run, which is running now.
fn machine() -> StateMachine {
    let states = [
        MachineState::new("queued"),
        MachineState::new("running").name("Running"),
        MachineState::new("waiting"),
        MachineState::new("succeeded").final_state(),
        MachineState::new("failed").final_state(),
    ];
    let step = MachineTransition::new;
    let transitions = [
        step("queued", "running").label("start"),
        step("running", "running").label("progress"),
        step("running", "waiting").label("pause"),
        step("waiting", "running").label("resume"),
        step("running", "succeeded").label("done"),
        step("running", "failed").label("error"),
    ];
    StateMachine::new("run", states, transitions)
        .label("A run's states")
        .initial(Some("queued".into()))
        .current(Some("running".into()))
}

fn own_buttons(steps: Vec<sokkel_gpui_graph::PipelineStep>) -> PipelineGraph {
    let none = steps.is_empty();
    PipelineGraph::new("steps", steps)
        .label("nightly-export steps")
        .extra_buttons(move |_, _, _| {
            let items = ["Picture", "Steps as JSON"].map(|name| MenuItem::action(name, |_, _, _| {}).into());
            [
                GraphControlButton::new("reload", icons::REFRESH_CW, "Reload"),
                GraphControlButton::new("export", icons::DOWNLOAD, "Export")
                    .menu(items)
                    .reason(none.then(|| "There are no steps to export".into())),
            ]
        })
}

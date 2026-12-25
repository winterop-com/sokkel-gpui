use std::time::Duration;

use gpui::{AnyView, App, Context, IntoElement, Modifiers, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{Button, Issue, PaintExt, TextExt, TextRole, row, tokens};
use sokkel_gpui_graph::{
    GraphCanvas, GraphControls, GraphDirection, GraphFrame, GraphLink, GraphNode, GraphNodeWords, GraphOptioned,
    GraphRouting, GraphSpacing, GraphViewButtons, GraphViewHints, PipelineGraph, PipelineStep,
};

use super::data::{edited, large, long_names, nightly_export};
use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Pipeline graph", "Steps", (1100.0, 360.0), |_, cx| {
            Chosen::view(nightly_export, GraphFrame::Stage, cx)
        })
        .act("pressed", |stage| stage.click("Join and reshape, transform · sql"))
        .act("ground", |stage| {
            stage.click("Join and reshape, transform · sql");
            stage.press_at(point(px(60.0), px(60.0)), 1);
        })
        .act("keyboard", |stage| stage.keys("tab tab tab tab enter"))
        .act("zoomed", |stage| stage.click("Zoom in"))
        .act("panned", |stage| {
            stage.drag(point(px(80.0), px(80.0)), point(px(180.0), px(140.0)))
        })
        .act("wheel", |stage| {
            stage.scroll(
                point(px(300.0), px(180.0)),
                point(px(0.0), px(-200.0)),
                Modifiers::default(),
            )
        }),
        Story::new("Pipeline graph", "Fitted", (1100.0, 330.0), |_, cx| {
            Chosen::view(nightly_export, GraphFrame::Fitted, cx)
        })
        .light_only(),
        Story::new("Pipeline graph", "Narrow", (420.0, 700.0), |_, cx| {
            Chosen::view(nightly_export, GraphFrame::Fitted, cx)
        }),
        Story::new("Pipeline graph", "Filled", (1100.0, 420.0), |_, cx| Headed::view(cx))
            .act("hint", |s| {
                s.hover("Zoom in");
                s.advance(std::time::Duration::from_secs(1));
            })
            .act("in", |stage| stage.click("Closer"))
            .act("notch", |stage| {
                stage.scroll(
                    point(px(300.0), px(200.0)),
                    point(px(0.0), px(30.0)),
                    Modifiers::default(),
                )
            }),
        Story::new("Pipeline graph", "Edited", (1340.0, 330.0), |_, cx| {
            Chosen::view(edited_with_issue, GraphFrame::Stage, cx)
        })
        .act("hint", |stage| {
            stage.hover("Split by region, split · python");
            stage.advance(Duration::from_secs(1));
        })
        .act("issue", |stage| stage.click("The schema has no table")),
        Story::new("Pipeline graph", "Large", (1100.0, 560.0), |_, cx| {
            Chosen::view(large, GraphFrame::Stage, cx)
        })
        .light_only()
        .act("focused", |stage| stage.keys("shift-tab shift-tab shift-tab shift-tab")),
        Story::new("Pipeline graph", "Long names", (1100.0, 300.0), |_, cx| {
            Chosen::view(long_names, GraphFrame::Stage, cx)
        })
        .light_only(),
        Story::new("Pipeline graph", "Empty", (560.0, 260.0), |_, cx| {
            Chosen::view(Vec::new, GraphFrame::Stage, cx)
        }),
        Story::new("Graph canvas", "Routing", (1100.0, 900.0), |_, cx| {
            still(cx, |_, _| routings())
        })
        .light_only(),
        Story::new("Graph canvas", "Labels", (900.0, 380.0), |_, cx| {
            still(cx, |_, _| labels())
        }),
    ]
}

fn edited_with_issue() -> Vec<PipelineStep> {
    let steps = edited().into_iter().enumerate();
    steps
        .map(|(nth, step)| match nth {
            3 => step.issues([Issue::critical("The schema has no table")
                .detail("transform reads orders_raw, which fetch no longer writes.")]),
            _ => step,
        })
        .collect()
}

/// A graph whose pressed step is chosen.
struct Chosen {
    steps: fn() -> Vec<PipelineStep>,
    frame: GraphFrame,
    selected: Option<SharedString>,
}

impl Chosen {
    fn view(steps: fn() -> Vec<PipelineStep>, frame: GraphFrame, cx: &mut App) -> AnyView {
        cx.new(|_| Self {
            steps,
            frame,
            selected: None,
        })
        .into()
    }
}

impl Render for Chosen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let graph = PipelineGraph::new("steps", (self.steps)())
            .frame(self.frame)
            .label("nightly-export steps")
            .selected(self.selected.clone())
            .on_select(cx.listener(|this, step: &Option<SharedString>, _, cx| {
                this.selected = step.clone();
                cx.notify();
            }));
        page().child(graph)
    }
}

/// A graph filling a panel whose head zooms it.
struct Headed {
    controls: GraphControls,
}

impl Headed {
    fn view(cx: &mut App) -> AnyView {
        let controls = GraphControls::new(cx);
        cx.new(|_| Self { controls }).into()
    }
}

impl Render for Headed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let controls = self.controls.clone();
        let head = row()
            .w_full()
            .justify_between()
            .p(px(12.0))
            .child(div().text_role(&t, TextRole::Title).child("Steps"))
            .child(
                row()
                    .gap(px(8.0))
                    .child(
                        Button::new("closer", "Closer")
                            .outline()
                            .on_click(move |_, _, cx| controls.zoom_in(cx)),
                    )
                    .child(GraphViewButtons::new("buttons", &self.controls).hints(GraphViewHints {
                        zoom_in: Some("Zoom in, or scroll up".into()),
                        zoom_out: Some("Zoom out, or scroll down".into()),
                        fit: None,
                    })),
            );
        let graph = PipelineGraph::new("steps", nightly_export())
            .frame(GraphFrame::Filled)
            .controls(&self.controls)
            .no_view_buttons();
        let panel = div()
            .flex()
            .flex_col()
            .size_full()
            .corner(&t, "surface")
            .border_1()
            .border_color(t.color("border"))
            .bg(t.color("card"));
        page().child(panel.child(head).child(div().flex_1().min_h_0().w_full().child(graph)))
    }
}

/// One graph routed three ways, at three spacings.
fn routings() -> impl IntoElement {
    let kinds = [
        ("steps", GraphRouting::Orthogonal, GraphSpacing::COMPACT),
        ("straight", GraphRouting::Polyline, GraphSpacing::NORMAL),
        ("curves", GraphRouting::Splines, GraphSpacing::ROOMY),
    ];
    let graphs = kinds.map(|(id, routing, spacing)| {
        let graph = PipelineGraph::new(id, nightly_export())
            .routing(routing)
            .spacing(spacing);
        div().w_full().h(px(268.0)).child(graph)
    });
    div().flex().flex_col().w_full().gap(px(24.0)).children(graphs)
}

/// Labeled edges with arrowheads, and one that comes back to its own node.
fn labels() -> impl IntoElement {
    let nodes = [
        GraphNode::new("queued").round(),
        GraphNode::new("running").round(),
        GraphNode::new("done").round(),
    ];
    let links = [
        GraphLink::new("queued", "running").label("start").arrow(),
        GraphLink::new("running", "running").label("retry").arrow(),
        GraphLink::new("running", "done").label("finish").arrow(),
    ];
    GraphCanvas::new("states", nodes, links)
        .direction(GraphDirection::Right)
        .spacing(GraphSpacing::ROOMY)
        .selected(["running"])
}

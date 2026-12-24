//! Tidevann's notes and the links between them.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, point, prelude::*, px};
use sokkel_gpui_graph::{GraphOptioned, NetworkGraph, NetworkLayout, NetworkLink, NetworkNode};

use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Network graph", "Notes", (1000.0, 680.0), |_, cx| Notes::view(cx))
            .act("pointed", |stage| stage.hover("Retry a run"))
            .act("chosen", |stage| stage.click("On call"))
            .act("keyboard", |stage| stage.keys("tab tab tab"))
            .act("held", |stage| {
                let from = stage.find("Weekly sync").center();
                stage.drag_and_hold(from, from + point(px(120.0), px(60.0)));
            }),
        Story::new("Network graph", "Links", (1000.0, 620.0), |_, cx| {
            still(cx, |_, _| services())
        })
        .act("pointed", |stage| stage.hover("Order store")),
        Story::new("Network graph", "Stress", (1000.0, 680.0), |_, cx| {
            still(cx, |_, _| NetworkGraph::new("notes", notes(), LINKS).label("Notes"))
        })
        .light_only(),
        Story::new("Network graph", "Empty", (560.0, 260.0), |_, cx| {
            still(cx, |_, _| page().child(NetworkGraph::new("none", [], [("", ""); 0])))
        })
        .light_only(),
    ]
}

const NOTES: [(&str, &str, &str); 22] = [
    ("export", "Nightly export", "Jobs"),
    ("inventory", "Sync inventory", "Jobs"),
    ("index", "Rebuild index", "Jobs"),
    ("digest", "Send digest", "Jobs"),
    ("orders", "Import orders", "Jobs"),
    ("retry", "Retry a run", "Runbooks"),
    ("oncall", "On call", "Runbooks"),
    ("rotate", "Rotate the api keys", "Runbooks"),
    ("harbor", "harbor", "Projects"),
    ("juniper", "juniper", "Projects"),
    ("larkspur", "larkspur", "Projects"),
    ("ada", "ada", "People"),
    ("grace", "grace", "People"),
    ("linus", "linus", "People"),
    ("margaret", "margaret", "People"),
    ("sync", "Weekly sync", "Meetings"),
    ("review", "Quarter review", "Meetings"),
    ("day-1", "2026-11-09", "Daily"),
    ("day-2", "2026-11-08", "Daily"),
    ("retention", "Export retention", ""),
    ("reading", "Reading list", "Inbox"),
    ("ideas", "Ideas", "Inbox"),
];

const LINKS: [(&str, &str); 30] = [
    ("export", "retry"),
    ("export", "larkspur"),
    ("export", "ada"),
    ("export", "digest"),
    ("export", "retention"),
    ("inventory", "harbor"),
    ("inventory", "retry"),
    ("inventory", "grace"),
    ("index", "juniper"),
    ("index", "linus"),
    ("digest", "larkspur"),
    ("digest", "margaret"),
    ("orders", "juniper"),
    ("orders", "retry"),
    ("oncall", "retry"),
    ("oncall", "rotate"),
    ("oncall", "grace"),
    ("rotate", "harbor"),
    ("sync", "grace"),
    ("sync", "ada"),
    ("sync", "linus"),
    ("sync", "export"),
    ("review", "harbor"),
    ("review", "juniper"),
    ("review", "larkspur"),
    ("review", "margaret"),
    ("day-1", "sync"),
    ("day-1", "export"),
    ("day-2", "inventory"),
    ("day-2", "oncall"),
];

fn notes() -> [NetworkNode; 22] {
    NOTES.map(|(id, label, group)| match group {
        "" => NetworkNode::new(id, label).faint(),
        group => NetworkNode::new(id, label).group(group),
    })
}

/// What the harbor project runs on, in two parts, and what nothing uses yet.
fn services() -> NetworkGraph {
    let nodes = [
        ("worker", "worker", "Service"),
        ("api", "orders-api", "Service"),
        ("orders", "Order store", "Data"),
        ("reports", "Reports", "Data"),
        ("ada", "ada", "People"),
        ("linus", "linus", "People"),
        ("mail", "Mail relay", "Service"),
        ("digest", "Digest list", "Data"),
        ("archive", "Archive", "Data"),
        ("sandbox", "Sandbox", "Service"),
        ("margaret", "margaret", "People"),
    ];
    let link = NetworkLink::new;
    let links = [
        link("api", "orders").label("writes").directed(),
        link("worker", "orders").label("reads").directed(),
        link("worker", "reports").label("writes every night").directed(),
        link("ada", "worker").label("owns"),
        link("linus", "api").label("owns"),
        link("linus", "reports").label("may read").dashed(),
        link("mail", "digest").label("reads").directed(),
    ];
    let nodes = nodes.map(|(id, label, group)| NetworkNode::new(id, label).group(group));
    NetworkGraph::new("services", nodes, links).label("Services")
}

struct Notes {
    current: SharedString,
}

impl Notes {
    fn view(cx: &mut App) -> AnyView {
        cx.new(|_| Self {
            current: "export".into(),
        })
        .into()
    }
}

impl Render for Notes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let graph = NetworkGraph::new("notes", notes(), LINKS)
            .layout(NetworkLayout::Force)
            .label("Notes")
            .current(Some(self.current.clone()))
            .on_select(cx.listener(|this, id: &Option<SharedString>, _, cx| {
                if let Some(id) = id {
                    this.current = id.clone();
                    cx.notify();
                }
            }));
        page().child(graph)
    }
}

//! A lineage: datasets, and the jobs that read some and write others.

use gpui::{App, ElementId, SharedString, Window, prelude::*};
use sokkel_gpui::icons;

use crate::canvas::{GraphCanvas, GraphOptioned, GraphOptions};
use crate::edge::GraphLink;
use crate::node::{GraphNode, GraphNodeWords};

/// One thing in a lineage, a dataset or a job, and what its box says ([`GraphNodeWords`]).
#[derive(Clone)]
pub struct LineageNode(GraphNode);

impl LineageNode {
    /// Drawn with round corners and a cylinder.
    pub fn dataset(code: impl Into<SharedString>) -> Self {
        Self(GraphNode::new(code).round().icon(icons::DATABASE))
    }

    /// Drawn as a plain box with a cog.
    pub fn job(code: impl Into<SharedString>) -> Self {
        Self(GraphNode::new(code).icon(icons::COG))
    }

    /// A run state, or one the app named with `set_statuses`.
    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.0 = self.0.status(status);
        self
    }
}

impl GraphNodeWords for LineageNode {
    fn node_mut(&mut self) -> &mut GraphNode {
        &mut self.0
    }
}

/// A lineage of datasets and jobs, each after what feeds it. The two read apart without color, by
/// their corners and their glyphs.
#[derive(IntoElement)]
pub struct DependencyGraph {
    id: ElementId,
    nodes: Vec<LineageNode>,
    links: Vec<GraphLink>,
    selected: Option<SharedString>,
    options: GraphOptions,
}

impl DependencyGraph {
    /// Each of `edges` runs from what feeds to what is fed, by their codes: a dataset a job reads, or
    /// a job that writes a dataset.
    pub fn new(
        id: impl Into<ElementId>,
        nodes: impl IntoIterator<Item = LineageNode>,
        edges: impl IntoIterator<Item = (impl Into<SharedString>, impl Into<SharedString>)>,
    ) -> Self {
        let links = edges.into_iter().map(|(from, to)| GraphLink::new(from, to).arrow());
        Self {
            id: id.into(),
            nodes: nodes.into_iter().collect(),
            links: links.collect(),
            selected: None,
            options: GraphOptions::default(),
        }
    }

    pub fn selected(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.selected = code.into();
        self
    }
}

impl GraphOptioned for DependencyGraph {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl RenderOnce for DependencyGraph {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        GraphCanvas::new(self.id, self.nodes.into_iter().map(|node| node.0), self.links)
            .selected(self.selected)
            .options(self.options)
    }
}

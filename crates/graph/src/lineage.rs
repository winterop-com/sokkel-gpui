//! A lineage: datasets, and the jobs that read datasets and write others.

use gpui::{App, ElementId, SharedString, Window, prelude::*};
use sokkel_gpui::icons;

use crate::canvas::{GraphCanvas, GraphOptioned, GraphOptions};
use crate::edge::GraphLink;
use crate::node::{GraphNode, GraphNodeWords};

/// One node of a lineage, a dataset or a job, with the words of its box ([`GraphNodeWords`]).
#[derive(Clone)]
pub struct LineageNode(GraphNode);

impl LineageNode {
    /// A dataset. It has round corners and a cylinder icon.
    pub fn dataset(code: impl Into<SharedString>) -> Self {
        Self(GraphNode::new(code).round().icon(icons::DATABASE))
    }

    /// A job. It is a plain box with a cog icon.
    pub fn job(code: impl Into<SharedString>) -> Self {
        Self(GraphNode::new(code).icon(icons::COG))
    }

    /// A run state, or a state that the app added with `set_statuses`.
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

/// A lineage of datasets and jobs, each after the nodes that feed it. The corners and the icons
/// make the two different without color.
#[derive(IntoElement)]
pub struct DependencyGraph {
    id: ElementId,
    nodes: Vec<LineageNode>,
    links: Vec<GraphLink>,
    selected: Option<SharedString>,
    options: GraphOptions,
}

impl DependencyGraph {
    /// A lineage. Each of `edges` goes from a node to the node that it feeds, by their codes. A job
    /// reads a dataset, or a job writes a dataset.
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

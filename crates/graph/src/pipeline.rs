//! The steps of a pipeline as a graph, each after the steps that it needs.

use gpui::{App, ElementId, Point, SharedString, Window, prelude::*};

use crate::canvas::{GraphCanvas, GraphOptioned, GraphOptions};
use crate::cycles::StepNeeds;
use crate::edge::GraphLink;
use crate::node::{GraphNode, GraphNodeWords};

/// One step of a pipeline: its code, the codes of the steps that it needs, and the words of its box
/// ([`GraphNodeWords`]).
#[derive(Clone)]
pub struct PipelineStep {
    node: GraphNode,
    needs: Vec<SharedString>,
}

impl PipelineStep {
    pub fn new(code: impl Into<SharedString>) -> Self {
        Self {
            node: GraphNode::new(code),
            needs: Vec::new(),
        }
    }

    /// The codes of the steps before this one.
    pub fn needs(mut self, needs: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.needs = needs.into_iter().map(Into::into).collect();
        self
    }
}

impl PipelineStep {
    pub(crate) fn node(&self) -> &GraphNode {
        &self.node
    }
}

impl GraphNodeWords for PipelineStep {
    fn node_mut(&mut self) -> &mut GraphNode {
        &mut self.node
    }
}

impl StepNeeds for PipelineStep {
    fn code(&self) -> &str {
        &self.node.code
    }

    fn needs(&self) -> &[SharedString] {
        &self.needs
    }
}

/// The edges of some steps. There is one from each needed step to the step that needs it.
pub fn step_links<S: StepNeeds>(steps: &[S]) -> Vec<GraphLink> {
    let links = steps.iter().flat_map(|step| {
        let code = SharedString::from(step.code().to_owned());
        step.needs()
            .iter()
            .map(move |need| GraphLink::new(need.clone(), code.clone()))
    });
    links.collect()
}

/// The steps of a pipeline, each after the steps that it needs.
#[derive(IntoElement)]
pub struct PipelineGraph {
    id: ElementId,
    steps: Vec<PipelineStep>,
    selected: Vec<SharedString>,
    positions: Vec<(SharedString, Point<f32>)>,
    options: GraphOptions,
}

impl PipelineGraph {
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = PipelineStep>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
            selected: Vec::new(),
            positions: Vec::new(),
            options: GraphOptions::default(),
        }
    }

    /// The chosen steps, by code. Use an `Option` for one or none.
    pub fn selected(mut self, codes: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.selected = codes.into_iter().map(Into::into).collect();
        self
    }

    /// The new positions of moved steps, by code, in place of those from the layout.
    pub fn positions(mut self, positions: impl IntoIterator<Item = (impl Into<SharedString>, Point<f32>)>) -> Self {
        self.positions = positions.into_iter().map(|(code, at)| (code.into(), at)).collect();
        self
    }
}

impl GraphOptioned for PipelineGraph {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl RenderOnce for PipelineGraph {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let links = step_links(&self.steps);
        let nodes = self.steps.into_iter().map(|step| step.node);
        GraphCanvas::new(self.id, nodes, links)
            .selected(self.selected)
            .positions(self.positions)
            .options(self.options)
    }
}

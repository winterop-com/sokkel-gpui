//! A state machine: its states, the transitions between them, and its current state.

use gpui::{App, ElementId, SharedString, Window, prelude::*};

use crate::canvas::{GraphCanvas, GraphOptioned, GraphOptions};
use crate::edge::GraphLink;
use crate::layout::GraphDirection;
use crate::node::{GraphNode, GraphNodeWords, Mark};

/// The codes the two markers stand under, which no state's own code may be.
const INITIAL: &str = "~initial";
const FINAL: &str = "~final";

/// One state of a machine.
#[derive(Clone, Debug, PartialEq)]
pub struct MachineState {
    code: SharedString,
    name: Option<SharedString>,
    ends: bool,
}

impl MachineState {
    pub fn new(code: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            name: None,
            ends: false,
        }
    }

    /// A title. Without it, the title is the code.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Marks the state as a possible end of the machine. It leads to the final marker.
    pub fn final_state(mut self) -> Self {
        self.ends = true;
        self
    }
}

/// One transition from one state to another, by their codes. A transition from a state to itself is
/// a loop beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct MachineTransition(GraphLink);

impl MachineTransition {
    pub fn new(from: impl Into<SharedString>, to: impl Into<SharedString>) -> Self {
        Self(GraphLink::new(from, to).arrow())
    }

    /// The event of the transition.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.0 = self.0.label(label);
        self
    }
}

/// A state machine: its states, and its transitions with their events. A marker leads to the
/// initial state, and every final state leads to another marker. The current state has the look of
/// a running state, and is the only one with a color. The graph runs right at every width, unless
/// it has another direction.
#[derive(IntoElement)]
pub struct StateMachine {
    id: ElementId,
    states: Vec<MachineState>,
    transitions: Vec<MachineTransition>,
    initial: Option<SharedString>,
    current: Option<SharedString>,
    selected: Option<SharedString>,
    options: GraphOptions,
}

impl StateMachine {
    pub fn new(
        id: impl Into<ElementId>,
        states: impl IntoIterator<Item = MachineState>,
        transitions: impl IntoIterator<Item = MachineTransition>,
    ) -> Self {
        Self {
            id: id.into(),
            states: states.into_iter().collect(),
            transitions: transitions.into_iter().collect(),
            initial: None,
            current: None,
            selected: None,
            options: GraphOptions::default().runs(GraphDirection::Right),
        }
    }

    /// The code of the initial state.
    pub fn initial(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.initial = code.into();
        self
    }

    /// The code of the current state.
    pub fn current(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.current = code.into();
        self
    }

    pub fn selected(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.selected = code.into();
        self
    }

    fn parts(&self) -> (Vec<GraphNode>, Vec<GraphLink>) {
        let states = self.states.iter().map(|state| {
            // each keeps the current one's room, so nothing moves as the machine does
            let mut node = GraphNode::new(state.code.clone()).reserve_status();
            if let Some(name) = &state.name {
                node = node.name(name.clone());
            }
            match self.current.as_ref() == Some(&state.code) {
                true => node.status("running"),
                false => node,
            }
        });
        let start = self.initial.iter().map(|_| GraphNode::mark(INITIAL, Mark::Initial));
        let ends = self.states.iter().filter(|state| state.ends);
        let end = ends.clone().take(1).map(|_| GraphNode::mark(FINAL, Mark::Final));
        let entered = self
            .initial
            .iter()
            .map(|to| GraphLink::new(INITIAL, to.clone()).arrow());
        let left = ends.map(|state| GraphLink::new(state.code.clone(), FINAL).arrow());
        let taken = self.transitions.iter().map(|transition| transition.0.clone());
        (
            start.chain(states).chain(end).collect(),
            entered.chain(taken).chain(left).collect(),
        )
    }
}

impl GraphOptioned for StateMachine {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl RenderOnce for StateMachine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (nodes, links) = self.parts();
        GraphCanvas::new(self.id, nodes, links)
            .selected(self.selected)
            .options(self.options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_is_entered_and_left_by_its_markers() {
        let states = [
            MachineState::new("queued"),
            MachineState::new("running"),
            MachineState::new("done").final_state(),
            MachineState::new("failed").final_state(),
        ];
        let steps = [MachineTransition::new("queued", "running").label("start")];
        let machine = StateMachine::new("job", states, steps);
        let (nodes, links) = machine.initial(Some("queued".into())).parts();
        let codes: Vec<_> = nodes.iter().map(|node| node.code.as_ref()).collect();
        assert_eq!(codes, [INITIAL, "queued", "running", "done", "failed", FINAL]);
        let ends: Vec<_> = links
            .iter()
            .map(|link| (link.source.as_ref(), link.target.as_ref()))
            .collect();
        let known = [
            (INITIAL, "queued"),
            ("queued", "running"),
            ("done", FINAL),
            ("failed", FINAL),
        ];
        assert_eq!(ends, known);
    }
}

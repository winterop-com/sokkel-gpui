//! The options that make a canvas an editor, and the events that it reports.

use std::rc::Rc;

use gpui::{App, Pixels, Point, SharedString, Window};

/// The point on a canvas where a gesture ended. It is in the window, for a thing that opens there,
/// and in the graph's own points, for a thing that the app puts there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphPointer {
    pub window: Point<Pixels>,
    pub graph: Point<f32>,
}

/// An edge, by its place in the given links, and the nodes that it connects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphEdgeRef {
    pub nth: usize,
    pub source: SharedString,
    pub target: SharedString,
}

/// The request from a gesture on an editor. The canvas itself changes nothing. The app answers with
/// other nodes, edges and positions.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphEvent {
    /// The user drew an edge from the port of one node to the port of another.
    Connect { source: SharedString, target: SharedString },
    /// The user dropped a connection on a node that it cannot connect to, for the given reason.
    Refuse {
        source: SharedString,
        target: SharedString,
        reason: SharedString,
    },
    /// The user deleted the chosen edge.
    Disconnect(GraphEdgeRef),
    /// The user deleted the chosen nodes. Their edges go with them and are not reported separately.
    Remove(Vec<SharedString>),
    /// The user moved boxes. Each has the new position of its corner.
    Move(Vec<(SharedString, Point<f32>)>),
    /// The user pressed the add button at the output of a node.
    Append { node: SharedString, at: GraphPointer },
    /// The user pressed the add button at the middle of an edge.
    Insert { edge: GraphEdgeRef, at: GraphPointer },
    /// The user dropped a connection from the output of a node on the empty background.
    Drop { source: SharedString, at: GraphPointer },
    /// The user dropped a block from a palette on the canvas.
    DropItem { item: SharedString, at: GraphPointer },
}

type Tell = Rc<dyn Fn(&GraphEvent, &mut Window, &mut App)>;
type Refusal = Rc<dyn Fn(&str, &str) -> Option<SharedString>>;
type Appends = Rc<dyn Fn(&str) -> bool>;

/// Makes a canvas an editor. It has ports to connect, and Delete removes the chosen items. With the
/// keyboard, press C on a step, go to the other end with the arrow keys, and press Enter. The app
/// turns on each other gesture.
#[derive(Clone)]
pub struct GraphEditing {
    pub(crate) tell: Tell,
    refusal: Option<Refusal>,
    appends: Option<Appends>,
    pub(crate) insert: bool,
    pub(crate) moves: bool,
    pub(crate) drop: bool,
    pub(crate) items: bool,
}

impl GraphEditing {
    pub fn new(tell: impl Fn(&GraphEvent, &mut Window, &mut App) + 'static) -> Self {
        Self {
            tell: Rc::new(tell),
            refusal: None,
            appends: None,
            insert: false,
            moves: false,
            drop: false,
            items: false,
        }
    }

    /// The reason to refuse an edge from a source to a target, or `None` to allow it. The canvas
    /// calls it while the user draws a connection, and shows the reason beside the pointer.
    pub fn refuse(mut self, refusal: impl Fn(&str, &str) -> Option<SharedString> + 'static) -> Self {
        self.refusal = Some(Rc::new(refusal));
        self
    }

    /// Adds an add button at the output of a node while the node is hovered or chosen.
    pub fn append(self) -> Self {
        self.append_where(|_| true)
    }

    /// Adds an add button only on the nodes for which the function returns true.
    pub fn append_where(mut self, allowed: impl Fn(&str) -> bool + 'static) -> Self {
        self.appends = Some(Rc::new(allowed));
        self
    }

    /// Adds an add button at the middle of an edge that is hovered or chosen.
    pub fn insert(mut self) -> Self {
        self.insert = true;
        self
    }

    /// Lets the user drag boxes, and move chosen boxes with the arrow keys.
    pub fn moves(mut self) -> Self {
        self.moves = true;
        self
    }

    /// Reports a connection that the user drops on the empty background, for example to add a step
    /// there.
    pub fn drop_on_ground(mut self) -> Self {
        self.drop = true;
        self
    }

    /// Accepts blocks from a palette.
    pub fn drop_items(mut self) -> Self {
        self.items = true;
        self
    }

    pub(crate) fn can_append(&self, node: &str) -> bool {
        self.appends.as_ref().is_some_and(|allowed| allowed(node))
    }

    /// What letting a connection go from one node over another asks for; nothing over itself.
    pub(crate) fn joined(&self, from: &SharedString, outward: bool, over: &SharedString) -> Option<GraphEvent> {
        if from == over {
            return None;
        }
        let (source, target) = if outward { (from, over) } else { (over, from) };
        let (source, target) = (source.clone(), target.clone());
        Some(
            match self.refusal.as_ref().and_then(|refusal| refusal(&source, &target)) {
                Some(reason) => GraphEvent::Refuse { source, target, reason },
                None => GraphEvent::Connect { source, target },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_runs_out_of_the_node_it_leaves() {
        let editing = GraphEditing::new(|_, _, _| {}).refuse(|_, target| (target == "fetch").then(|| "No".into()));
        let (fetch, upload) = (SharedString::from("fetch"), SharedString::from("upload"));
        let connect = GraphEvent::Connect {
            source: fetch.clone(),
            target: upload.clone(),
        };
        assert_eq!(editing.joined(&fetch, true, &upload), Some(connect.clone()));
        assert_eq!(editing.joined(&upload, false, &fetch), Some(connect));
        assert!(matches!(
            editing.joined(&upload, true, &fetch),
            Some(GraphEvent::Refuse { .. })
        ));
        assert_eq!(editing.joined(&fetch, true, &fetch), None);
    }
}

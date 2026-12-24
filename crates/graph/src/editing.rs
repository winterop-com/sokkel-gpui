//! What makes a canvas an editor, and what it tells of.

use std::rc::Rc;

use gpui::{App, Pixels, Point, SharedString, Window};

/// A place on a canvas a gesture ended at: in the window, for what opens there, and in the graph's
/// own points, for what is put there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphPointer {
    pub window: Point<Pixels>,
    pub graph: Point<f32>,
}

/// An edge by its place among the links the graph was given, and the nodes it joins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphEdgeRef {
    pub nth: usize,
    pub source: SharedString,
    pub target: SharedString,
}

/// What a gesture on an editor asks for. The canvas changes nothing itself: the app answers by
/// handing it other nodes, edges and positions.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphEvent {
    /// An edge was drawn from one node's port to another's.
    Connect { source: SharedString, target: SharedString },
    /// A connection was let go over a node it may not join, for the reason given.
    Refuse {
        source: SharedString,
        target: SharedString,
        reason: SharedString,
    },
    /// The chosen edge was deleted.
    Disconnect(GraphEdgeRef),
    /// The chosen nodes were deleted; their edges go with them and are not told apart.
    Remove(Vec<SharedString>),
    /// Boxes were moved, each with its corner now.
    Move(Vec<(SharedString, Point<f32>)>),
    /// The add button at a node's output was pressed.
    Append { node: SharedString, at: GraphPointer },
    /// The add button at an edge's middle was pressed.
    Insert { edge: GraphEdgeRef, at: GraphPointer },
    /// A connection drawn from a node's output was let go over empty ground.
    Drop { source: SharedString, at: GraphPointer },
    /// A block dragged from a palette was let go over the canvas.
    DropItem { item: SharedString, at: GraphPointer },
}

type Tell = Rc<dyn Fn(&GraphEvent, &mut Window, &mut App)>;
type Refusal = Rc<dyn Fn(&str, &str) -> Option<SharedString>>;
type Appends = Rc<dyn Fn(&str) -> bool>;

/// Makes a canvas an editor: ports to connect, or from the keyboard C on a step, the arrows to the
/// other end and Enter; and Delete to remove what is chosen. Each other
/// gesture is one the app turns on.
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

    /// Why an edge from a source to a target is refused, or `None` to allow it: asked while a
    /// connection is drawn, and said beside the pointer.
    pub fn refuse(mut self, refusal: impl Fn(&str, &str) -> Option<SharedString> + 'static) -> Self {
        self.refusal = Some(Rc::new(refusal));
        self
    }

    /// An add button at a node's output while it is pointed at or chosen.
    pub fn append(self) -> Self {
        self.append_where(|_| true)
    }

    /// An add button only on the nodes this allows.
    pub fn append_where(mut self, allowed: impl Fn(&str) -> bool + 'static) -> Self {
        self.appends = Some(Rc::new(allowed));
        self
    }

    /// An add button at the middle of an edge pointed at or chosen.
    pub fn insert(mut self) -> Self {
        self.insert = true;
        self
    }

    /// Boxes are dragged, and moved with the arrow keys once chosen.
    pub fn moves(mut self) -> Self {
        self.moves = true;
        self
    }

    /// Tells of a connection let go over empty ground, such as to add a step there.
    pub fn drop_on_ground(mut self) -> Self {
        self.drop = true;
        self
    }

    /// Takes a palette's blocks.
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

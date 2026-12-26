//! The nodes of a tree, and the functions that read and move them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{Hsla, SharedString};

use super::DragData;
use crate::Icon;

/// One node of a tree: its id, its label, and the nodes below it.
#[derive(Clone, Debug, Default)]
pub struct TreeNode {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// The icon in place of `icon` while the branch is open.
    pub open_icon: Option<Icon>,
    /// A short fact at the end of the row: a count or a size.
    pub meta: Option<SharedString>,
    /// An icon at the end of the row in place of words, and its meaning.
    pub mark: Option<(Icon, SharedString)>,
    /// A dot at the end of the row, such as for unsaved changes in a file, and its meaning.
    pub dot: Option<(Hsla, SharedString)>,
    pub children: Rc<Vec<TreeNode>>,
    /// The node has children that are not here yet. [`Tree::on_load`](super::Tree::on_load) is called for them when the
    /// node first opens.
    pub has_children: bool,
    /// The user cannot rename this node in a tree that lets the user rename.
    pub keeps_name: bool,
}

impl TreeNode {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn open_icon(mut self, icon: Icon) -> Self {
        self.open_icon = Some(icon);
        self
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn mark(mut self, icon: Icon, said: impl Into<SharedString>) -> Self {
        self.mark = Some((icon, said.into()));
        self
    }

    pub fn dot(mut self, color: Hsla, said: impl Into<SharedString>) -> Self {
        self.dot = Some((color, said.into()));
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = TreeNode>) -> Self {
        self.children = Rc::new(children.into_iter().collect());
        self
    }

    pub fn has_children(mut self) -> Self {
        self.has_children = true;
        self
    }

    pub fn keeps_name(mut self) -> Self {
        self.keeps_name = true;
        self
    }

    pub fn is_branch(&self) -> bool {
        self.has_children || !self.children.is_empty()
    }
}

/// The state of the children of a lazy node. If a node has no entry, the tree has not asked for its children. If you
/// remove an entry, the tree asks for them again.
#[derive(Clone, Debug)]
pub enum TreeLoad {
    Loading,
    Done(Rc<Vec<TreeNode>>),
    Failed,
}

/// The levels that are loaded up to now, by the id of the node above them.
pub type TreeLoads = HashMap<SharedString, TreeLoad>;

/// A node and the nodes above it, from the top level down. It is the result of a search, or the place of a selected
/// node that is not loaded yet.
#[derive(Clone, Debug)]
pub struct TreeTrail {
    pub node: TreeNode,
    pub above: Vec<TreeNode>,
}

/// The state that a row below an open branch shows in place of children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeStatus {
    Loading,
    Failed,
    Empty,
}

/// A row as the tree shows it.
#[derive(Clone, Debug)]
pub struct TreeRow {
    pub node: TreeNode,
    /// The top level is 1.
    pub level: usize,
    pub parent: Option<SharedString>,
    /// Set on a row that replaces the children of `node`.
    pub status: Option<TreeStatus>,
    /// Set on the result of a search: the labels above it.
    pub trail: Option<SharedString>,
}

impl TreeRow {
    pub(super) fn found(trail: &TreeTrail) -> Self {
        let above: Vec<&str> = trail.above.iter().map(|node| node.label.as_ref()).collect();
        Self {
            node: trail.node.clone(),
            level: 1,
            parent: None,
            status: None,
            trail: Some(above.join(" / ").into()),
        }
    }
}

/// The nodes with what has been loaded under them.
#[derive(Clone, Copy)]
pub struct TreeData<'a> {
    pub nodes: &'a [TreeNode],
    pub loads: Option<&'a TreeLoads>,
    /// Whether children that are not here are asked for.
    pub asks: bool,
}

/// The place of a node among the nodes of its level: the branch that contains them, or the top level for `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSpot {
    pub parent: Option<SharedString>,
    pub index: usize,
}

impl From<TreePlace> for TreeSpot {
    fn from((parent, index): TreePlace) -> Self {
        Self { parent, index }
    }
}

/// A move of a node to a new place. Each place is counted without the node itself. [`move_tree_node`] makes the nodes
/// after the move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeMove {
    pub id: SharedString,
    pub from: TreeSpot,
    pub to: TreeSpot,
}

/// The drop of a thing from another component in a tree.
#[derive(Clone)]
pub struct TreeDrop {
    pub drag: DragData,
    pub to: TreeSpot,
}

/// The name that the user typed for a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRename {
    pub id: SharedString,
    pub name: SharedString,
}

/// Where a node goes: into this branch, or the top level for `None`, at this place among those
/// there without it.
pub(super) type TreePlace = (Option<SharedString>, usize);

impl<'a> TreeData<'a> {
    /// A node's children, or `None` while they are not here.
    pub fn children(&self, node: &'a TreeNode) -> Option<&'a [TreeNode]> {
        if !node.children.is_empty() || !node.has_children {
            return Some(&node.children);
        }
        match self.loads?.get(&node.id) {
            Some(TreeLoad::Done(children)) => Some(children),
            _ => None,
        }
    }

    fn known(&self, node: &'a TreeNode) -> &'a [TreeNode] {
        self.children(node).unwrap_or_default()
    }

    /// The rows shown: every top-level node and the children of each open branch; with `matches`,
    /// only the nodes it holds, every branch among them open.
    pub fn rows(&self, open: &HashSet<SharedString>, matches: Option<&HashSet<SharedString>>) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        self.walk(self.nodes, 1, None, open, matches, &mut rows);
        rows
    }

    fn walk(
        &self,
        list: &'a [TreeNode],
        level: usize,
        parent: Option<&SharedString>,
        open: &HashSet<SharedString>,
        matches: Option<&HashSet<SharedString>>,
        rows: &mut Vec<TreeRow>,
    ) {
        for node in list {
            if matches.is_some_and(|m| !m.contains(&node.id)) {
                continue;
            }
            rows.push(TreeRow {
                node: node.clone(),
                level,
                parent: parent.cloned(),
                status: None,
                trail: None,
            });
            if !node.is_branch() || (matches.is_none() && !open.contains(&node.id)) {
                continue;
            }
            let status = match self.children(node) {
                Some(children) if !children.is_empty() => {
                    self.walk(children, level + 1, Some(&node.id), open, matches, rows);
                    continue;
                }
                Some(_) => TreeStatus::Empty,
                None if self.loads.is_none() && !self.asks => TreeStatus::Empty,
                None => match self.loads.and_then(|l| l.get(&node.id)) {
                    Some(TreeLoad::Failed) => TreeStatus::Failed,
                    _ => TreeStatus::Loading,
                },
            };
            if matches.is_none() {
                rows.push(TreeRow {
                    node: node.clone(),
                    level: level + 1,
                    parent: Some(node.id.clone()),
                    status: Some(status),
                    trail: None,
                });
            }
        }
    }

    /// The nodes whose label holds `query`, with every node above them.
    pub fn matches(&self, query: &str) -> HashSet<SharedString> {
        let needle = query.trim().to_lowercase();
        self.holding(&|node| node.label.to_lowercase().contains(&needle), true)
    }

    /// The branches with one of `chosen` somewhere under them.
    pub fn above_chosen(&self, chosen: &[SharedString]) -> HashSet<SharedString> {
        let chosen: HashSet<&SharedString> = chosen.iter().collect();
        self.holding(&|node| chosen.contains(&node.id), false)
    }

    fn holding(&self, takes: &dyn Fn(&TreeNode) -> bool, own: bool) -> HashSet<SharedString> {
        fn visit(
            data: &TreeData,
            node: &TreeNode,
            takes: &dyn Fn(&TreeNode) -> bool,
            own: bool,
            out: &mut HashSet<SharedString>,
        ) -> bool {
            let mut below = false;
            for child in data.known(node) {
                below |= visit(data, child, takes, own, out);
            }
            let itself = takes(node);
            if below || (own && itself) {
                out.insert(node.id.clone());
            }
            below || itself
        }
        let mut out = HashSet::new();
        for node in self.nodes {
            visit(self, node, takes, own, &mut out);
        }
        out
    }

    pub fn node(&self, id: &str) -> Option<&'a TreeNode> {
        self.path(id).and_then(|path| path.last().copied())
    }

    /// The ids above a node, from the top level down to its parent.
    pub fn above(&self, id: &str) -> Option<Vec<SharedString>> {
        let path = self.path(id)?;
        Some(path[..path.len() - 1].iter().map(|node| node.id.clone()).collect())
    }

    fn path(&self, id: &str) -> Option<Vec<&'a TreeNode>> {
        fn visit<'a>(data: &TreeData<'a>, list: &'a [TreeNode], id: &str, path: &mut Vec<&'a TreeNode>) -> bool {
            list.iter().any(|node| {
                path.push(node);
                let found = node.id == id || visit(data, data.known(node), id, path);
                if !found {
                    path.pop();
                }
                found
            })
        }
        let mut path = Vec::new();
        visit(self, self.nodes, id, &mut path).then_some(path)
    }

    /// The children of a branch, or the top level for `None`.
    pub fn level(&self, into: Option<&str>) -> Option<&'a [TreeNode]> {
        match into {
            None => Some(self.nodes),
            Some(id) => self.children(self.node(id)?),
        }
    }

    /// Those of `ids` that are here, and every branch above them.
    pub fn found<'b>(&self, ids: &HashSet<&'b SharedString>) -> (Vec<&'b SharedString>, HashSet<SharedString>) {
        fn visit<'b>(
            data: &TreeData,
            list: &[TreeNode],
            ids: &HashSet<&'b SharedString>,
            path: &mut Vec<SharedString>,
            out: &mut (Vec<&'b SharedString>, HashSet<SharedString>),
        ) {
            for node in list {
                if let Some(id) = ids.get(&node.id) {
                    out.0.push(*id);
                    out.1.extend(path.iter().cloned());
                }
                path.push(node.id.clone());
                visit(data, data.known(node), ids, path, out);
                path.pop();
            }
        }
        let mut out = (Vec::new(), HashSet::new());
        visit(self, self.nodes, ids, &mut Vec::new(), &mut out);
        out
    }

    pub(super) fn place(&self, id: &str) -> Option<TreePlace> {
        let parent = self.above(id)?.last().cloned();
        let index = self.level(parent.as_deref())?.iter().position(|node| node.id == id)?;
        Some((parent, index))
    }

    /// Those of a level a node is counted among: its band, or all of them without one.
    fn peers(&self, into: Option<&str>, but: Option<&str>, band: Option<&str>, order: &TreeOrder) -> Vec<&'a TreeNode> {
        self.level(into)
            .unwrap_or_default()
            .iter()
            .filter(|node| Some(node.id.as_ref()) != but && (band.is_none() || order.band(node) == band))
            .collect()
    }

    fn band(&self, id: Option<&str>, order: &TreeOrder) -> Option<&'static str> {
        order.band(self.node(id?)?)
    }

    /// A node's parent and its place there, counted among its band.
    fn place_in_band(&self, id: &str, order: &TreeOrder) -> Option<TreePlace> {
        let (parent, index) = self.place(id)?;
        let Some(band) = self.band(Some(id), order) else {
            return Some((parent, index));
        };
        let peers = self.peers(parent.as_deref(), None, Some(band), order);
        let at = peers.iter().position(|node| node.id == id)?;
        Some((parent, at))
    }

    /// Whether a node may go to a place: never into or below itself, never where it is, and in a
    /// sorted tree never within its own level.
    pub fn can_move(&self, id: &str, to: &TreePlace, order: &TreeOrder) -> bool {
        let Some(place) = self.place_in_band(id, order) else {
            return false;
        };
        let into = to.0.as_deref();
        let below = into.is_some_and(|into| into == id || self.above(into).is_some_and(|a| a.iter().any(|a| a == id)));
        !(below || place == *to || (order.sorted && place.0 == to.0))
    }

    /// Where a node goes on a key, or `None` when it cannot go that way. Under an order it steps
    /// among its band, goes in at its band's end, and out beside its parent when they share one.
    pub(super) fn key_place(&self, id: &str, by: KeyMove, order: &TreeOrder) -> Option<TreePlace> {
        let whole = self.place(id)?;
        let place = self.place_in_band(id, order)?;
        let band = self.band(Some(id), order);
        let count = self.peers(place.0.as_deref(), None, band, order).len();
        match by {
            KeyMove::Up => (!order.sorted && place.1 > 0).then(|| (place.0, place.1 - 1)),
            KeyMove::Down => (!order.sorted && place.1 + 1 < count).then(|| (place.0, place.1 + 1)),
            KeyMove::In => {
                let above = self.level(place.0.as_deref())?.get(whole.1.checked_sub(1)?)?;
                self.children(above).filter(|_| above.is_branch())?;
                let inside = self.peers(Some(&above.id), Some(id), band, order).len();
                Some((Some(above.id.clone()), inside))
            }
            KeyMove::Out => {
                let parent = place.0?;
                let beside = self.place_in_band(&parent, order)?;
                if order.sorted {
                    let end = self.peers(beside.0.as_deref(), Some(id), band, order).len();
                    return Some((beside.0, end));
                }
                let together = band.is_none() || self.band(Some(&parent), order) == band;
                Some((beside.0, if together { beside.1 + 1 } else { 0 }))
            }
        }
    }

    /// Where a thing goes that is dropped on `part` of a row; `id` when it is one of the tree's.
    pub(super) fn drop_place(
        &self,
        id: Option<&str>,
        on: &TreeRow,
        part: TreeDropPart,
        order: &TreeOrder,
    ) -> Option<TreePlace> {
        let inside = part == TreeDropPart::Inside;
        let into = if inside {
            Some(on.node.id.clone())
        } else {
            on.parent.clone()
        };
        if self.level(into.as_deref()).is_none() {
            // its children are not here yet
            return inside.then_some((into, 0));
        }
        let peers = self.peers(into.as_deref(), id, self.band(id, order), order);
        if inside {
            return Some((into, peers.len()));
        }
        let at = peers.iter().position(|node| node.id == on.node.id)?;
        (!order.sorted).then_some((into, if part == TreeDropPart::After { at + 1 } else { at }))
    }

    /// How many of a node's band a level holds once the node is in it.
    pub(super) fn count_with(&self, id: &str, into: Option<&str>, order: &TreeOrder) -> usize {
        self.peers(into, Some(id), self.band(Some(id), order), order).len() + 1
    }

    /// The end of the top level, where a thing dropped under the last row goes.
    pub(super) fn end(&self, id: Option<&str>, order: &TreeOrder) -> TreePlace {
        (None, self.peers(None, id, self.band(id, order), order).len())
    }
}

/// A copy of `nodes` with a new label for one node.
pub fn rename_tree_node(nodes: &[TreeNode], id: &str, label: &str) -> Vec<TreeNode> {
    let mut nodes = nodes.to_vec();
    for node in &mut nodes {
        if node.id == id {
            node.label = label.to_owned().into();
        } else if !node.children.is_empty() {
            node.children = Rc::new(rename_tree_node(&node.children, id, label));
        }
    }
    nodes
}

/// A copy of `nodes` with one node moved to `index` in the branch `into`, or in the top level for `None`.
pub fn move_tree_node(nodes: &[TreeNode], id: &str, into: Option<&str>, index: usize) -> Vec<TreeNode> {
    fn take(list: &mut Vec<TreeNode>, id: &str) -> Option<TreeNode> {
        if let Some(at) = list.iter().position(|node| node.id == id) {
            return Some(list.remove(at));
        }
        list.iter_mut()
            .find_map(|node| take(Rc::make_mut(&mut node.children), id))
    }
    fn branch<'a>(list: &'a mut [TreeNode], id: &str) -> Option<&'a mut Vec<TreeNode>> {
        list.iter_mut().find_map(|node| {
            let own = node.id == id;
            let children = Rc::make_mut(&mut node.children);
            if own { Some(children) } else { branch(children, id) }
        })
    }
    let mut moved = nodes.to_vec();
    let Some(node) = take(&mut moved, id) else {
        return moved;
    };
    let level = match into {
        None => &mut moved,
        Some(into) => match branch(&mut moved, into) {
            Some(level) => level,
            None => return nodes.to_vec(),
        },
    };
    level.insert(index.min(level.len()), node);
    moved
}

/// The order that an app keeps in the levels of a tree.
#[derive(Clone, Default)]
pub struct TreeOrder {
    /// The group of rows that a node stays in within its level, such as `folder` before `note`. The node can move only
    /// in its band, and every place is counted there.
    pub band: Option<Rc<dyn Fn(&TreeNode) -> &'static str>>,
    /// The app sorts the levels itself. Thus a node can move only into a branch or to the top level.
    pub sorted: bool,
}

impl TreeOrder {
    fn band(&self, node: &TreeNode) -> Option<&'static str> {
        self.band.as_ref().map(|band| band(node))
    }
}

/// The part of a row that contains a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeDropPart {
    Before,
    After,
    Inside,
}

/// The part of a row at a point. For a branch, the middle half is inside, and the outer quarters are before and after.
/// A leaf has only two halves, before and after. `at` is from 0 at the top of the row to 1.
pub fn drop_part(at: f32, branch: bool) -> TreeDropPart {
    match at {
        at if at < if branch { 0.25 } else { 0.5 } => TreeDropPart::Before,
        at if !branch || at > 0.75 => TreeDropPart::After,
        _ => TreeDropPart::Inside,
    }
}

/// The way a key moves a node: a place along its level, into the branch above it, or out beside
/// its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyMove {
    Up,
    Down,
    In,
    Out,
}

const TAIL_SEPARATORS: [&str; 7] = [": ", " - ", " \u{2013} ", " \u{2014} ", " / ", ", ", " | "];
/// The longest end kept whole; past it the end keeps its last `TAIL_CHARS` characters.
const TAIL_MAX: usize = 24;
const TAIL_CHARS: usize = 12;

/// Where a label cut in the middle is split, in bytes: before its last separator when what follows
/// is short, else before its last words. 0 keeps it whole.
fn label_tail(label: &str) -> usize {
    let long = |from: usize| label[from..].chars().count();
    let separator = TAIL_SEPARATORS.iter().filter_map(|s| label.rfind(s)).max();
    if let Some(at) = separator.filter(|at| *at > 0 && long(*at) <= TAIL_MAX) {
        return at;
    }
    let skip = label.chars().count().saturating_sub(TAIL_CHARS);
    let cut = label.char_indices().nth(skip).map_or(label.len(), |(at, _)| at);
    let word = if label[cut..].starts_with(' ') {
        Some(cut)
    } else {
        label[..cut].rfind(' ')
    };
    match word.filter(|at| *at > 0) {
        None => label.rfind(' ').unwrap_or(0),
        Some(word) if long(word) <= TAIL_MAX => word,
        Some(_) => cut,
    }
}

/// Where the tail of a label cut in the middle may start, the longest first.
pub(super) fn tail_starts(label: &str) -> Vec<usize> {
    let from = label_tail(label);
    let words = label[from..].match_indices(' ').map(|(at, _)| from + at);
    let last = label.len().saturating_sub(1);
    let mut starts = vec![from];
    starts.extend(words.filter(|at| *at > from && *at < last));
    starts.retain(|at| *at > 0);
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes() -> Vec<TreeNode> {
        vec![
            TreeNode::new("a", "Harbor").children([TreeNode::new("a1", "Quay"), TreeNode::new("a2", "Crane")]),
            TreeNode::new("b", "Juniper").children([TreeNode::new("b1", "Shed")]),
            TreeNode::new("c", "Larkspur").has_children(),
        ]
    }

    fn data(nodes: &[TreeNode]) -> TreeData<'_> {
        TreeData {
            nodes,
            loads: None,
            asks: false,
        }
    }

    fn ids(nodes: &[TreeNode]) -> Vec<&str> {
        nodes.iter().map(|node| node.id.as_ref()).collect()
    }

    fn set(ids: &[&'static str]) -> HashSet<SharedString> {
        ids.iter().map(|id| SharedString::from(*id)).collect()
    }

    #[test]
    fn rows_follow_the_open_branches_and_say_how_a_lazy_level_stands() {
        let nodes = nodes();
        let mut loads = TreeLoads::new();
        let shown = |loads: &TreeLoads, open: &[&'static str]| {
            let data = TreeData {
                nodes: &nodes,
                loads: Some(loads),
                asks: false,
            };
            data.rows(&set(open), None)
                .iter()
                .map(|row| (row.node.id.to_string(), row.level, row.status))
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&loads, &["a"]).len(), 5);
        let last = |loads: &TreeLoads| shown(loads, &["c"]).pop().unwrap();
        assert_eq!(last(&loads), ("c".into(), 2, Some(TreeStatus::Loading)));
        loads.insert("c".into(), TreeLoad::Failed);
        assert_eq!(last(&loads).2, Some(TreeStatus::Failed));
        loads.insert("c".into(), TreeLoad::Done(Rc::default()));
        assert_eq!(last(&loads).2, Some(TreeStatus::Empty));
        loads.insert("c".into(), TreeLoad::Done(Rc::new(vec![TreeNode::new("c1", "Barn")])));
        assert_eq!(last(&loads), ("c1".into(), 2, None));
    }

    #[test]
    fn a_match_keeps_those_above_it() {
        let nodes = nodes();
        let kept = data(&nodes).matches(" CRANE ");
        assert_eq!(kept, set(&["a", "a2"]));
        assert_eq!(data(&nodes).rows(&set(&[]), Some(&kept)).len(), 2);
        assert_eq!(data(&nodes).above_chosen(&["b1".into()]), set(&["b"]));
    }

    #[test]
    fn a_branch_takes_its_middle_half_as_inside_and_a_leaf_splits_at_its_middle() {
        assert_eq!(drop_part(0.1, true), TreeDropPart::Before);
        assert_eq!(drop_part(0.5, true), TreeDropPart::Inside);
        assert_eq!(drop_part(0.9, true), TreeDropPart::After);
        assert_eq!(drop_part(0.4, false), TreeDropPart::Before);
        assert_eq!(drop_part(0.6, false), TreeDropPart::After);
    }

    #[test]
    fn a_node_moves_into_another_branch_and_within_its_own() {
        let nodes = nodes();
        let moved = move_tree_node(&nodes, "a2", Some("b"), 0);
        assert_eq!(ids(&moved[1].children), ["a2", "b1"]);
        let moved = move_tree_node(&nodes, "a1", Some("a"), 1);
        assert_eq!(ids(&moved[0].children), ["a2", "a1"]);
        assert_eq!(ids(&move_tree_node(&nodes, "b", None, 0)), ["b", "a", "c"]);
        let renamed = rename_tree_node(&nodes, "b1", "Boathouse");
        assert_eq!(renamed[1].children[0].label, "Boathouse");
    }

    #[test]
    fn a_node_never_goes_into_itself_or_where_it_is() {
        let nodes = nodes();
        let (data, order) = (data(&nodes), TreeOrder::default());
        let into = |id: &'static str, at| (Some(SharedString::from(id)), at);
        assert!(!data.can_move("a", &into("a", 0), &order));
        assert!(!data.can_move("a", &into("a1", 0), &order));
        assert!(!data.can_move("a1", &into("a", 0), &order));
        assert!(data.can_move("a1", &into("a", 1), &order));
        assert!(data.can_move("a1", &(None, 0), &order));
        let sorted = TreeOrder {
            sorted: true,
            ..TreeOrder::default()
        };
        assert!(!data.can_move("a1", &into("a", 1), &sorted));
    }

    #[test]
    fn a_key_moves_a_node_a_place_in_and_out() {
        let nodes = nodes();
        let key = |id, by| data(&nodes).key_place(id, by, &TreeOrder::default());
        assert_eq!(key("a1", KeyMove::Down), Some((Some("a".into()), 1)));
        assert_eq!(key("a1", KeyMove::Up), None);
        assert_eq!(key("a2", KeyMove::Out), Some((None, 1)));
        assert_eq!(key("b", KeyMove::In), Some((Some("a".into()), 2)));
        assert_eq!(key("a", KeyMove::In), None);
    }

    #[test]
    fn a_middle_cut_keeps_the_part_after_the_last_separator_or_the_last_words() {
        let label = "Harbor inventory count: Sheet 170";
        assert_eq!(&label[label_tail(label)..], ": Sheet 170");
        assert_eq!(tail_starts(label), [22, 23, 29]);
        let words = "Quarterly stock count of every warehouse";
        assert_eq!(&words[label_tail(words)..], " every warehouse");
        assert!(tail_starts("Inbox").is_empty());
    }
}

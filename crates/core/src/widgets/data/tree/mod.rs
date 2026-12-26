//! Tree (sokkel-design `parts/tree`): nodes in levels that open and close. The tree is one stop for Tab, and the arrows
//! move between its rows.

mod nodes;
mod row;

pub use nodes::{
    TreeDrop, TreeDropPart, TreeLoad, TreeLoads, TreeMove, TreeNode, TreeOrder, TreeRename, TreeRow, TreeSpot,
    TreeStatus, TreeTrail, drop_part, move_tree_node, rename_tree_node,
};

use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{
    App, DragMoveEvent, ElementId, Entity, Focusable as _, KeyDownEvent, Role, SharedString, Subscription, Task,
    WeakEntity, Window, div, prelude::*, px,
};

use super::{DragData, RangePress, RowHeights, range_select, rows_in_view};
use crate::parts::keep_focus;
use crate::{
    Icon, InputEvent, InputState, MenuItem, PaintExt, TextExt, TextRole, Tokens, col, focus, phrase, scroll_state,
    scrollbar, spinner, spoken, tokens, word,
};
use nodes::{KeyMove, TreeData, TreePlace};

/// How the user selects in a tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeMode {
    /// One row at a time.
    #[default]
    One,
    /// More than one row, with a checkbox on each row. A press changes the checkbox.
    Boxes,
    /// More than one row, without checkboxes, as in the hierarchy of an editor. A press selects only its row.
    Many,
    /// No selection.
    None,
}

/// A change of a row's toggle: the node, and whether the toggle is on now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeToggled {
    pub id: SharedString,
    pub on: bool,
}

/// A toggle at the end of each row, such as show and lock. It stays visible while it is on.
#[derive(Clone)]
pub struct TreeRowToggle {
    id: SharedString,
    label: SharedString,
    icon: Icon,
    icon_off: Icon,
    value: Rc<dyn Fn(&TreeNode) -> bool>,
    change: Option<Rc<dyn Fn(&TreeToggled, &mut Window, &mut App)>>,
}

impl TreeRowToggle {
    /// `value` tells whether the toggle is on for a row.
    pub fn new(
        id: impl Into<SharedString>,
        icon: Icon,
        label: impl Into<SharedString>,
        value: impl Fn(&TreeNode) -> bool + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            icon_off: icon,
            value: Rc::new(value),
            change: None,
        }
    }

    /// The icon while the toggle is off.
    pub fn icon_off(mut self, icon: Icon) -> Self {
        self.icon_off = icon;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&TreeToggled, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The state of the app's own search in the full hierarchy.
#[derive(Clone)]
pub enum TreeSearch {
    Waiting,
    Failed,
    Found(Rc<Vec<TreeTrail>>),
}

/// Opens the label of a row as a field, from an item of the row's menu.
pub type StartRename = Rc<dyn Fn(&mut Window, &mut App)>;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Select = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type Rename = Rc<dyn Fn(&TreeRename, &mut Window, &mut App) -> Answer>;

/// What the app says of a new name: why it is refused, at once or once it knows.
enum Answer {
    Now(Option<SharedString>),
    Later(Task<Result<(), SharedString>>),
}
type Moved = Rc<dyn Fn(&TreeMove, &mut Window, &mut App)>;
type Dropped = Rc<dyn Fn(&TreeDrop, &mut Window, &mut App)>;

/// A hierarchy that the user opens one level at a time. The tree is as high as its rows, and scrolls if its container
/// is less high.
#[derive(IntoElement)]
pub struct Tree {
    id: ElementId,
    label: SharedString,
    nodes: Rc<Vec<TreeNode>>,
    mode: TreeMode,
    selected: Vec<SharedString>,
    select: Option<Select>,
    open: Vec<SharedString>,
    open_on_choose: bool,
    query: SharedString,
    cut_middle: bool,
    loads: Option<TreeLoads>,
    load: Option<Rc<dyn Fn(&TreeNode, &mut Window, &mut App)>>,
    answers: Option<TreeSearch>,
    search_again: Option<Act>,
    trails: Vec<TreeTrail>,
    unavailable: Option<Rc<dyn Fn(&TreeNode) -> Option<SharedString>>>,
    actions: Option<Rc<dyn Fn(&TreeNode, StartRename) -> Vec<MenuItem>>>,
    rename: Option<Rename>,
    toggles: Vec<TreeRowToggle>,
    moved: Option<Moved>,
    can_move: Option<Rc<dyn Fn(&SharedString, Option<&SharedString>) -> bool>>,
    order: TreeOrder,
    drag_kind: SharedString,
    dropped: Option<Dropped>,
    accepts: Option<Rc<dyn Fn(&DragData) -> bool>>,
    node_of: Option<Rc<dyn Fn(&DragData) -> Option<SharedString>>>,
}

impl Tree {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, nodes: impl Into<Rc<Vec<TreeNode>>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            nodes: nodes.into(),
            mode: TreeMode::default(),
            selected: Vec::new(),
            select: None,
            open: Vec::new(),
            open_on_choose: false,
            query: SharedString::default(),
            cut_middle: false,
            loads: None,
            load: None,
            answers: None,
            search_again: None,
            trails: Vec::new(),
            unavailable: None,
            actions: None,
            rename: None,
            toggles: Vec::new(),
            moved: None,
            can_move: None,
            order: TreeOrder::default(),
            drag_kind: "tree".into(),
            dropped: None,
            accepts: None,
            node_of: None,
        }
    }

    pub fn mode(mut self, mode: TreeMode) -> Self {
        self.mode = mode;
        self
    }

    /// The selected ids. In [`TreeMode::One`], this is one id at most.
    pub fn selected<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.selected = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The branches that are open at the start.
    pub fn default_open<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.open = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Also opens a closed branch when the user chooses it.
    pub fn open_on_choose(mut self) -> Self {
        self.open_on_choose = true;
        self
    }

    /// Shows the rows whose label contains the text, with a mark on it, below the rows above them.
    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    /// Cuts a label that is too long before its last part, so that the labels of a series stay different.
    pub fn cut_middle(mut self) -> Self {
        self.cut_middle = true;
        self
    }

    /// The levels that are loaded up to now, for nodes with [`TreeNode::has_children`].
    pub fn loads(mut self, loads: TreeLoads) -> Self {
        self.loads = Some(loads);
        self
    }

    /// Called one time when the tree needs the children of a node, and again after a press on its retry button. The app
    /// puts the children in the loads.
    pub fn on_load(mut self, load: impl Fn(&TreeNode, &mut Window, &mut App) + 'static) -> Self {
        self.load = Some(Rc::new(load));
        self
    }

    /// The app itself answers the query, for the full hierarchy.
    pub fn answers(mut self, answers: impl Into<Option<TreeSearch>>) -> Self {
        self.answers = answers.into();
        self
    }

    pub fn on_search_again(mut self, again: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.search_again = Some(Rc::new(again));
        self
    }

    /// The places of selected nodes that are not loaded yet. The rows above those nodes then show a dash.
    pub fn trails(mut self, trails: impl IntoIterator<Item = TreeTrail>) -> Self {
        self.trails = trails.into_iter().collect();
        self
    }

    /// Why the user cannot choose a node, or `None` if they can.
    pub fn unavailable(mut self, reason: impl Fn(&TreeNode) -> Option<SharedString> + 'static) -> Self {
        self.unavailable = Some(Rc::new(reason));
        self
    }

    /// The menu of a row, from the button at its end or a right-click. The `rename` argument opens the field of the
    /// row.
    pub fn actions(mut self, actions: impl Fn(&TreeNode, StartRename) -> Vec<MenuItem> + 'static) -> Self {
        self.actions = Some(Rc::new(actions));
        self
    }

    /// Lets the user rename rows in their place, with F2, a double press or the menu. If the function returns a reason,
    /// the name is refused, and the reason shows below the field.
    pub fn on_rename(
        mut self,
        rename: impl Fn(&TreeRename, &mut Window, &mut App) -> Option<SharedString> + 'static,
    ) -> Self {
        self.rename = Some(Rc::new(move |to, window, cx| Answer::Now(rename(to, window, cx))));
        self
    }

    /// The same as [`Tree::on_rename`], for an app that gets the result later, as from a server. The field stays open
    /// until the task is done. If the user types more or presses Escape, the tree drops the task, which stops it.
    pub fn on_rename_later(
        mut self,
        rename: impl Fn(&TreeRename, &mut Window, &mut App) -> Task<Result<(), SharedString>> + 'static,
    ) -> Self {
        self.rename = Some(Rc::new(move |to, window, cx| Answer::Later(rename(to, window, cx))));
        self
    }

    pub fn toggle(mut self, toggle: TreeRowToggle) -> Self {
        self.toggles.push(toggle);
        self
    }

    /// Lets the user move rows, with a drag or with Alt and the arrows. [`move_tree_node`] makes the nodes after the
    /// move.
    pub fn on_move(mut self, moved: impl Fn(&TreeMove, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    pub fn can_move(mut self, can: impl Fn(&SharedString, Option<&SharedString>) -> bool + 'static) -> Self {
        self.can_move = Some(Rc::new(can));
        self
    }

    pub fn order(mut self, order: TreeOrder) -> Self {
        self.order = order;
        self
    }

    /// The kind of the rows for a drag, which other components use to accept them.
    pub fn drag_kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.drag_kind = kind.into();
        self
    }

    /// Accepts things that the user drags from other components.
    pub fn on_drop(mut self, dropped: impl Fn(&TreeDrop, &mut Window, &mut App) + 'static) -> Self {
        self.dropped = Some(Rc::new(dropped));
        self
    }

    pub fn accepts(mut self, accepts: impl Fn(&DragData) -> bool + 'static) -> Self {
        self.accepts = Some(Rc::new(accepts));
        self
    }

    /// The node of this tree that a thing from another component represents. The drop moves that node.
    pub fn node_of(mut self, node_of: impl Fn(&DragData) -> Option<SharedString> + 'static) -> Self {
        self.node_of = Some(Rc::new(node_of));
        self
    }

    fn data(&self) -> TreeData<'_> {
        TreeData {
            nodes: &self.nodes,
            loads: self.loads.as_ref(),
            asks: self.load.is_some(),
        }
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn shut(&self, node: &TreeNode) -> Option<SharedString> {
        self.unavailable.as_ref().and_then(|reason| reason(node))
    }

    /// The branches above chosen nodes that may not be here, by where they are said to sit.
    fn above_away(&self, seen: &[TreeTrail]) -> HashSet<SharedString> {
        let chosen: HashSet<&SharedString> = self.selected.iter().collect();
        let trails = self.trails.iter().chain(seen);
        trails
            .filter(|trail| chosen.contains(&trail.node.id))
            .flat_map(|trail| trail.above.iter().map(|node| node.id.clone()))
            .collect()
    }
}

fn same_loads(a: Option<&TreeLoads>, b: Option<&TreeLoads>) -> bool {
    let same = |a: &TreeLoad, b: &TreeLoad| match (a, b) {
        (TreeLoad::Done(a), TreeLoad::Done(b)) => Rc::ptr_eq(a, b),
        (TreeLoad::Loading, TreeLoad::Loading) | (TreeLoad::Failed, TreeLoad::Failed) => true,
        _ => false,
    };
    match (a, b) {
        (Some(a), Some(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(id, load)| b.get(id).is_some_and(|other| same(load, other)))
        }
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The nodes something was worked out of, to tell whether it still holds.
#[derive(Clone)]
struct Of {
    nodes: Rc<Vec<TreeNode>>,
    loads: Option<TreeLoads>,
    asks: bool,
}

impl Of {
    fn new(tree: &Tree) -> Self {
        Self {
            nodes: tree.nodes.clone(),
            loads: tree.loads.clone(),
            asks: tree.load.is_some(),
        }
    }

    fn holds(&self, tree: &Tree) -> bool {
        Rc::ptr_eq(&self.nodes, &tree.nodes)
            && self.asks == tree.load.is_some()
            && same_loads(self.loads.as_ref(), tree.loads.as_ref())
    }
}

/// The rows of a tree, kept while nothing they come from is another.
struct KeptRows {
    of: Of,
    open: HashSet<SharedString>,
    query: SharedString,
    rows: Rc<Vec<TreeRow>>,
}

/// The branches above what is chosen, kept the same way.
struct KeptMarks {
    of: Of,
    selected: Vec<SharedString>,
    above: Rc<HashSet<SharedString>>,
}

/// The row being renamed.
struct Renaming {
    node: TreeNode,
    input: Entity<InputState>,
    refusal: Option<SharedString>,
    /// The app has the name and has not answered yet.
    asked: Option<Task<()>>,
    _heard: Subscription,
}

/// Where a thing being dragged would go: the row it is over, or none for the ground under them.
#[derive(Clone, PartialEq)]
struct Drop {
    on: Option<SharedString>,
    part: TreeDropPart,
    place: TreePlace,
}

struct TreeState {
    open: HashSet<SharedString>,
    /// The row the keyboard is on.
    at: Option<SharedString>,
    anchor: Option<SharedString>,
    /// The chosen nodes the tree has opened to, or had pressed: another was chosen by the app.
    followed: HashSet<SharedString>,
    rows: Option<KeptRows>,
    marks: Option<KeptMarks>,
    /// What was last drawn, for what is heard outside of drawing.
    live: (Weak<Tree>, Weak<Vec<TreeRow>>),
    reveal: Option<SharedString>,
    over: Option<SharedString>,
    menu: Option<SharedString>,
    asked: HashSet<SharedString>,
    /// Search answers that were chosen, which keep saying what is above them.
    seen: Vec<TreeTrail>,
    renaming: Option<Renaming>,
    drop: Option<Drop>,
    dragged: Option<SharedString>,
    opening: Option<(SharedString, Task<()>)>,
    said: SharedString,
}

/// How long a closed branch is held with something dragged before it opens.
const OPEN_AFTER: Duration = Duration::from_millis(600);
const ROW: f32 = 32.0;

/// A tree as drawn, for its handlers.
#[derive(Clone)]
struct Shown {
    tree: Rc<Tree>,
    rows: Rc<Vec<TreeRow>>,
    state: Entity<TreeState>,
    focus: gpui::FocusHandle,
}

impl Shown {
    fn index(&self, id: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.status.is_none() && row.node.id == id)
    }

    /// The row the tree's one stop is on.
    fn at(&self, cx: &App) -> Option<usize> {
        let state = self.state.read(cx);
        let chosen = || self.tree.selected.iter().find_map(|id| self.index(id));
        let first = || self.rows.iter().position(|row| row.status.is_none());
        state
            .at
            .as_deref()
            .and_then(|id| self.index(id))
            .or_else(chosen)
            .or_else(first)
    }

    fn go(&self, id: &SharedString, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.at = Some(id.clone());
            state.reveal = Some(id.clone());
            cx.notify();
        });
    }

    fn open(&self, id: &SharedString, open: bool, window: &mut Window, cx: &mut App) {
        // a level that did not load is asked for again when it is opened again
        let failed = || matches!(self.tree.loads.as_ref()?.get(id)?, TreeLoad::Failed).then_some(());
        if let Some(load) = self.tree.load.clone().filter(|_| open && failed().is_some())
            && let Some(node) = self.tree.data().node(id)
        {
            load(node, window, cx);
        }
        self.state.update(cx, |state, cx| {
            if open {
                state.open.insert(id.clone());
            } else {
                state.open.remove(id);
            }
            cx.notify();
        });
    }

    fn pick(&self, row: &TreeRow, press: RangePress, window: &mut Window, cx: &mut App) {
        let tree = &self.tree;
        let id = &row.node.id;
        let had = tree.selected.contains(id);
        let Some(select) = tree.select.clone().filter(|_| had || tree.shut(&row.node).is_none()) else {
            return;
        };
        let next = match tree.mode {
            TreeMode::None => return,
            TreeMode::One => vec![id.clone()],
            TreeMode::Boxes | TreeMode::Many => {
                let order: Vec<_> = self
                    .rows
                    .iter()
                    .filter(|r| r.status.is_none())
                    .map(|r| r.node.id.clone())
                    .collect();
                let press = RangePress {
                    toggle: press.toggle || tree.mode == TreeMode::Boxes,
                    ..press
                };
                let anchor = self.state.read(cx).anchor.clone();
                let (mut next, anchor) = range_select(&order, &tree.selected, anchor.as_ref(), id, press);
                self.state.update(cx, |state, _| state.anchor = Some(anchor));
                // a run passes over the rows that cannot be chosen
                if tree.unavailable.is_some() {
                    let had: HashSet<&SharedString> = tree.selected.iter().collect();
                    let rows = self.rows.iter().filter(|row| row.status.is_none());
                    let rows: HashMap<&SharedString, &TreeNode> = rows.map(|row| (&row.node.id, &row.node)).collect();
                    next.retain(|id| had.contains(id) || rows.get(id).is_none_or(|node| tree.shut(node).is_none()));
                }
                next
            }
        };
        self.state
            .update(cx, |state, _| state.followed = next.iter().cloned().collect());
        select(&next, window, cx);
        window.refresh();
    }

    fn choose(&self, row: &TreeRow, press: RangePress, window: &mut Window, cx: &mut App) {
        let id = &row.node.id;
        let answer = match &self.tree.answers {
            Some(TreeSearch::Found(trails)) if row.trail.is_some() => trails.iter().find(|trail| trail.node.id == *id),
            _ => None,
        };
        self.state.update(cx, |state, cx| {
            state.at = Some(id.clone());
            if let Some(trail) = answer {
                state.open.extend(trail.above.iter().map(|node| node.id.clone()));
                state.seen.retain(|seen| seen.node.id != *id);
                state.seen.push(trail.clone());
                state.reveal = Some(id.clone());
            }
            cx.notify();
        });
        let shut = row.node.is_branch() && !self.state.read(cx).open.contains(id);
        if self.tree.open_on_choose && !self.tree.searching() && shut {
            self.open(id, true, window, cx);
        }
        self.pick(row, press, window, cx);
    }

    fn start_rename(&self, row: &TreeRow, window: &mut Window, cx: &mut App) {
        if self.tree.rename.is_none() || row.trail.is_some() || row.node.keeps_name {
            return;
        }
        let label = row.node.label.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(label));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        // the nodes may be others by the time it is left
        let (state, focus) = (self.state.downgrade(), self.focus.clone());
        let heard = window.subscribe(&input, cx, move |_, event, window, cx| {
            let Some(shown) = Shown::live(&state, &focus, cx) else {
                return;
            };
            match event {
                InputEvent::Change => shown.state.update(cx, |state, cx| {
                    if let Some(renaming) = &mut state.renaming {
                        renaming.refusal = None;
                        renaming.asked = None;
                    }
                    cx.notify();
                }),
                InputEvent::PressEnter { .. } => shown.keep_name(window, cx),
                InputEvent::Blur => {
                    let refused = |r: &Renaming| r.refusal.is_some();
                    if !shown.state.read(cx).renaming.as_ref().is_some_and(refused) {
                        shown.keep_name(window, cx);
                    }
                }
                InputEvent::Focus => {}
            }
        });
        self.state.update(cx, |state, cx| {
            state.at = Some(row.node.id.clone());
            state.renaming = Some(Renaming {
                node: row.node.clone(),
                input,
                refusal: None,
                asked: None,
                _heard: heard,
            });
            cx.notify();
        });
    }

    /// The tree as it was last drawn, while it is.
    fn live(state: &WeakEntity<TreeState>, focus: &gpui::FocusHandle, cx: &App) -> Option<Self> {
        let state = state.upgrade()?;
        let (tree, rows) = &state.read(cx).live;
        let (tree, rows) = (tree.upgrade()?, rows.upgrade()?);
        Some(Self {
            tree,
            rows,
            state,
            focus: focus.clone(),
        })
    }

    fn keep_name(&self, window: &mut Window, cx: &mut App) {
        let Some(Renaming {
            node,
            input,
            asked: None,
            ..
        }) = &self.state.read(cx).renaming
        else {
            return;
        };
        let (id, was, typed) = (node.id.clone(), node.label.clone(), input.read(cx).value());
        let name = typed.trim();
        let rename = self.tree.rename.clone();
        let answer = match rename.filter(|_| !name.is_empty() && name != was.as_ref()) {
            Some(rename) => {
                let name = name.to_owned().into();
                rename(&TreeRename { id, name }, window, cx)
            }
            None => Answer::Now(None),
        };
        match answer {
            Answer::Now(None) => self.end_rename(window, cx),
            Answer::Now(Some(refusal)) => self.refuse_name(refusal, cx),
            Answer::Later(answer) => {
                let (state, focus) = (self.state.downgrade(), self.focus.clone());
                let waits = window.spawn(cx, async move |cx| {
                    let answer = answer.await;
                    cx.update(|window, cx| {
                        let Some(shown) = Shown::live(&state, &focus, cx) else {
                            return;
                        };
                        match answer {
                            Ok(()) => shown.end_rename(window, cx),
                            Err(refusal) => shown.refuse_name(refusal, cx),
                        }
                    })
                    .ok();
                });
                self.state.update(cx, |state, _| {
                    if let Some(renaming) = &mut state.renaming {
                        renaming.asked = Some(waits);
                    }
                });
            }
        }
    }

    /// Says why under the field, which stays open.
    fn refuse_name(&self, refusal: SharedString, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            if let Some(renaming) = &mut state.renaming {
                renaming.refusal = Some(refusal);
                renaming.asked = None;
            }
            cx.notify();
        });
    }

    fn end_rename(&self, window: &mut Window, cx: &mut App) {
        let Some(renaming) = self.state.update(cx, |state, cx| {
            cx.notify();
            state.renaming.take()
        }) else {
            return;
        };
        if renaming.input.read(cx).focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
    }

    fn can_move(&self, id: &SharedString, to: &TreePlace) -> bool {
        let app = self.tree.can_move.as_ref().is_none_or(|can| can(id, to.0.as_ref()));
        app && self.tree.data().can_move(id, to, &self.tree.order)
    }

    fn move_by_key(&self, row: &TreeRow, by: KeyMove, window: &mut Window, cx: &mut App) {
        let tree = &self.tree;
        let id = &row.node.id;
        if tree.moved.is_none() || row.trail.is_some() || tree.searching() {
            return;
        }
        let Some(to) = tree
            .data()
            .key_place(id, by, &tree.order)
            .filter(|to| self.can_move(id, to))
        else {
            return;
        };
        let count = tree.data().count_with(id, to.0.as_deref(), &tree.order);
        let into = match &to.0 {
            Some(into) => tree.data().node(into).map_or(into.clone(), |node| node.label.clone()),
            None => word(cx, "tree.topLevel"),
        };
        let said = phrase(
            cx,
            "tree.moved",
            &[
                ("item", row.node.label.clone().into()),
                ("place", (to.1 + 1).into()),
                ("count", count.into()),
                ("into", into.into()),
            ],
        );
        self.state.update(cx, |state, cx| {
            state.open.extend(to.0.clone());
            state.at = Some(id.clone());
            state.reveal = Some(id.clone());
            state.said = said;
            cx.notify();
        });
        self.tell_moved(id, to, window, cx);
        window.refresh();
    }

    fn tell_moved(&self, id: &SharedString, to: TreePlace, window: &mut Window, cx: &mut App) {
        if let (Some(moved), Some(from)) = (&self.tree.moved, self.tree.data().place(id)) {
            let step = TreeMove {
                id: id.clone(),
                from: from.into(),
                to: to.into(),
            };
            moved(&step, window, cx);
        }
    }

    fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        if !self.focus.is_focused(window) {
            return;
        }
        let Some(row) = self.at(cx).map(|at| &self.rows[at]) else {
            return;
        };
        let held = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if held.platform || held.control {
            return;
        }
        if held.alt {
            let by = match key {
                "up" => KeyMove::Up,
                "down" => KeyMove::Down,
                "right" => KeyMove::In,
                "left" => KeyMove::Out,
                _ => return,
            };
            cx.stop_propagation();
            return self.move_by_key(row, by, window, cx);
        }
        let several = matches!(self.tree.mode, TreeMode::Boxes | TreeMode::Many);
        let searching = self.tree.searching();
        let id = &row.node.id;
        let branch = row.trail.is_none() && row.node.is_branch();
        let open = searching || self.state.read(cx).open.contains(id);
        let mut nodes = self.rows.iter().filter(|row| row.status.is_none());
        let to = match key {
            "down" => nodes.skip_while(|row| row.node.id != *id).nth(1),
            "up" => nodes.take_while(|row| row.node.id != *id).last(),
            "home" => nodes.next(),
            "end" => nodes.next_back(),
            "right" if branch && !open => {
                self.open(id, true, window, cx);
                None
            }
            "right" => nodes.find(|row| row.parent.as_ref() == Some(id)),
            "left" if branch && open && !searching => {
                self.open(id, false, window, cx);
                None
            }
            "left" => nodes.find(|other| Some(&other.node.id) == row.parent.as_ref()),
            "f2" => {
                self.start_rename(row, window, cx);
                None
            }
            "enter" | "space" => {
                let press = RangePress {
                    range: false,
                    toggle: key == "space" && several,
                };
                self.choose(row, press, window, cx);
                None
            }
            _ => return,
        };
        cx.stop_propagation();
        let Some(to) = to else { return };
        self.go(&to.node.id, cx);
        if held.shift && several && matches!(key, "up" | "down") {
            self.state.update(cx, |state, _| {
                state.anchor = state
                    .anchor
                    .take()
                    .filter(|a| self.index(a).is_some())
                    .or(Some(id.clone()));
            });
            let run = RangePress {
                range: true,
                toggle: false,
            };
            self.pick(to, run, window, cx);
        }
    }

    /// The tree's own node a drag moves.
    fn moving(&self, drag: &DragData) -> Option<SharedString> {
        if drag.from.as_ref() == Some(&self.tree.id) {
            return Some(drag.id.clone());
        }
        let id = self.tree.node_of.as_ref()?(drag)?;
        self.tree.data().node(&id).map(|node| node.id.clone())
    }

    pub(super) fn takes(&self, drag: &DragData) -> bool {
        let tree = &self.tree;
        if drag.from.as_ref() == Some(&tree.id) {
            return tree.moved.is_some();
        }
        (tree.dropped.is_some() || tree.node_of.is_some()) && tree.accepts.as_ref().is_none_or(|takes| takes(drag))
    }

    /// Where `drag` would go let go at `y`, counted from the first row's top.
    fn aim(&self, drag: &DragData, y: f32) -> Option<Drop> {
        let tree = &self.tree;
        let (data, order) = (tree.data(), &tree.order);
        let id = self.moving(drag);
        if !self.takes(drag) || (id.is_none() && tree.dropped.is_none()) {
            return None;
        }
        let drop = match self.rows.get((y / ROW).max(0.0) as usize) {
            Some(row) => {
                let branch = !tree.searching() && row.node.is_branch();
                let part = match row.status {
                    Some(_) => TreeDropPart::Inside,
                    None => drop_part((y / ROW).fract(), branch),
                };
                Drop {
                    on: Some(row.node.id.clone()),
                    part,
                    place: data.drop_place(id.as_deref(), row, part, order)?,
                }
            }
            None => Drop {
                on: None,
                part: TreeDropPart::Inside,
                place: data.end(id.as_deref(), order),
            },
        };
        id.is_none_or(|id| self.can_move(&id, &drop.place)).then_some(drop)
    }

    fn follow(&self, event: &DragMoveEvent<DragData>, scroll: &gpui::ScrollHandle, cx: &mut App) {
        let inside = event.bounds.contains(&event.event.position);
        let y = event.event.position.y - event.bounds.top() - scroll.offset().y;
        let drop = inside.then(|| self.aim(event.drag(cx), y.into())).flatten();
        let dragged = event.drag(cx).clone();
        let dragged = (dragged.from.as_ref() == Some(&self.tree.id)).then_some(dragged.id);
        let held = drop
            .as_ref()
            .filter(|drop| drop.part == TreeDropPart::Inside)
            .and_then(|drop| drop.on.clone());
        self.state.update(cx, |state, cx| {
            if state.drop != drop || state.dragged != dragged {
                state.drop = drop;
                state.dragged = dragged;
                cx.notify();
            }
            // a closed branch opens once it is held a moment
            let held = held.filter(|id| !state.open.contains(id));
            if state.opening.as_ref().map(|(id, _)| id) != held.as_ref() {
                state.opening = held.map(|id| {
                    let opens = id.clone();
                    let task = cx.spawn(async move |state, cx| {
                        cx.background_executor().timer(OPEN_AFTER).await;
                        let _ = state.update(cx, |state, cx| {
                            state.open.insert(opens);
                            cx.notify();
                        });
                    });
                    (id, task)
                });
            }
        });
    }

    fn land(&self, drag: &DragData, window: &mut Window, cx: &mut App) {
        let landed = self.state.update(cx, |state, cx| {
            cx.notify();
            state.opening = None;
            state.drop.take()
        });
        let Some(Drop { place, .. }) = landed else {
            return;
        };
        match (self.moving(drag), &self.tree.dropped) {
            (Some(id), _) => self.tell_moved(&id, place, window, cx),
            (None, Some(dropped)) => {
                let drop = TreeDrop {
                    drag: drag.clone(),
                    to: place.into(),
                };
                dropped(&drop, window, cx);
            }
            _ => {}
        }
    }
}

impl TreeState {
    fn new(open: &[SharedString]) -> Self {
        Self {
            open: open.iter().cloned().collect(),
            at: None,
            anchor: None,
            followed: HashSet::new(),
            rows: None,
            marks: None,
            live: Default::default(),
            reveal: None,
            over: None,
            menu: None,
            asked: HashSet::new(),
            seen: Vec::new(),
            renaming: None,
            drop: None,
            dragged: None,
            opening: None,
            said: SharedString::default(),
        }
    }

    /// The branches above what is chosen, worked out anew when the nodes or the choice are others;
    /// then the tree opens to what the app chose and scrolls to it, once its node is here.
    fn follow_choice(&mut self, tree: &Tree) -> Rc<HashSet<SharedString>> {
        if let Some(marks) = &self.marks
            && marks.selected == tree.selected
            && marks.of.holds(tree)
        {
            return marks.above.clone();
        }
        let chosen: HashSet<&SharedString> = tree.selected.iter().collect();
        self.seen.retain(|trail| chosen.contains(&trail.node.id));
        self.followed.retain(|id| chosen.contains(id));
        let new: HashSet<&SharedString> = chosen.into_iter().filter(|id| !self.followed.contains(*id)).collect();
        if !new.is_empty() {
            let (found, above) = tree.data().found(&new);
            if !found.is_empty() {
                self.open.extend(above);
                self.at = tree.selected.iter().find(|id| found.contains(id)).cloned();
                self.reveal = self.at.clone();
                self.followed.extend(found.into_iter().cloned());
            }
        }
        let above = match tree.mode {
            TreeMode::Boxes => tree.data().above_chosen(&tree.selected),
            _ => HashSet::new(),
        };
        let above = Rc::new(above);
        self.marks = Some(KeptMarks {
            of: Of::new(tree),
            selected: tree.selected.clone(),
            above: above.clone(),
        });
        above
    }

    /// The rows shown, worked out anew when the nodes, what is open or the query are others.
    fn rows(&mut self, tree: &Tree) -> Rc<Vec<TreeRow>> {
        if let Some(kept) = &self.rows
            && kept.open == self.open
            && kept.query == tree.query
            && kept.of.holds(tree)
        {
            return kept.rows.clone();
        }
        let matches = tree.searching().then(|| tree.data().matches(&tree.query));
        let rows = Rc::new(tree.data().rows(&self.open, matches.as_ref()));
        self.rows = Some(KeptRows {
            of: Of::new(tree),
            open: self.open.clone(),
            query: tree.query.clone(),
            rows: rows.clone(),
        });
        rows
    }
}

impl RenderOnce for Tree {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        keep_focus(self.id.clone(), &own.handle, &own.handle, window, cx);
        let scroll = scroll_state(self.id.clone(), window, cx);
        let state = window.use_keyed_state((self.id.clone(), "tree"), cx, |_, _| TreeState::new(&self.open));
        let tree = Rc::new(self);
        let above = state.update(cx, |state, _| {
            if let Some(loads) = &tree.loads {
                state.asked.retain(|id| !loads.contains_key(id));
            }
            state.follow_choice(&tree)
        });

        let searching = tree.searching();
        let rows = match &tree.answers {
            Some(TreeSearch::Found(trails)) if searching => Rc::new(trails.iter().map(TreeRow::found).collect()),
            Some(_) if searching => Rc::default(),
            _ => state.update(cx, |state, _| state.rows(&tree)),
        };
        state.update(cx, |state, _| {
            state.live = (Rc::downgrade(&tree), Rc::downgrade(&rows));
        });
        let note = match &tree.answers {
            Some(TreeSearch::Waiting) if searching => Some(searching_note(&t, cx)),
            Some(TreeSearch::Failed) if searching => Some(failed_note(tree.search_again.clone(), &t, window, cx)),
            _ if rows.is_empty() && searching => Some(
                div()
                    .px(px(8.0))
                    .py(px(24.0))
                    .text_center()
                    .paint(t.paint("tree.base.rest.note"))
                    .child(word(cx, "tree.empty"))
                    .into_any_element(),
            ),
            _ => None,
        };
        if let Some(load) = &tree.load {
            let wanted = rows.iter().filter(|row| row.status == Some(TreeStatus::Loading));
            for row in wanted {
                let known = tree
                    .loads
                    .as_ref()
                    .is_some_and(|loads| loads.contains_key(&row.node.id));
                if !known && state.update(cx, |state, _| state.asked.insert(row.node.id.clone())) {
                    let (load, node) = (load.clone(), row.node.clone());
                    window.defer(cx, move |window, cx| load(&node, window, cx));
                }
            }
        }

        let shown = Shown {
            tree: tree.clone(),
            rows,
            state: state.clone(),
            focus: own.handle.clone(),
        };
        let reveal = state
            .update(cx, |state, _| state.reveal.take())
            .and_then(|id| shown.index(&id));
        let top = state.read(cx).drop.as_ref().is_some_and(|drop| drop.on.is_none()) && cx.has_active_drag();
        let away = match tree.mode {
            TreeMode::Boxes => tree.above_away(&state.read(cx).seen),
            _ => HashSet::new(),
        };
        let heights = RowHeights::Even(shown.rows.len(), px(ROW));
        let list = {
            let shown = shown.clone();
            let t = t.clone();
            rows_in_view(heights, move |range, width, window, cx| {
                let at = shown.at(cx);
                range
                    .map(|nth| {
                        let id = &shown.rows[nth].node.id;
                        let mixed = above.contains(id) || away.contains(id);
                        shown.draw(nth, at == Some(nth), own.visible, mixed, width, &t, window, cx)
                    })
                    .collect()
            })
            .reveal(reveal, &scroll)
        };
        let drops = tree.moved.is_some() || tree.dropped.is_some();
        let said = state.read(cx).said.clone();

        col()
            .relative()
            .w_full()
            .min_h_0()
            .max_h_full()
            .text_role(&t, TextRole::Body)
            .child(spoken((tree.id.clone(), "said"), said))
            .child(
                col()
                    .id(tree.id.clone())
                    .role(Role::Tree)
                    .aria_label(tree.label.clone())
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .track_focus(&shown.focus.clone().tab_stop(true))
                    .on_key_down({
                        let shown = shown.clone();
                        move |event, window, cx| shown.key(event, window, cx)
                    })
                    .when(drops, |el| {
                        let (follows, lands, scroll) = (shown.clone(), shown.clone(), scroll.clone());
                        el.flex_1()
                            .on_drag_move(move |event, _, cx| follows.follow(event, &scroll, cx))
                            .on_drop(move |drag: &DragData, window, cx| lands.land(drag, window, cx))
                    })
                    .child(list),
            )
            .children(note)
            .when_some(
                t.paint("tree.base.dropInside.row").ring.filter(|_| top),
                |el, (color, width)| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .corner(&t, "md")
                            .border(width)
                            .border_color(color),
                    )
                },
            )
            .child(scrollbar((tree.id.clone(), "bar"), &scroll, &t))
    }
}

fn searching_note(t: &Tokens, cx: &App) -> gpui::AnyElement {
    let words = word(cx, "tree.searching");
    row::note(t)
        .child(spinner("searching", px(14.0)))
        .child(words)
        .into_any_element()
}

fn failed_note(again: Option<Act>, t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
    row::note(t)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .paint(t.paint("tree.base.rest.failedRow"))
                .child(word(cx, "tree.searchFailed")),
        )
        .children(again.map(|again| row::retry("search-again".into(), again, t, window, cx)))
        .into_any_element()
}

//! Tree select (sokkel-design `parts/tree-select`): a field to choose from a hierarchy. Its list is a tree below a
//! search field.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, ElementId, Entity, FocusHandle, Focusable, Hsla, Role, SharedString, Subscription, Task, Window, div,
    prelude::*, px,
};
use gpui_base::input::{InputEvent, InputState};

use super::hold_open;
use crate::widgets::{search_list::search_bar, values::Change};
use crate::{
    Align, Field, Fielded, Focus, Outline, PaintExt, Place, Popover, Side, TextExt, TextRole, Tokens, Tooltip, Tree,
    TreeLoad, TreeLoads, TreeMode, TreeNode, TreeSearch, TreeTrail, Weight, col, focus, icons, phrase, popover_state,
    popup_surface, probe, ring, row, tokens, word,
};

/// Typing rests this long before the app hears what to search for.
const PAUSE: Duration = Duration::from_millis(250);

/// The field with its tree. A choice closes the list. With [`TreeSelect::multiple`], the rows have checkboxes, and the
/// list stays open.
#[derive(IntoElement)]
pub struct TreeSelect {
    field: Field,
    nodes: Rc<Vec<TreeNode>>,
    value: Vec<SharedString>,
    multiple: bool,
    optional: bool,
    focus: Option<FocusHandle>,
    placeholder: Option<SharedString>,
    unfolded: Vec<SharedString>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
    default_query: SharedString,
    loads: Option<TreeLoads>,
    load: Option<Rc<dyn Fn(&TreeNode, &mut Window, &mut App)>>,
    search: Option<TreeSearch>,
    hear: Option<Change<SharedString>>,
    trails: Vec<TreeTrail>,
    unavailable: Option<Rc<dyn Fn(&TreeNode) -> Option<SharedString>>>,
    change: Option<Change<[SharedString]>>,
}

impl Fielded for TreeSelect {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl TreeSelect {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, nodes: impl Into<Rc<Vec<TreeNode>>>) -> Self {
        Self {
            field: Field::new(id, label),
            nodes: nodes.into(),
            value: Vec::new(),
            multiple: false,
            optional: false,
            focus: None,
            placeholder: None,
            unfolded: Vec::new(),
            open: None,
            default_open: false,
            open_change: None,
            default_query: SharedString::default(),
            loads: None,
            load: None,
            search: None,
            hear: None,
            trails: Vec::new(),
            unavailable: None,
            change: None,
        }
    }

    /// The selected ids. Without [`TreeSelect::multiple`], this is one id at most.
    pub fn value<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.value = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// The user can also choose nothing. A Clear row is then at the top of the tree, in place of the button of the
    /// search.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// The focus handle, for a part that moves the focus to the field, as the issue count of a form does.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The branches that are open at the start, in addition to those that lead to a selected node.
    pub fn default_expanded<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.unfolded = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Whether the list is open, when the app controls it. Without it, the field controls this itself.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    pub fn default_query(mut self, query: impl Into<SharedString>) -> Self {
        self.default_query = query.into();
        self
    }

    /// The levels that are loaded up to now, as in [`Tree::loads`].
    pub fn loads(mut self, loads: impl Into<Option<TreeLoads>>) -> Self {
        self.loads = loads.into();
        self
    }

    /// Called one time when the tree needs the children of a node, and again after its retry button.
    pub fn on_load(mut self, load: impl Fn(&TreeNode, &mut Window, &mut App) + 'static) -> Self {
        self.load = Some(Rc::new(load));
        self
    }

    /// The app itself answers the search, for the full hierarchy. `hear` is called with the typed text when the user
    /// stops typing, and again after a retry. `answer` is the state of that search.
    pub fn search(
        mut self,
        answer: Option<TreeSearch>,
        hear: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.search = Some(answer.unwrap_or(TreeSearch::Waiting));
        self.hear = Some(Rc::new(hear));
        self
    }

    /// The places of selected nodes that are not loaded yet.
    pub fn trails(mut self, trails: impl IntoIterator<Item = TreeTrail>) -> Self {
        self.trails = trails.into_iter().collect();
        self
    }

    /// Why the user cannot choose a node, or `None` if they can.
    pub fn unavailable(mut self, reason: impl Fn(&TreeNode) -> Option<SharedString> + 'static) -> Self {
        self.unavailable = Some(Rc::new(reason));
        self
    }
}

/// The labels from the top level down to each of `ids`, over the levels loaded: one walk for all of
/// them, which ends at the last one found.
fn paths(nodes: &[TreeNode], loads: Option<&TreeLoads>, ids: &[SharedString]) -> Vec<Option<Vec<SharedString>>> {
    struct Walk<'a> {
        loads: Option<&'a TreeLoads>,
        wanted: HashMap<&'a SharedString, usize>,
        above: Vec<&'a SharedString>,
        found: Vec<Option<Vec<SharedString>>>,
    }

    impl<'a> Walk<'a> {
        fn over(&mut self, nodes: &'a [TreeNode]) {
            for node in nodes {
                if self.wanted.is_empty() {
                    return;
                }
                self.above.push(&node.label);
                if let Some(at) = self.wanted.remove(&node.id) {
                    self.found[at] = Some(self.above.iter().copied().cloned().collect());
                }
                self.over(&node.children);
                if let Some(TreeLoad::Done(children)) = self.loads.and_then(|loads| loads.get(&node.id)) {
                    self.over(children);
                }
                self.above.pop();
            }
        }
    }

    let mut walk = Walk {
        loads,
        wanted: ids.iter().enumerate().map(|(at, id)| (id, at)).collect(),
        above: Vec::new(),
        found: vec![None; ids.len()],
    };
    walk.over(nodes);
    walk.found
}

/// What is typed over the tree, and where the search's own answers sit once they are chosen.
struct Own {
    input: Entity<InputState>,
    query: SharedString,
    picked: Vec<TreeTrail>,
    hear: Option<Change<SharedString>>,
    pause: Task<()>,
    _typed: Subscription,
}

impl Own {
    fn new(query: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(word(cx, "treeSelect.search"))
                .default_value(query.clone())
        });
        let typed = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| {
            let query = input.read(cx).value();
            if !matches!(event, InputEvent::Change) || query == this.query {
                return;
            }
            this.query = query.clone();
            cx.notify();
            let Some(hear) = this.hear.clone() else { return };
            this.pause = cx.spawn_in(window, async move |_, cx| {
                cx.background_executor().timer(PAUSE).await;
                cx.update(|window, cx| hear(&query, window, cx)).ok();
            });
        });
        Self {
            input,
            query,
            picked: Vec::new(),
            hear: None,
            pause: Task::ready(()),
            _typed: typed,
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(SharedString::default(), window, cx));
        // the input says nothing of a text it was given
        self.pause = Task::ready(());
        if !std::mem::take(&mut self.query).is_empty()
            && let Some(hear) = self.hear.clone()
        {
            window.defer(cx, move |window, cx| hear(&SharedString::default(), window, cx));
        }
    }
}

/// An x and Clear: beside the search, or as the tree's first row.
struct Clear {
    id: ElementId,
    /// The row, which stands for choosing nothing.
    row: bool,
    chosen: bool,
    press: Rc<dyn Fn(&mut Window, &mut App)>,
}

impl Clear {
    fn draw(self, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let words = word(cx, "treeSelect.clear");
        let own = focus(self.id.clone(), window, cx);
        let piece = if self.row { "clearRow" } else { "clear" };
        let paint = |state: &str| t.paint(&format!("tree-select.base.{state}.{piece}"));
        let (rest, hover) = match self.chosen {
            true => ("chosen", "chosen+hover"),
            false => ("rest", "hover"),
        };
        let hover = paint(hover);
        let (radius, outline) = if self.row {
            let ring = paint("rowFocus").ring.map(|(color, width)| Outline {
                color,
                width,
                offset: -width,
            });
            (t.length("radius-md"), ring)
        } else {
            (t.radius("sm"), Some(crate::focus_outline(t)))
        };
        let face = icons::X.size(px(14.0));
        let press = self.press;
        row()
            .id(self.id)
            .role(Role::Button)
            .aria_label(words.clone())
            .when(self.row, |c| c.aria_toggled(self.chosen.into()))
            .relative()
            .flex_none()
            .rounded(radius)
            .cursor_pointer()
            .map(|c| match self.row {
                true => c
                    .h(px(32.0))
                    .w_full()
                    .pl(px(4.0))
                    .pr(px(8.0))
                    .gap(px(6.0))
                    .text_role(t, TextRole::Body)
                    .child(row().flex_none().square(px(20.0)).justify_center().child(face)),
                false => c.gap(px(4.0)).text_role(t, TextRole::Help).child(face),
            })
            .when(self.chosen, |c| c.weight(t, Weight::Medium))
            .paint(paint(rest))
            .hover(|c| c.paint(hover))
            .track_focus(&own.handle.tab_stop(true))
            .on_click(move |_, window, cx| press(window, cx))
            .child(words.clone())
            .when_some(outline.filter(|_| own.visible), |c, outline| {
                c.child(ring(outline, radius, px(0.0)))
            })
            .child(probe(words))
    }
}

/// What the closed field says of the choice, and its whole text once cut.
fn said(
    names: &[Vec<SharedString>],
    placeholder: SharedString,
    inks: [Option<Hsla>; 2],
    t: &Tokens,
) -> impl IntoElement + use<> {
    let [muted, quiet] = inks;
    let line = row().flex_1().min_w_0().items_start().gap(px(6.0));
    match names {
        [] => line.child(
            div()
                .truncate()
                .when_some(muted, |d, ink| d.text_color(ink))
                .child(placeholder),
        ),
        [path] => {
            let (label, above) = path.split_last().expect("a path has its node");
            let drop = t.role(TextRole::Body).baseline() - t.role(TextRole::Help).baseline();
            line.child(div().min_w_0().truncate().child(label.clone()))
                .when(!above.is_empty(), |line| {
                    line.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .mt(drop)
                            .text_role(t, TextRole::Help)
                            .when_some(quiet, |d, ink| d.text_color(ink))
                            .child(above.join(" / ")),
                    )
                })
        }
        several => line.child(div().truncate().child(listed(several))),
    }
}

fn listed(names: &[Vec<SharedString>]) -> String {
    let labels: Vec<&str> = names
        .iter()
        .filter_map(|path| path.last())
        .map(SharedString::as_ref)
        .collect();
    labels.join(", ")
}

impl RenderOnce for TreeSelect {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("tree-select.base.{state}.{piece}"));
        let field = self.field;
        let id = field.id.clone();
        let own = {
            let query = self.default_query;
            window.use_keyed_state((id.clone(), "own"), cx, move |window, cx| Own::new(query, window, cx))
        };
        own.update(cx, |own, _| own.hear = self.hear.clone());
        let trails: Vec<TreeTrail> = self.trails.iter().chain(&own.read(cx).picked).cloned().collect();
        let names: Vec<Vec<SharedString>> = paths(&self.nodes, self.loads.as_ref(), &self.value)
            .into_iter()
            .zip(&self.value)
            .map(|(loaded, id)| {
                let trail = trails.iter().find(|trail| trail.node.id == *id);
                let trailed = trail.map(|trail| {
                    let above = trail.above.iter().chain([&trail.node]);
                    above.map(|node| node.label.clone()).collect()
                });
                loaded.or(trailed).unwrap_or_else(|| vec![id.clone()])
            })
            .collect();

        let list = popover_state((id.clone(), "list"), window, cx);
        hold_open(&list, &id, self.open, self.open_change, window, cx);
        let focus = match self.focus {
            Some(handle) => Focus::of(handle, window),
            None => focus((id.clone(), "control"), window, cx),
        };
        let shut = field.shut();
        let look = match (field.tone(), focus.visible) {
            (None, false) => paint("rest", "trigger"),
            (None, true) => paint("focus", "trigger"),
            (Some(_), _) => t.paint(&format!("text-field.base.{}.control", field.state(focus.visible))),
        };
        let radius = t.radius("control");
        let placeholder = self.placeholder.unwrap_or_else(|| word(cx, "treeSelect.placeholder"));
        let count = names.len();
        let name: SharedString = match count {
            0 => field.label.clone(),
            _ => format!("{}, {}", field.label, listed(&names)).into(),
        };
        let inks = [paint("placeholder", "value").ink, paint("rest", "path").ink];
        let trigger = row()
            .id((id.clone(), "trigger"))
            .role(Role::ComboBox)
            .aria_label(name)
            .aria_expanded(list.is_open(cx))
            .relative()
            .w_full()
            .min_w_0()
            .h(t.target(t.density("control")))
            .pl(px(10.0))
            .pr(field.end_pad(px(10.0)))
            .gap(px(8.0))
            .border_1()
            .rounded(radius)
            .text_role(&t, TextRole::Body)
            .paint(look)
            .child(said(&names, placeholder, inks, &t))
            .when(count > 1, |c| {
                c.child(
                    div()
                        .id("count")
                        .aria_label(phrase(cx, "treeSelect.selected", &[("count", count.into())]))
                        .flex_none()
                        .text_role(&t, TextRole::Help)
                        .tabular()
                        .paint(paint("rest", "count"))
                        .child(count.to_string()),
                )
            })
            .child(icons::CHEVRONS_UP_DOWN.size(px(16.0)).ink(paint("rest", "chevron").ink))
            .when_some(look.ring, |c, (color, width)| {
                c.child(crate::widgets::field::halo(color, width, radius))
            })
            .child(probe(field.label.clone()));
        if shut {
            let trigger = trigger.opacity(t.number("disabled-opacity")).cursor_not_allowed();
            let control = div().relative().w_full().child(trigger);
            let framed = field.clone().frame(control, None, window, cx);
            return field.explain(framed, window, cx);
        }
        let trigger = trigger
            .track_focus(&focus.handle.clone().tab_stop(true))
            .when(!field.busy, |c| c.cursor_pointer().on_click(list.toggles()));
        let trigger = match count {
            0 | 1 => trigger.into_any_element(),
            _ => Tooltip::new(listed(&names))
                .on((id.clone(), "names"), false, trigger, window, cx)
                .into_any_element(),
        };

        let change: Change<[SharedString]> = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let place = Place::new(Side::Bottom, Align::Start);
        let (label, nodes, value) = (field.label.clone(), self.nodes, self.value);
        let (multiple, optional) = (self.multiple, self.optional);
        let (loads, load, search, hear) = (self.loads, self.load, self.search, self.hear);
        let (unfolded, unavailable) = (self.unfolded, self.unavailable);
        let above: Vec<SharedString> = trails
            .iter()
            .filter(|trail| value.contains(&trail.node.id))
            .flat_map(|trail| trail.above.iter().map(|node| node.id.clone()))
            .collect();
        let part = id.clone();
        let popover = Popover::new((id, "list"))
            .held_by(&list)
            .place(place)
            .default_open(self.default_open)
            .trigger(move |_, _, _| trigger)
            .content(move |list, room, window, cx| {
                let t = tokens(window, cx);
                let (input, query) = {
                    let own = own.read(cx);
                    (own.input.clone(), own.query.clone())
                };
                let entry = input.focus_handle(cx);
                window.use_keyed_state((part, "focused"), cx, move |window, cx| window.focus(&entry, cx));

                let clear = |row: bool, window: &mut Window, cx: &mut App| {
                    let (change, list) = (change.clone(), list.clone());
                    Clear {
                        id: if row { "clear row" } else { "clear" }.into(),
                        row,
                        chosen: row && value.is_empty(),
                        press: Rc::new(move |window, cx| {
                            change(&[], window, cx);
                            if row {
                                list.hide(window, cx);
                            }
                        }),
                    }
                    .draw(&t, window, cx)
                };
                let bar = search_bar(&input, &t, cx);
                let bar = match !value.is_empty() && !optional {
                    true => bar.child(clear(false, window, cx)),
                    false => bar,
                };
                let nothing = (optional && query.trim().is_empty()).then(|| clear(true, window, cx));
                let found = match &search {
                    Some(TreeSearch::Found(found)) => found.clone(),
                    _ => Rc::default(),
                };
                let pick = {
                    let (list, own) = (list.clone(), own.clone());
                    move |ids: &[SharedString], window: &mut Window, cx: &mut App| {
                        own.update(cx, |own, cx| {
                            own.picked.retain(|trail| ids.contains(&trail.node.id));
                            for trail in found.iter().filter(|trail| ids.contains(&trail.node.id)) {
                                if own.picked.iter().all(|held| held.node.id != trail.node.id) {
                                    own.picked.push(trail.clone());
                                }
                            }
                            if !multiple {
                                own.clear(window, cx);
                            }
                        });
                        change(ids, window, cx);
                        if !multiple {
                            list.hide(window, cx);
                        }
                    }
                };
                let mode = if multiple { TreeMode::Boxes } else { TreeMode::One };
                let mut tree = Tree::new("tree", label, nodes)
                    .mode(mode)
                    .selected(value.iter().cloned())
                    .default_open(unfolded.into_iter().chain(above))
                    .query(query.clone())
                    .answers(search)
                    .trails(trails)
                    .on_select(pick);
                if let Some(loads) = loads {
                    tree = tree.loads(loads);
                }
                if let Some(load) = load {
                    tree = tree.on_load(move |node, window, cx| load(node, window, cx));
                }
                if let Some(reason) = unavailable {
                    tree = tree.unavailable(move |node| reason(node));
                }
                if let Some(hear) = hear {
                    tree = tree.on_search_again(move |window, cx| hear(&query, window, cx));
                }
                popup_surface(&t)
                    .w(room.trigger.size.width.max(px(288.0)))
                    .child(bar)
                    .child(
                        col()
                            .min_h_0()
                            .max_h((room.height(&place) - px(40.0)).min(px(320.0)))
                            .p(px(4.0))
                            .children(nothing)
                            .child(tree),
                    )
            });
        let control = div().relative().w_full().min_w_0().child(popover);
        field.frame(control, Some(focus.handle), window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_named_with_its_path() {
        let nodes = [TreeNode::new("harbor", "Harbor").children([
            TreeNode::new("north", "North pier").children([TreeNode::new("n1", "Dock 1")]),
            TreeNode::new("south", "South pier").has_children(),
        ])];
        let loads = TreeLoads::from([(
            "south".into(),
            TreeLoad::Done(Rc::new(vec![TreeNode::new("s4", "Dock 4")])),
        )]);
        let named = paths(&nodes, Some(&loads), &["s4".into(), "gone".into(), "n1".into()]);
        let named: Vec<_> = named
            .into_iter()
            .map(|path| path.map(|path| path.join(" / ")))
            .collect();
        assert_eq!(named[0].as_deref(), Some("Harbor / South pier / Dock 4"));
        assert_eq!(named[1], None);
        assert_eq!(named[2].as_deref(), Some("Harbor / North pier / Dock 1"));
    }
}

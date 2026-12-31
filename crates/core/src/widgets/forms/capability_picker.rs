//! Capability picker (sokkel-ui `CapabilityPicker`): one item from a list, found by its words and by what it can do.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, Focusable as _, KeyDownEvent, Pixels, Role, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_base::input::{MoveEnd, MoveHome, MoveToEnd, MoveToStart};

use crate::parts::{in_text, keep_focus};
use crate::{
    Icon, Input, InputEvent, InputState, RowHeights, TextExt, TextRole, Tokens, Weight, col, focus, focus_outline,
    icons, name_input, noted, probe, ring, row, rows_in_view, scroll_area, scroll_state, style_input, tokens, word,
};

/// One item of the picker. Its code is its id.
#[derive(Clone, Debug, PartialEq)]
pub struct PickerItem {
    code: SharedString,
    name: Option<SharedString>,
    description: Option<SharedString>,
    group: Option<SharedString>,
    capabilities: Vec<SharedString>,
    icon: Option<Icon>,
}

impl PickerItem {
    pub fn new(code: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            name: None,
            description: None,
            group: None,
            capabilities: Vec::new(),
            icon: None,
        }
    }

    /// The title of the row. Without it, the title is the code.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The heading above the item. Items without a group have the heading "Other".
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// The ids of the things that the item can do.
    pub fn capabilities<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.capabilities = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Whether the item can do all that is `chosen`, and has the query, in lower case, in its words.
    fn matches(&self, chosen: &[SharedString], query: &str) -> bool {
        let has = |text: &SharedString| text.to_lowercase().contains(query);
        chosen.iter().all(|id| self.capabilities.contains(id))
            && (query.is_empty()
                || has(&self.code)
                || self.name.as_ref().is_some_and(has)
                || self.description.as_ref().is_some_and(has))
    }
}

/// A thing that some items can do, which is a chip above the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capability {
    id: SharedString,
    label: SharedString,
}

impl Capability {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    Group(SharedString),
    /// An item by its place in the app's list, and whether it is the first of its group.
    Item {
        at: usize,
        first: bool,
    },
}

/// What the filters leave.
#[derive(Debug, Default, PartialEq)]
struct Found {
    lines: Vec<Line>,
    /// The places in `lines` that have an item.
    rows: Vec<usize>,
    /// How many of the items left have each capability.
    left: HashMap<SharedString, usize>,
}

fn find(items: &[PickerItem], chosen: &[SharedString], query: &str, other: &SharedString) -> Found {
    let query = query.trim().to_lowercase();
    let mut groups: Vec<(SharedString, Vec<usize>)> = Vec::new();
    let mut places: HashMap<SharedString, usize> = HashMap::new();
    let mut left = HashMap::new();
    for (at, item) in items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.matches(chosen, &query))
    {
        let group = item.group.as_ref().unwrap_or(other);
        let place = *places.entry(group.clone()).or_insert_with(|| {
            groups.push((group.clone(), Vec::new()));
            groups.len() - 1
        });
        groups[place].1.push(at);
        let able: HashSet<&SharedString> = item.capabilities.iter().collect();
        for id in able {
            *left.entry(id.clone()).or_insert(0) += 1;
        }
    }
    let mut found = Found {
        left,
        ..Found::default()
    };
    for (group, items) in groups {
        found.lines.push(Line::Group(group));
        for (nth, at) in items.into_iter().enumerate() {
            found.rows.push(found.lines.len());
            found.lines.push(Line::Item { at, first: nth == 0 });
        }
    }
    found
}

/// Where a key moves the highlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Next,
    Back,
    First,
    Last,
    NextGroup,
    GroupBack,
}

impl Found {
    /// The row after a step from the row at `from`. The step stops at the ends.
    fn step(&self, from: usize, step: Step) -> usize {
        let last = self.rows.len().saturating_sub(1);
        let opens = |row: &usize| matches!(self.lines[self.rows[*row]], Line::Item { first: true, .. });
        match step {
            Step::Next => (from + 1).min(last),
            Step::Back => from.saturating_sub(1),
            Step::First => 0,
            Step::Last => last,
            Step::NextGroup => (from + 1..=last).find(opens).unwrap_or(from),
            Step::GroupBack => {
                let own = (0..=from).rev().find(opens).unwrap_or(0);
                (0..own).rev().find(opens).unwrap_or(from)
            }
        }
    }
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A list from which the user picks one item, with two filters. One is a search in the code, the name and the
/// description. The other is a row of chips, one for each thing that an item can do. The list keeps only the items that
/// can do all that is chosen. Each chip shows how many items it leaves, and the user cannot press it when it leaves
/// none.
///
/// The arrows move the highlight, Alt and an arrow moves it by a group, and Enter picks the highlighted item. The
/// picker has no frame, and its list scrolls in the height that its container gives.
#[derive(IntoElement)]
pub struct CapabilityPicker {
    id: ElementId,
    items: Rc<Vec<PickerItem>>,
    capabilities: Vec<Capability>,
    query: SharedString,
    chosen: Vec<SharedString>,
    pick: Option<Pick>,
}

impl CapabilityPicker {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl Into<Rc<Vec<PickerItem>>>,
        capabilities: impl IntoIterator<Item = Capability>,
    ) -> Self {
        Self {
            id: id.into(),
            items: items.into(),
            capabilities: capabilities.into_iter().collect(),
            query: SharedString::default(),
            chosen: Vec::new(),
            pick: None,
        }
    }

    /// The text in the search at the start.
    pub fn default_query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    /// The ids of the chips that are on at the start.
    pub fn default_capabilities<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.chosen = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Called with the code of the item that the user picks.
    pub fn on_select(mut self, pick: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(pick));
        self
    }
}

struct Held {
    input: Entity<InputState>,
    chosen: Vec<SharedString>,
    /// The code of the highlighted item.
    lit: Option<SharedString>,
    /// The line to scroll to, once.
    reveal: Option<usize>,
    /// The heights of the drawn rows, by code.
    heights: HashMap<SharedString, Pixels>,
    /// What `found` was made from.
    items: Rc<Vec<PickerItem>>,
    other: SharedString,
    found: Option<Rc<Found>>,
    _typed: Subscription,
}

impl Held {
    fn new(picker: &CapabilityPicker, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (query, words) = (picker.query.clone(), word(cx, "capabilityPicker.search"));
        let input = cx.new(|cx| InputState::new(window, cx).default_value(query).placeholder(words));
        let typed = cx.subscribe(&input, |held, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                held.found = None;
                cx.notify();
            }
        });
        Self {
            input,
            chosen: picker.chosen.clone(),
            lit: None,
            reveal: None,
            heights: HashMap::new(),
            items: picker.items.clone(),
            other: SharedString::default(),
            found: None,
            _typed: typed,
        }
    }

    /// What the filters leave. The items are read again only after they, the query or the chips change.
    fn found(&mut self, items: &Rc<Vec<PickerItem>>, cx: &App) -> Rc<Found> {
        let other = word(cx, "capabilityPicker.other");
        let same = Rc::ptr_eq(&self.items, items) || self.items == *items;
        if !same || self.other != other {
            (self.items, self.other, self.found) = (items.clone(), other, None);
        }
        if let Some(found) = &self.found {
            return found.clone();
        }
        let found = Rc::new(find(items, &self.chosen, &self.input.read(cx).value(), &self.other));
        self.found = Some(found.clone());
        // the highlighted row can have another place now
        let row = self.row(&found);
        self.reveal = found.rows.get(row).map(|line| if row == 0 { 0 } else { *line });
        found
    }

    /// The highlighted row: that of the highlighted item, or the first one after that item is filtered out.
    fn row(&self, found: &Found) -> usize {
        let is = |line: &usize| match &found.lines[*line] {
            Line::Item { at, .. } => Some(&self.items[*at].code) == self.lit.as_ref(),
            Line::Group(_) => false,
        };
        found.rows.iter().position(is).unwrap_or(0)
    }

    fn choose(&mut self, chosen: Vec<SharedString>, cx: &mut Context<Self>) {
        self.chosen = chosen;
        self.found = None;
        cx.notify();
    }

    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(found) = self.found.clone().filter(|found| !found.rows.is_empty()) else {
            return;
        };
        let from = self.row(&found);
        let to = found.step(from, step);
        let line = found.rows[to];
        if let Line::Item { at, first } = &found.lines[line] {
            self.lit = Some(self.items[*at].code.clone());
            // on the way up, the first row of a group brings its heading with it
            self.reveal = Some(if *first && to <= from { line - 1 } else { line });
        }
        cx.notify();
    }
}

fn step_of(event: &KeyDownEvent) -> Option<Step> {
    let keys = event.keystroke.modifiers;
    if keys.shift || keys.control || keys.function {
        return None;
    }
    Some(match (event.keystroke.key.as_str(), keys.platform, keys.alt) {
        ("down", false, false) => Step::Next,
        ("up", false, false) => Step::Back,
        ("down", true, false) | ("end", false, false) => Step::Last,
        ("up", true, false) | ("home", false, false) => Step::First,
        ("down", false, true) => Step::NextGroup,
        ("up", false, true) => Step::GroupBack,
        _ => return None,
    })
}

impl RenderOnce for CapabilityPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let held = window.use_keyed_state((self.id.clone(), "picker"), cx, |window, cx| {
            Held::new(&self, window, cx)
        });
        let found = held.update(cx, |held, cx| held.found(&self.items, cx));
        let current = held.read(cx).row(&found);
        let picked = found.rows.get(current).and_then(|line| match &found.lines[*line] {
            Line::Item { at, .. } => Some(self.items[*at].code.clone()),
            Line::Group(_) => None,
        });
        let steps = |step: Step| {
            let held = held.clone();
            move |cx: &mut App| {
                cx.stop_propagation();
                held.update(cx, |held, cx| held.step(step, cx));
            }
        };
        // the search field has keys of its own for these
        let (home, end) = (steps(Step::First), steps(Step::Last));
        let (start, finish) = (steps(Step::First), steps(Step::Last));
        let keys = {
            let (held, pick) = (held.clone(), self.pick.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if let Some(step) = step_of(event) {
                    held.update(cx, |held, cx| held.step(step, cx));
                } else if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() && in_text(window) {
                    if let (Some(code), Some(pick)) = (&picked, &pick) {
                        pick(code, window, cx);
                    }
                } else {
                    return;
                }
                cx.stop_propagation();
            }
        };
        let search = search_row(&held, &t, cx);
        let chips = self.chips(&held, &found, &t, window, cx);
        let list = self.list(&held, found, current, &t, window, cx);
        col()
            .id(self.id)
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(t.color("popover"))
            .text_color(t.color("popover-foreground"))
            .capture_action(move |_: &MoveHome, _, cx| home(cx))
            .capture_action(move |_: &MoveEnd, _, cx| end(cx))
            .capture_action(move |_: &MoveToStart, _, cx| start(cx))
            .capture_action(move |_: &MoveToEnd, _, cx| finish(cx))
            .on_key_down(keys)
            .child(search)
            .child(chips)
            .child(list)
    }
}

fn search_row(held: &Entity<Held>, t: &Tokens, cx: &mut App) -> Div {
    let input = held.read(cx).input.clone();
    let ink = crate::Paint {
        ink: Some(t.color("foreground")),
        ..Default::default()
    };
    style_input(&input, ink, t, cx);
    name_input(&input, Role::SearchInput, word(cx, "capabilityPicker.search"), cx);
    row()
        .flex_none()
        .h(t.target(t.px(40.0)))
        .px(t.px(12.0))
        .gap(t.px(8.0))
        .border_b_1()
        .border_color(t.color("border"))
        .text_role(t, TextRole::Sm)
        .text_size(px(t.typed(TextRole::Sm).size))
        .child(icons::SEARCH.size(t.px(16.0)).ink(t.color("muted-foreground")))
        .child(div().flex_1().min_w_0().child(Input::new(&input)))
}

impl CapabilityPicker {
    fn chips(
        &self,
        held: &Entity<Held>,
        found: &Found,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        // a press can take away the button for all the filters, or leave a chip that the user cannot press again
        let around = focus((self.id.clone(), "chips"), window, cx).handle;
        let input = held.read(cx).input.focus_handle(cx);
        keep_focus((self.id.clone(), "chips"), &around, &input, window, cx);
        let chosen = held.read(cx).chosen.clone();
        let mut chips = Vec::with_capacity(self.capabilities.len());
        for each in &self.capabilities {
            let on = chosen.contains(&each.id);
            let left = found.left.get(&each.id).copied().unwrap_or(0);
            // a chip that is on can have none left too, and the user must be able to turn it off
            let left = if on { found.rows.len() } else { left };
            chips.push(self.chip(each, on, left, held, t, window, cx));
        }
        let clear = (!chosen.is_empty()).then(|| {
            let words = word(cx, "capabilityPicker.clear");
            let own = focus((self.id.clone(), "clear"), window, cx);
            let held = held.clone();
            row()
                .id("clear")
                .role(Role::Button)
                .aria_label(words.clone())
                .track_focus(&own.handle.tab_stop(true))
                .relative()
                .ml_auto()
                .h(t.density("control-xs"))
                .gap(t.px(4.0))
                .px(t.px(4.0))
                .text_role(t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .cursor_pointer()
                .hover(|el| el.text_color(t.color("foreground")))
                .on_click(move |_, _, cx| held.update(cx, |held, cx| held.choose(Vec::new(), cx)))
                .child(icons::X.size(t.px(14.0)))
                .child(words.clone())
                .child(probe(words))
                .when(own.visible, |el| {
                    el.child(ring(focus_outline(t), t.radius("sm"), px(0.0)))
                })
        });
        row()
            .id("filters")
            .role(Role::Group)
            .aria_label(word(cx, "capabilityPicker.filters"))
            .track_focus(&around)
            .flex_none()
            .flex_wrap()
            .gap(t.px(6.0))
            .px(t.px(12.0))
            .py(t.px(8.0))
            .border_b_1()
            .border_color(t.color("border"))
            .children(chips)
            .children(clear)
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &self,
        each: &Capability,
        on: bool,
        left: usize,
        held: &Entity<Held>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let off = !on && left == 0;
        let own = focus((self.id.clone(), format!("chip-{}", each.id)), window, cx);
        let (held, id) = (held.clone(), each.id.clone());
        let press = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            held.update(cx, |held, cx| {
                let mut chosen = held.chosen.clone();
                match on {
                    true => chosen.retain(|other| *other != id),
                    false => chosen.push(id.clone()),
                }
                held.choose(chosen, cx);
            });
        };
        let (edge, ink) = match on {
            true => (t.color_at("primary", 0.4), t.color("foreground")),
            false => (t.color("border-strong"), t.color("muted-foreground")),
        };
        let chip = row()
            .id((ElementId::from("chip"), each.id.clone()))
            .role(Role::Button)
            .aria_label(format!("{} {left}", each.label))
            .aria_toggled(on.into())
            .relative()
            .flex_none()
            .h(t.density("control-xs"))
            .gap(t.px(6.0))
            .px(t.px(10.0))
            .border_1()
            .border_color(edge)
            .rounded(t.radius("control"))
            .text_role(t, TextRole::Xs)
            .text_color(ink)
            .when(on, |el| el.bg(t.color("accent")))
            .map(|el| match off {
                true => el.opacity(0.4).cursor_not_allowed(),
                false => el
                    .track_focus(&own.handle.tab_stop(true))
                    .cursor_pointer()
                    .on_click(press),
            })
            .when(!on && !off, |el| {
                el.hover(|el| el.bg(t.color("hover")).text_color(t.color("foreground")))
            })
            .child(each.label.clone())
            .child(div().tabular().text_color(t.color("faint")).child(left.to_string()))
            .child(probe(each.label.clone()))
            .when(own.visible && !off, |el| {
                el.child(ring(focus_outline(t), t.radius("control"), px(1.0)))
            });
        noted(chip, move |node| {
            if off {
                node.set_disabled();
            }
        })
        .into_any_element()
    }

    fn list(
        &self,
        held: &Entity<Held>,
        found: Rc<Found>,
        current: usize,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if found.rows.is_empty() {
            return div()
                .flex_1()
                .py(t.px(24.0))
                .text_center()
                .text_role(t, TextRole::Sm)
                .child(word(cx, "capabilityPicker.empty"))
                .into_any_element();
        }
        let line = |role| px(t.role(role).line_height);
        let head = |nth: usize| t.px(if nth == 0 { 16.0 } else { 20.0 }) + line(TextRole::Xs);
        // the usual row; one whose capabilities stand below its words is taller, and tells it once it is drawn
        let usual = t.px(18.0) + line(TextRole::Sm) + line(TextRole::Xs);
        let state = held.read(cx);
        let heights = found.lines.iter().enumerate().map(|(nth, line)| match line {
            Line::Group(_) => head(nth),
            Line::Item { at, .. } => state.heights.get(&self.items[*at].code).copied().unwrap_or(usual),
        });
        let heights = RowHeights::each(heights);
        let reveal = held.update(cx, |held, _| held.reveal.take());
        let id = ElementId::from((self.id.clone(), "list"));
        let scroll = scroll_state(id.clone(), window, cx);
        let focused = held.read(cx).input.focus_handle(cx).is_focused(window);
        let lines = Lines {
            items: self.items.clone(),
            labels: self
                .capabilities
                .iter()
                .map(|each| (each.id.clone(), each.label.clone()))
                .collect(),
            chosen: held.read(cx).chosen.clone(),
            lit: found.rows[current],
            focused,
            held: held.clone(),
            pick: self.pick.clone(),
            t: t.clone(),
        };
        let (items, measured, known) = (self.items.clone(), held.clone(), found.clone());
        let rows = rows_in_view(heights, move |shown, _, _, _| {
            shown.map(|nth| lines.draw(nth, &found.lines[nth])).collect()
        })
        .reveal(reveal, &scroll)
        .measured(move |nth, height, window, cx| {
            let Line::Item { at, .. } = &known.lines[nth] else {
                return;
            };
            let (held, code) = (measured.clone(), items[*at].code.clone());
            window.defer(cx, move |_, cx| {
                held.update(cx, |held, cx| {
                    held.heights.insert(code, height);
                    // the scroll used heights that were not certain
                    held.reveal = held.reveal.or(reveal);
                    cx.notify();
                });
            });
        });
        scroll_area(id, window, cx, |area| {
            area.role(Role::ListBox).px(t.px(4.0)).pb(t.px(4.0)).child(rows)
        })
        .flex_1()
        .min_h_0()
        .into_any_element()
    }
}

/// What the lines in view are drawn from.
struct Lines {
    items: Rc<Vec<PickerItem>>,
    labels: HashMap<SharedString, SharedString>,
    chosen: Vec<SharedString>,
    /// The highlighted line.
    lit: usize,
    /// The search has the focus.
    focused: bool,
    held: Entity<Held>,
    pick: Option<Pick>,
    t: Rc<Tokens>,
}

impl Lines {
    fn draw(&self, nth: usize, line: &Line) -> AnyElement {
        let t = &self.t;
        match line {
            Line::Group(group) => div()
                .pt(t.px(if nth == 0 { 10.0 } else { 14.0 }))
                .pb(t.px(6.0))
                .px(t.px(8.0))
                .truncate()
                .text_role(t, TextRole::Xs)
                .weight(t, Weight::Medium)
                .text_color(t.color("muted-foreground"))
                .child(group.clone())
                .into_any_element(),
            Line::Item { at, .. } => self.row(nth, *at).into_any_element(),
        }
    }

    fn row(&self, nth: usize, at: usize) -> impl IntoElement + use<> {
        let (t, item) = (&self.t, &self.items[at]);
        let lit = nth == self.lit;
        let muted = t.color("muted-foreground");
        let title = item.name.as_ref().unwrap_or(&item.code).clone();
        let coded = item.name.is_none();
        let name = div()
            .min_w_0()
            .truncate()
            .map(|el| match coded {
                true => el
                    .code_role(t, TextRole::Sm)
                    .font_family(t.mono(t.weight(Weight::Medium))),
                false => el.weight(t, Weight::Medium),
            })
            .child(title.clone());
        let code = (!coded).then(|| {
            div()
                .min_w_0()
                .truncate()
                .code_role(t, TextRole::Xs)
                .text_color(muted)
                .child(item.code.clone())
        });
        let description = item.description.clone().map(|words| {
            div()
                .truncate()
                .text_role(t, TextRole::Xs)
                .text_color(muted)
                .child(words)
        });
        let words = col()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(t.px(192.0))
            .min_w(t.px(192.0))
            .gap(t.px(2.0))
            .child(
                row()
                    .min_w_0()
                    .items_baseline()
                    .gap(t.px(8.0))
                    .child(name)
                    .children(code),
            )
            .children(description);
        let badges = item.capabilities.iter().map(|id| {
            let on = self.chosen.contains(id);
            div()
                .flex_none()
                .border_1()
                .rounded(t.radius("mini"))
                .px(t.px(4.0))
                .text_role(t, TextRole::TwoXs)
                .map(|el| match on {
                    true => el
                        .border_color(t.color_at("primary", 0.4))
                        .text_color(t.color("foreground")),
                    false => el.border_color(t.color("border")).text_color(muted),
                })
                .child(self.labels.get(id).unwrap_or(id).clone())
        });
        let (held, pick, code_lit, code_picked) = (
            self.held.clone(),
            self.pick.clone(),
            item.code.clone(),
            item.code.clone(),
        );
        row()
            .id((ElementId::from("item"), item.code.clone()))
            .role(Role::ListBoxOption)
            .aria_label(title.clone())
            .aria_selected(lit)
            .when(lit && self.focused, |el| el.aria_active_descendant())
            .relative()
            .w_full()
            .flex_wrap()
            .items_start()
            .gap_x(t.px(10.0))
            .gap_y(t.px(4.0))
            .px(t.px(8.0))
            .py(t.px(8.0))
            .rounded(t.radius("sm"))
            .text_role(t, TextRole::Sm)
            .cursor_pointer()
            .when(lit, |el| {
                el.bg(t.color("accent")).text_color(t.color("accent-foreground"))
            })
            .on_hover(move |over, _, cx| {
                if !*over {
                    return;
                }
                held.update(cx, |held, cx| {
                    if held.lit.as_ref() != Some(&code_lit) {
                        held.lit = Some(code_lit.clone());
                        cx.notify();
                    }
                });
            })
            .on_click(move |_, window, cx| {
                if let Some(pick) = &pick {
                    pick(&code_picked, window, cx);
                }
            })
            .children(
                item.icon
                    .map(|icon| div().flex_none().mt(t.px(2.0)).child(icon.size(t.px(16.0)).ink(muted))),
            )
            .child(words)
            .child(
                row()
                    .flex_none()
                    .flex_wrap()
                    .justify_end()
                    .ml_auto()
                    .gap(t.px(4.0))
                    .pt(t.px(2.0))
                    .children(badges),
            )
            .child(probe(title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<PickerItem> {
        vec![
            PickerItem::new("http.fetch")
                .name("Fetch")
                .group("Sources")
                .capabilities(["reads", "network"]),
            PickerItem::new("rows.filter")
                .group("Transform")
                .capabilities(["streams"]),
            PickerItem::new("file.read")
                .group("Sources")
                .capabilities(["reads", "streams"]),
            PickerItem::new("note")
                .description("Writes a line in the LOG.")
                .capabilities(["writes"]),
        ]
    }

    fn found(chosen: &[&'static str], query: &str) -> Found {
        let chosen: Vec<_> = chosen.iter().map(|id| SharedString::from(*id)).collect();
        find(&items(), &chosen, query, &"Other".into())
    }

    fn codes(found: &Found) -> Vec<SharedString> {
        let items = items();
        let code = |line: &Line| match line {
            Line::Group(name) => format!("# {name}").into(),
            Line::Item { at, .. } => items[*at].code.clone(),
        };
        found.lines.iter().map(code).collect()
    }

    #[test]
    fn the_items_of_a_group_stand_together() {
        let all = found(&[], "");
        assert_eq!(
            codes(&all),
            [
                "# Sources",
                "http.fetch",
                "file.read",
                "# Transform",
                "rows.filter",
                "# Other",
                "note"
            ]
        );
        assert_eq!(all.left["reads"], 2);
        assert_eq!(all.left["writes"], 1);
    }

    #[test]
    fn an_item_has_all_that_is_chosen_and_the_words() {
        assert_eq!(codes(&found(&["reads", "streams"], "")), ["# Sources", "file.read"]);
        assert_eq!(codes(&found(&[], "  log ")), ["# Other", "note"]);
        assert!(found(&["writes"], "fetch").rows.is_empty());
        assert_eq!(found(&["reads"], "").left.get("writes"), None);
    }

    #[test]
    fn a_step_stops_at_the_ends_and_goes_over_the_groups() {
        let all = found(&[], "");
        assert_eq!(all.step(0, Step::Back), 0);
        assert_eq!(all.step(3, Step::Next), 3);
        assert_eq!(all.step(0, Step::Last), 3);
        assert_eq!(all.step(0, Step::NextGroup), 2);
        assert_eq!(all.step(1, Step::GroupBack), 1, "the first group has none before it");
        assert_eq!(all.step(3, Step::GroupBack), 2);
    }
}

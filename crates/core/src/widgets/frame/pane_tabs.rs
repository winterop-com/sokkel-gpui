//! Pane tabs (sokkel-design `parts/pane-tabs`): the tab strip of a pane. At its end are an add button, the menu of the
//! pane and the app's controls. Below it is the content of the current tab.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, KeyDownEvent, MouseButton, Pixels, Role, SharedString,
    Stateful, Window, div, prelude::*, px,
};

use super::{keep_focus, own_width};
use crate::{
    Align, ControlSize, Icon, IconButton, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, Tokens, Tooltip, Weight,
    col, focus, focus_outline, icons, phrase, probe, ring, row, scroll_area, scroll_state, tokens, tracked,
    widgets::{button::Click, values::Change},
    word,
};

/// One tab of a pane.
pub struct PaneTab {
    pub(crate) id: SharedString,
    pub(crate) label: SharedString,
    pub(crate) icon: Option<Icon>,
    pub(crate) closable: bool,
    pub(crate) count: Option<usize>,
    pub(crate) disabled: bool,
    pub(crate) hint: Option<SharedString>,
    pub(crate) content: Option<AnyElement>,
    pub(crate) actions: Vec<AnyElement>,
}

impl PaneTab {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            closable: false,
            count: None,
            disabled: false,
            hint: None,
            content: None,
            actions: Vec::new(),
        }
    }

    /// Replaces the label when the labels do not fit and every tab has an icon.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Lets the user close the tab with its button, a middle click, Delete or Backspace, through
    /// [`PaneTabs::on_remove`].
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }

    /// The number of items in the tab, after its label.
    pub fn count(mut self, count: impl Into<Option<usize>>) -> Self {
        self.count = count.into();
        self
    }

    /// The tab is visible, but the user cannot open it now. `hint` gives the reason.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The content of the tab. It shows below the strip while the tab is the current one.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// A button for the content of the tab, at the end of the strip while the tab is the current one.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneTabsSize {
    Xs,
    Sm,
    #[default]
    Md,
}

impl PaneTabsSize {
    fn strip(self) -> Pixels {
        px(match self {
            Self::Xs => 28.0,
            Self::Sm => 32.0,
            Self::Md => 36.0,
        })
    }

    fn pad(self) -> f32 {
        match self {
            Self::Xs => 6.0,
            Self::Sm => 8.0,
            Self::Md => 10.0,
        }
    }

    fn role(self) -> TextRole {
        match self {
            Self::Xs | Self::Sm => TextRole::TwoXs,
            Self::Md => TextRole::Xs,
        }
    }

    /// The size of the buttons at the strip's end.
    pub fn button(self) -> ControlSize {
        match self {
            Self::Xs | Self::Sm => ControlSize::Xs,
            Self::Md => ControlSize::Sm,
        }
    }
}

/// Where an arrow, Home or End takes the focus in a strip of `count` tabs, from the one at `at`.
pub(super) fn tab_reached(key: &str, at: usize, count: usize) -> Option<usize> {
    match key {
        "left" => Some((at + count - 1) % count),
        "right" => Some((at + 1) % count),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

type Dress = Rc<dyn Fn(&SharedString, &FocusHandle, Stateful<Div>, &mut Window, &mut App) -> Stateful<Div>>;

const TRACKING: f32 = 0.025;

#[derive(IntoElement)]
pub struct PaneTabs {
    id: ElementId,
    tabs: Vec<PaneTab>,
    value: Option<SharedString>,
    default_value: Option<SharedString>,
    change: Option<Change<SharedString>>,
    add: Option<Click>,
    add_menu: Vec<MenuItem>,
    add_words: Option<SharedString>,
    each_tab: Option<Dress>,
    remove: Option<Change<SharedString>>,
    menu: Vec<MenuItem>,
    end: Vec<AnyElement>,
    side: Side,
    size: PaneTabsSize,
    label: Option<SharedString>,
    /// Heads a side panel: the head's height, no rule and no padding of its own.
    pub(crate) bare: bool,
}

impl PaneTabs {
    pub fn new(id: impl Into<ElementId>, tabs: impl IntoIterator<Item = PaneTab>) -> Self {
        Self {
            id: id.into(),
            tabs: tabs.into_iter().collect(),
            value: None,
            default_value: None,
            change: None,
            add: None,
            add_menu: Vec::new(),
            add_words: None,
            each_tab: None,
            remove: None,
            menu: Vec::new(),
            end: Vec::new(),
            side: Side::Left,
            size: PaneTabsSize::default(),
            label: None,
            bare: false,
        }
    }

    /// The current tab, when the app controls it. Without it, the strip controls it itself.
    pub fn value(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.value = id.into();
        self
    }

    /// The current tab at the start. The default is the first one.
    pub fn default_value(mut self, id: impl Into<SharedString>) -> Self {
        self.default_value = Some(id.into());
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Adds an add button.
    pub fn on_add(mut self, add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Adds an add button that opens this menu.
    pub fn add_menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.add_menu = items.into_iter().collect();
        self
    }

    /// The name of the add button, if it does more than add a tab.
    pub fn add_words(mut self, words: impl Into<SharedString>) -> Self {
        self.add_words = Some(words.into());
        self
    }

    /// Adds to each tab when it is drawn, from its id and its focus handle. Use it for a drag, for a drop on the tab,
    /// or for a mark on it.
    pub fn each_tab(
        mut self,
        dress: impl Fn(&SharedString, &FocusHandle, Stateful<Div>, &mut Window, &mut App) -> Stateful<Div> + 'static,
    ) -> Self {
        self.each_tab = Some(Rc::new(dress));
        self
    }

    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// The pane's own menu, on a more button.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// A control after the add and more buttons, such as one that folds the pane.
    pub fn end(mut self, control: impl IntoElement) -> Self {
        self.end.push(control.into_any_element());
        self
    }

    /// The side of the workspace where the pane is: `Left`, `Right` or `Bottom`. Its menus open toward the center.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn size(mut self, size: PaneTabsSize) -> Self {
        self.size = size;
        self
    }

    /// The name of the strip for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Whether every label fits in `room`, gaps between them.
    fn labels_fit(&self, room: Pixels, t: &Tokens, window: &Window) -> bool {
        let mut spec = t.role(self.size.role());
        spec.weight = t.weight(Weight::Medium);
        let taken: f32 = self
            .tabs
            .iter()
            .map(|tab| {
                let words = tab.label.to_uppercase().into();
                let letters = tab.label.chars().count() as f32;
                let count = tab
                    .count
                    .map_or(0.0, |n| 6.0 + n.to_string().len() as f32 * spec.size * 0.6);
                let pads = self.size.pad() + if tab.closable { 24.0 } else { self.size.pad() };
                f32::from(spec.width(&words, t, window)) + letters * spec.size * TRACKING + count + pads + 2.0
            })
            .sum();
        taken - 2.0 <= f32::from(room) + 0.5
    }
}

impl RenderOnce for PaneTabs {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("pane-tabs.base.{state}.{piece}"));
        let own = window.use_keyed_state((self.id.clone(), "shown"), cx, |_, _| self.default_value.clone());
        let wanted = self.value.clone().or_else(|| own.read(cx).clone());
        let shown = self
            .tabs
            .iter()
            .position(|tab| Some(&tab.id) == wanted.as_ref())
            .unwrap_or(0);
        let (room, ruler) = own_width(self.id.clone(), window, cx);
        let swaps = !self.tabs.is_empty() && self.tabs.iter().all(|tab| tab.icon.is_some());
        let icons_only = swaps && room.is_some_and(|room| !self.labels_fit(room, &t, window));

        let choose: Change<SharedString> = {
            let (change, held) = (self.change.clone(), self.value.is_some());
            Rc::new(move |id, window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = Some(id.clone());
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(id, window, cx);
                }
            })
        };
        let focuses: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| focus((self.id.clone(), tab.id.clone()), window, cx))
            .collect();
        let around = focus((self.id.clone(), "tabs"), window, cx).handle;
        if let Some(on) = focuses.get(shown) {
            // a closed tab leaves it to the one shown
            keep_focus((self.id.clone(), "kept"), &around, &on.handle, window, cx);
        }
        let handles: Rc<[gpui::FocusHandle]> = focuses.iter().map(|f| f.handle.clone()).collect();
        let opens = if self.side == Side::Bottom {
            Side::Top
        } else {
            Side::Bottom
        };
        let align = if self.side == Side::Left {
            Align::Start
        } else {
            Align::End
        };
        // each tab keeps its own scroll, also while another shows
        let scrolls: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| ElementId::from((self.id.clone(), format!("panel-{}", tab.id))))
            .collect();
        for scroll in &scrolls {
            scroll_state(scroll.clone(), window, cx);
        }
        let content = self.tabs.get_mut(shown).and_then(|tab| tab.content.take());
        let holds = content.is_some() || self.tabs.iter().any(|tab| tab.content.is_some());
        let actions = self
            .tabs
            .get_mut(shown)
            .map(|tab| std::mem::take(&mut tab.actions))
            .unwrap_or_default();

        let size = self.size;
        let count = self.tabs.len();
        let outline = paint("focus", "tab").outline.unwrap_or_else(|| focus_outline(&t));
        let tabs: Vec<AnyElement> = self
            .tabs
            .into_iter()
            .zip(focuses)
            .enumerate()
            .map(|(i, (tab, focus))| {
                let on = i == shown;
                let off = tab.disabled;
                let state = match (on, off) {
                    (true, _) => "selected",
                    (_, true) => "disabled",
                    _ => "rest",
                };
                let icon = tab.icon.filter(|_| icons_only);
                let closes = self.remove.clone().filter(|_| tab.closable);
                let name: SharedString = match tab.count {
                    Some(count) => format!("{} {count}", tab.label).into(),
                    None => tab.label.clone(),
                };
                let keys = {
                    let (handles, closes) = (handles.clone(), closes.clone());
                    let id = tab.id.clone();
                    // Enter and Space are gpui's own click
                    move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                        let key = event.keystroke.key.as_str();
                        if let Some(to) = tab_reached(key, i, count) {
                            cx.stop_propagation();
                            window.focus(&handles[to], cx);
                        } else if let Some(close) = closes.as_ref().filter(|_| key == "delete" || key == "backspace") {
                            cx.stop_propagation();
                            close(&id, window, cx);
                        }
                    }
                };
                let press = (choose.clone(), tab.id.clone());
                let middle = closes.clone().map(|close| (close, tab.id.clone()));
                let id = ElementId::from((self.id.clone(), format!("tab-{}", tab.id)));
                let face = row()
                    .id(id.clone())
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .when(closes.is_some(), |b| b.aria_keyshortcuts("Delete"))
                    // one stop for the strip: the arrows move between its tabs
                    .track_focus(&focus.handle.clone().tab_stop(on))
                    .on_key_down(keys)
                    .relative()
                    .flex_none()
                    .h_full()
                    .gap(px(6.0))
                    .pl(px(size.pad()))
                    .pr(px(if closes.is_some() { 24.0 } else { size.pad() }))
                    .text_role(&t, size.role())
                    .weight(&t, Weight::Medium)
                    .whitespace_nowrap()
                    .paint(paint(state, "tab"))
                    .when(!on && !off, |b| b.hover(|b| b.paint(paint("hover", "tab"))))
                    .when(!off, |b| {
                        b.cursor_pointer()
                            .on_click(move |_, window, cx| press.0(&press.1, window, cx))
                    })
                    .when(off, |b| b.cursor_not_allowed())
                    .when_some(middle, |b, (close, id)| {
                        b.on_mouse_up(MouseButton::Middle, move |_, window, cx| close(&id, window, cx))
                    })
                    .map(|b| match icon {
                        Some(icon) => b.child(icon.size(px(16.0))),
                        None => b.child(tracked(tab.label.to_uppercase(), TRACKING)),
                    })
                    .children(
                        tab.count
                            .map(|n| div().code_role(&t, size.role()).opacity(0.7).child(n.to_string())),
                    )
                    .when(on, |b| {
                        b.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left(px(6.0))
                                .right(px(6.0))
                                .h(px(2.0))
                                .paint(paint("rest", "line")),
                        )
                    })
                    .when(focus.visible, |b| b.child(ring(outline, px(4.0), px(0.0))))
                    .child(probe(name))
                    .children(closes.map(|close| {
                        let id = tab.id.clone();
                        let name = phrase(cx, "paneTabs.close", &[("label", (&tab.label).into())]);
                        div()
                            .id("close")
                            .role(Role::Button)
                            .aria_label(name.clone())
                            .absolute()
                            .right(px(4.0))
                            .top_0()
                            .bottom_0()
                            .my_auto()
                            .size(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(t.length("radius-sm"))
                            .paint(paint("rest", "close"))
                            .hover(|b| b.paint(paint("hover", "close")))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                close(&id, window, cx);
                            })
                            .child(icons::X.size(px(12.0)))
                            .child(probe(name))
                    }));
                let face = match &self.each_tab {
                    Some(dress) => dress(&tab.id, &focus.handle, face, window, cx),
                    None => face,
                };
                match tab.hint.or_else(|| icon.map(|_| tab.label.clone())) {
                    Some(hint) => Tooltip::new(hint)
                        .side(opens)
                        .on(id, focus.visible, face, window, cx)
                        .into_any_element(),
                    None => face.into_any_element(),
                }
            })
            .collect();

        let button = size.button();
        let quiet = paint("rest", "add").ink;
        let add_words = self.add_words.unwrap_or_else(|| word(cx, "paneTabs.add"));
        let add = if !self.add_menu.is_empty() {
            let menu = Menu::new("add", self.add_menu)
                .side(opens)
                .align(align)
                .min_width(px(176.0))
                .trigger(move |menu, _, cx| {
                    IconButton::new("add", icons::PLUS, add_words)
                        .size(button)
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                });
            Some(menu.into_any_element())
        } else {
            self.add.map(|add| {
                IconButton::new("add", icons::PLUS, add_words)
                    .size(button)
                    .on_click(move |event, window, cx| add(event, window, cx))
                    .into_any_element()
            })
        };
        let more = (!self.menu.is_empty()).then(|| {
            let words = word(cx, "paneTabs.menu");
            Menu::new("menu", self.menu)
                .side(opens)
                .align(align)
                .min_width(px(176.0))
                .trigger(move |menu, _, cx| {
                    IconButton::new("menu", icons::ELLIPSIS, words)
                        .size(button)
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
        });
        let scroll = scroll_state((self.id.clone(), "strip"), window, cx);
        let rule = paint("rest", "strip").rule;
        let own = !actions.is_empty() || add.is_some() || more.is_some();
        let has_end = own || !self.end.is_empty();
        let strip = row()
            .min_w_0()
            .gap(px(4.0))
            .map(|s| {
                if self.bare {
                    s.h_full().flex_1()
                } else {
                    s.w_full()
                        .flex_none()
                        .h(size.strip())
                        .px(px(4.0))
                        .border_b_1()
                        .when_some(rule, |s, rule| s.border_color(rule))
                }
            })
            .child(
                div().relative().flex_1().min_w_0().h_full().child(ruler).child(
                    row()
                        .id("tabs")
                        .track_focus(&around)
                        .role(Role::TabList)
                        .when_some(self.label, |l, label| l.aria_label(label))
                        .h_full()
                        .gap(px(2.0))
                        .overflow_x_scroll()
                        .track_scroll(&scroll)
                        .children(tabs),
                ),
            )
            .when(has_end, |s| {
                s.child(
                    row()
                        .flex_none()
                        .gap(px(2.0))
                        .when(own, |end| {
                            end.child(
                                row()
                                    .gap(px(2.0))
                                    .when_some(quiet, |e, ink| e.text_color(ink))
                                    .children(actions)
                                    .children(add)
                                    .children(more),
                            )
                        })
                        .children(self.end),
                )
            });
        if !holds {
            return strip.id(self.id).into_any_element();
        }
        col()
            .id(self.id)
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(strip)
            .children(
                scrolls
                    .get(shown)
                    .cloned()
                    .map(|id| scroll_area(id, window, cx, |area| area.role(Role::TabPanel).children(content)).flex_1()),
            )
            .into_any_element()
    }
}

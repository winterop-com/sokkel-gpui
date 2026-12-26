//! The controls at the end of a row: its actions, its menu, and the chevron to its page.

use std::rc::Rc;

use gpui::{App, Div, Pixels, SharedString, Window, div, prelude::*, px};

use super::{Act, Entry, MenuButton, Table, View};
use crate::{
    Align, Button, ControlSize, Icon, IconButton, Menu, MenuItem, TextRole, Tokens, icons, row, text_width, word,
};

/// Between the controls at a row's end.
const GAP: Pixels = px(2.0);
const CHEVRON: Pixels = px(16.0);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Inline {
    No,
    Icon,
    Label(SharedString),
}

/// An action on one row, in the menu of the row and optionally on the row itself.
#[derive(Clone)]
pub struct RowAction {
    label: SharedString,
    icon: Option<Icon>,
    destructive: bool,
    reason: Option<SharedString>,
    inline: Inline,
    apart: bool,
    act: Act,
}

impl RowAction {
    pub fn new(label: impl Into<SharedString>, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            label: label.into(),
            icon: None,
            destructive: false,
            reason: None,
            inline: Inline::No,
            apart: false,
            act: Rc::new(act),
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Why the action is not available now. The action stays visible but faint, and shows the reason.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Also shows the icon of the action on the row, before the menu.
    pub fn inline(mut self) -> Self {
        self.inline = Inline::Icon;
        self
    }

    /// Shows these words on the row as a small button, after the icon if there is one.
    pub fn inline_label(mut self, words: impl Into<SharedString>) -> Self {
        self.inline = Inline::Label(words.into());
        self
    }

    /// Separates the action in the menu from the actions above it.
    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    /// Whether the row shows it: an icon on its own needs one.
    fn stands(&self) -> bool {
        match self.inline {
            Inline::No => false,
            Inline::Icon => self.icon.is_some(),
            Inline::Label(_) => true,
        }
    }

    fn width(&self, t: &Tokens, window: &Window) -> Pixels {
        match &self.inline {
            Inline::Label(words) => {
                let icon = self.icon.map_or(px(0.0), |_| ControlSize::Xs.icon() + px(4.0));
                text_width(words, TextRole::Badge, t, window) + icon + px(18.0)
            }
            _ => ControlSize::Xs.height(t),
        }
    }

    fn draw(&self, nth: usize, t: &Tokens) -> gpui::AnyElement {
        let act = self.act.clone();
        let ink = self.destructive.then(|| t.color("critical-ink"));
        let press = move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            act(window, cx);
        };
        match (&self.inline, self.icon) {
            (Inline::Label(words), _) => Button::new(("inline", nth), words.clone())
                .named(self.label.clone())
                .icon(self.icon)
                .ghost()
                .size(ControlSize::Xs)
                .ink(ink)
                .tab_stop(false)
                .reason(self.reason.clone())
                .on_click(press)
                .into_any_element(),
            (_, Some(icon)) => IconButton::new(("inline", nth), icon, self.label.clone())
                .size(ControlSize::Xs)
                .ink(ink)
                .tab_stop(false)
                .reason(self.reason.clone())
                .on_click(press)
                .into_any_element(),
            _ => div().into_any_element(),
        }
    }
}

pub(super) fn menu_items(actions: Vec<RowAction>) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for action in actions {
        if action.apart && !items.is_empty() {
            items.push(MenuItem::Separator);
        }
        let act = action.act.clone();
        let mut item = MenuItem::action(action.label, move |_, window, cx| act(window, cx))
            .icon(action.icon)
            .disabled(action.reason.is_some())
            .detail(action.reason);
        if action.destructive {
            item = item.destructive();
        }
        items.push(item.into());
    }
    items
}

/// How many rows are read for the width of the end column; one further down that needs more widens
/// it once it is drawn.
const READ: usize = 200;

/// How wide what stands on a row before its menu is.
fn standing(actions: &[RowAction], t: &Tokens, window: &Window) -> Pixels {
    let stands = actions.iter().filter(|action| action.stands());
    stands.map(|action| action.width(t, window) + GAP).sum()
}

/// How wide the end column is: as wide as the widest row's controls, `seen` among them.
pub(super) fn end_width<R>(table: &Table<R>, flat: &[Entry], seen: Pixels, t: &Tokens, window: &Window) -> Pixels {
    let mut width = px(0.0);
    if let Some(actions) = &table.actions {
        let rows = flat.iter().take(READ).map(|entry| actions(&table.rows[entry.row]));
        width = rows.fold(seen, |width, actions| width.max(standing(&actions, t, window)));
        if table.menu_button != MenuButton::Never {
            width += ControlSize::Xs.height(t);
        }
    }
    if table.chevron {
        width += CHEVRON + if width > px(0.0) { GAP } else { px(0.0) };
    }
    let pad = if table.list || width == px(0.0) {
        px(0.0)
    } else {
        px(12.0)
    };
    width + pad
}

impl<R: 'static> View<R> {
    pub(super) fn actions(&self, entry: &Entry) -> Option<Vec<RowAction>> {
        let actions = self.table.actions.as_ref().map(|actions| actions(self.data(entry)));
        actions.filter(|actions| !actions.is_empty())
    }

    /// The button that opens a row's menu, unless the table has none.
    pub(super) fn draw_menu(
        &self,
        entry: &Entry,
        lit: bool,
        actions: Vec<RowAction>,
        t: &Tokens,
        cx: &App,
    ) -> Option<Div> {
        let key = self.keys[entry.row].clone();
        let open = self.state.read(cx).menu.as_ref() == Some(&key);
        let hides = !lit && !t.phone && !open && self.table.menu_button == MenuButton::Hover;
        let (state, words) = (self.state.clone(), word(cx, "dataTable.actions"));
        // opened by a key, it hangs where its button would be
        let button = self.table.menu_button != MenuButton::Never;
        (button || open).then(|| {
            div().flex_none().when(hides, |el| el.invisible()).child(
                Menu::new("actions", menu_items(actions))
                    .align(Align::End)
                    .min_width(px(192.0))
                    .open(open)
                    .on_open_change(move |open, _, cx| {
                        state.update(cx, |state, cx| {
                            state.menu = open.then(|| key.clone());
                            cx.notify();
                        });
                    })
                    .trigger(move |menu, _, cx| {
                        let toggles = menu.toggles();
                        div().when(button, |el| {
                            el.child(
                                IconButton::new("more", icons::ELLIPSIS, words)
                                    .size(ControlSize::Xs)
                                    .tab_stop(false)
                                    .menu(menu.is_open(cx))
                                    .on_click(move |event, window, cx| {
                                        cx.stop_propagation();
                                        toggles(event, window, cx);
                                    }),
                            )
                        })
                    }),
            )
        })
    }

    /// The controls at a row's end; `lit` while the pointer or the keys are on it. A `stacked` row
    /// keeps no room for the actions that would show on it only then.
    pub(super) fn draw_controls(
        &self,
        entry: &Entry,
        lit: bool,
        stacked: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let table = &self.table;
        let actions = self.actions(entry);
        if let Some(actions) = &actions {
            let wide = standing(actions, t, window);
            let state = self.state.clone();
            if entry.place >= READ && wide > state.read(cx).end {
                cx.defer(move |cx| {
                    state.update(cx, |state, cx| {
                        state.end = state.end.max(wide);
                        cx.notify();
                    });
                });
            }
        }
        let open = self.state.read(cx).menu.as_ref() == Some(&self.keys[entry.row]);
        let shows = lit || t.phone || open;
        row()
            .flex_none()
            .gap(GAP)
            .when_some(actions, |el, actions| {
                let standing = actions.iter().enumerate().filter(|(_, action)| action.stands());
                let inline: Vec<_> = standing.map(|(nth, action)| action.draw(nth, t)).collect();
                let draws = !inline.is_empty() && (!stacked || table.inline_always);
                el.when(draws, |el| {
                    el.child(
                        row()
                            .gap(GAP)
                            .when(!shows && !table.inline_always, |el| el.invisible())
                            .children(inline),
                    )
                })
                .children(self.draw_menu(entry, lit, actions, t, cx))
            })
            .when(table.chevron, |el| {
                el.child(icons::CHEVRON_RIGHT.size(CHEVRON).ink(t.color("faint")))
            })
    }
}

//! Dropdown menu (sokkel-design `parts/dropdown-menu`): rows of actions, checks, radio groups and submenus. The user
//! moves in it with the arrows or types the start of a row.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, KeyDownEvent, MouseButton, Pixels, Point, Role, SharedString,
    Stateful, Window, anchored, div, prelude::*, px,
};

use super::select::{Lead, LeadPicture, draw_lead};
use crate::{
    Align, Icon, PaintExt, Place, Popover, PopoverHandle, Room, Side, TextExt, TextRole, Tokens, icons,
    overlay::popover_state, popup_surface, probe, row, scroll_area, tokens, tracked,
};

type Act = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Close = Rc<dyn Fn(&mut Window, &mut App)>;
type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One row of a menu.
#[derive(Clone)]
pub enum MenuItem {
    Action(MenuAction),
    /// A muted heading above the rows after it.
    Label(SharedString),
    /// Content to read between the rows. The user cannot press it.
    Drawn(Draw),
    Separator,
    /// A row that is on or off. The menu stays open when the row changes.
    Check {
        label: SharedString,
        lead: Lead,
        /// An element in place of the label.
        row: Option<LeadPicture>,
        /// Muted words at the end of the row.
        note: Option<SharedString>,
        checked: bool,
        disabled: bool,
        act: Act,
    },
    /// One row of a radio group, with a check on the chosen one. The menu stays open unless the row sets that it
    /// closes.
    Radio {
        label: SharedString,
        lead: Lead,
        /// An element in place of the label.
        row: Option<LeadPicture>,
        /// Muted words at the end of the row.
        note: Option<SharedString>,
        chosen: bool,
        disabled: bool,
        closes: bool,
        act: Act,
    },
    Sub {
        label: SharedString,
        icon: Option<Icon>,
        items: Vec<MenuItem>,
        least: Pixels,
    },
}

#[derive(Clone)]
pub struct MenuAction {
    label: SharedString,
    detail: Option<SharedString>,
    lead: Lead,
    shortcut: Option<SharedString>,
    end: Option<SharedString>,
    destructive: bool,
    disabled: bool,
    inset: bool,
    stays: bool,
    turning: bool,
    act: Act,
}

impl MenuAction {
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.lead = icon.into().map_or(Lead::None, Lead::Icon);
        self
    }

    /// The element at the start of the row in place of an icon, such as a dot.
    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = lead;
        self
    }

    /// A muted line below the label: why the row is disabled, or how it is different.
    pub fn detail(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.detail = words.into();
        self
    }

    /// The key that does the same, shown at the end of the row.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// Muted words at the end of the row that are not a key: a time or a code.
    pub fn end(mut self, words: impl Into<SharedString>) -> Self {
        self.end = Some(words.into());
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The menu stays open after a press on the row.
    pub fn stays_open(mut self) -> Self {
        self.stays = true;
        self
    }

    /// Turns the icon while the work of the row runs.
    pub fn turning(mut self, turning: bool) -> Self {
        self.turning = turning;
        self
    }

    /// Moves the row in, to align with rows beside a check.
    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }
}

impl From<MenuAction> for MenuItem {
    fn from(action: MenuAction) -> Self {
        Self::Action(action)
    }
}

impl MenuItem {
    pub fn action(
        label: impl Into<SharedString>,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> MenuAction {
        MenuAction {
            label: label.into(),
            detail: None,
            lead: Lead::None,
            shortcut: None,
            end: None,
            destructive: false,
            disabled: false,
            inset: false,
            stays: false,
            turning: false,
            act: Rc::new(act),
        }
    }

    pub fn label(words: impl Into<SharedString>) -> Self {
        Self::Label(words.into())
    }

    pub fn drawn<E: IntoElement>(draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        Self::Drawn(Rc::new(move |window, cx| draw(window, cx).into_any_element()))
    }

    pub fn check(
        label: impl Into<SharedString>,
        checked: bool,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Check {
            label: label.into(),
            lead: Lead::None,
            row: None,
            note: None,
            checked,
            disabled: false,
            act: Rc::new(act),
        }
    }

    pub fn radio(
        label: impl Into<SharedString>,
        chosen: bool,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Radio {
            label: label.into(),
            lead: Lead::None,
            row: None,
            note: None,
            chosen,
            disabled: false,
            closes: false,
            act: Rc::new(act),
        }
    }

    /// A choice of this radio row closes the menu.
    pub fn closes(mut self) -> Self {
        if let Self::Radio { closes, .. } = &mut self {
            *closes = true;
        }
        self
    }

    /// The element at the start of a check row or a radio row.
    pub fn lead(mut self, with: Lead) -> Self {
        if let Self::Check { lead, .. } | Self::Radio { lead, .. } = &mut self {
            *lead = with;
        }
        self
    }

    /// Muted words at the end of a check row or a radio row, such as the result of the choice.
    pub fn note(mut self, words: impl Into<Option<SharedString>>) -> Self {
        if let Self::Check { note, .. } | Self::Radio { note, .. } = &mut self {
            *note = words.into();
        }
        self
    }

    /// What a check or a radio row shows in its label's place.
    pub(crate) fn row(mut self, drawn: Option<LeadPicture>) -> Self {
        if let Self::Check { row, .. } | Self::Radio { row, .. } = &mut self {
            *row = drawn;
        }
        self
    }

    pub fn sub(label: impl Into<SharedString>, items: impl IntoIterator<Item = MenuItem>) -> Self {
        Self::Sub {
            label: label.into(),
            icon: None,
            items: items.into_iter().collect(),
            least: px(96.0),
        }
    }

    /// The minimum width of a submenu's list.
    pub fn min_width(mut self, width: impl Into<Pixels>) -> Self {
        if let Self::Sub { least, .. } = &mut self {
            *least = width.into();
        }
        self
    }

    /// An icon before the words.
    pub fn icon(mut self, given: Icon) -> Self {
        match &mut self {
            Self::Sub { icon, .. } => *icon = Some(given),
            Self::Action(MenuAction { lead, .. }) | Self::Check { lead, .. } | Self::Radio { lead, .. } => {
                *lead = Lead::Icon(given)
            }
            Self::Label(_) | Self::Separator | Self::Drawn(_) => {}
        }
        self
    }

    fn words(&self) -> Option<&SharedString> {
        match self {
            Self::Action(action) => Some(&action.label),
            Self::Check { label, .. } | Self::Radio { label, .. } | Self::Sub { label, .. } => Some(label),
            Self::Label(_) | Self::Drawn(_) | Self::Separator => None,
        }
    }

    fn takes(&self) -> bool {
        match self {
            Self::Action(action) => !action.disabled,
            Self::Check { disabled, .. } | Self::Radio { disabled, .. } => !disabled,
            Self::Sub { .. } => true,
            Self::Label(_) | Self::Drawn(_) | Self::Separator => false,
        }
    }
}

/// Where the highlight stands in an open list, moved by the arrows, by typing and by the pointer.
#[derive(Default)]
pub(crate) struct Highlight {
    pub at: Option<usize>,
    /// Moved by a key since it was last drawn, so its row has to come into view.
    pub moved: bool,
    typed: String,
    last: Option<Instant>,
}

impl Highlight {
    /// Standing at a row from the start.
    pub fn standing(at: Option<usize>) -> Self {
        Self {
            at,
            moved: true,
            ..Default::default()
        }
    }

    /// The next row from here that can be taken, stopping at the ends.
    pub fn step(&mut self, down: bool, takes: &[bool]) {
        let next = match (self.at, down) {
            (None, true) => (0..takes.len()).find(|i| takes[*i]),
            (None, false) => (0..takes.len()).rev().find(|i| takes[*i]),
            (Some(at), true) => (at + 1..takes.len()).find(|i| takes[*i]),
            (Some(at), false) => (0..at.min(takes.len())).rev().find(|i| takes[*i]),
        };
        self.at = next.or(self.at);
        self.moved = true;
    }

    /// The next row whose words start with what has been typed within the last second.
    pub fn type_ahead(&mut self, typed: &str, words: &[Option<&str>], now: Instant) {
        if self
            .last
            .is_none_or(|last| now.duration_since(last) > Duration::from_millis(1000))
        {
            self.typed.clear();
        }
        self.last = Some(now);
        self.typed.push_str(&typed.to_lowercase());
        let from = self
            .at
            .map_or(0, |at| if self.typed.chars().count() == 1 { at + 1 } else { at });
        let count = words.len();
        let found = (0..count)
            .map(|i| (from + i) % count.max(1))
            .find(|i| words[*i].is_some_and(|w| w.to_lowercase().starts_with(&self.typed)));
        self.at = found.or(self.at);
        self.moved = true;
    }
}

/// A trigger and the menu that it opens.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    place: Place,
    corner: Option<Pixels>,
    open: bool,
    shown: Option<bool>,
    trigger: Option<Box<dyn FnOnce(&PopoverHandle, &mut Window, &mut App) -> AnyElement>>,
    items: Vec<MenuItem>,
    min_width: Option<Pixels>,
    max_width: Option<Pixels>,
    held: Option<PopoverHandle>,
    change: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
}

impl Menu {
    pub fn new(id: impl Into<ElementId>, items: impl IntoIterator<Item = MenuItem>) -> Self {
        Self {
            id: id.into(),
            place: Place::default(),
            corner: None,
            open: false,
            shown: None,
            trigger: None,
            items: items.into_iter().collect(),
            min_width: None,
            max_width: None,
            held: None,
            change: None,
        }
    }

    /// Uses `handle` as the state of the menu, so that the content around it knows when it is open.
    pub fn held_by(mut self, handle: &PopoverHandle) -> Self {
        self.held = Some(handle.clone());
        self
    }

    /// The control that opens the menu:
    /// `|menu, _, cx| Button::new("more", "More").menu(menu.is_open(cx)).on_click(menu.toggles())`.
    pub fn trigger<E: IntoElement>(
        mut self,
        trigger: impl FnOnce(&PopoverHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(|handle, window, cx| {
            trigger(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn side(mut self, side: Side) -> Self {
        self.place.side = side;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.place.align = align;
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// The corner radius of the menu and its submenus, for a menu on a surface that is rounder than a popup. The
    /// padding around the rows is then 8.
    pub fn corner(mut self, radius: Pixels) -> Self {
        self.corner = Some(radius);
        self
    }

    /// Whether the menu is open at the start.
    pub fn default_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Whether the menu is open, when the app controls it. Use it together with [`Menu::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.shown = Some(open);
        self
    }

    pub fn min_width(mut self, width: impl Into<Pixels>) -> Self {
        self.min_width = Some(width.into());
        self
    }

    pub fn max_width(mut self, width: impl Into<Pixels>) -> Self {
        self.max_width = Some(width.into());
        self
    }

    /// Called when the menu opens or closes.
    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Up on the trigger opens it on its last row
        let from_end = window.use_keyed_state((self.id.clone(), "from-end"), cx, |_, _| Rc::new(Cell::new(false)));
        let from_end = from_end.read(cx).clone();
        let upward = from_end.clone();
        let place = self.place;
        let items = self.items;
        let trigger = self.trigger;
        let corner = self.corner;
        let least = self.min_width.unwrap_or(px(128.0));
        let most = self.max_width;
        Popover::new(self.id.clone())
            .place(place)
            .default_open(self.open)
            .when_some(self.held, |p, held| p.held_by(&held))
            .when_some(self.shown, |p, open| p.open(open))
            .when_some(self.change, |p, change| {
                p.on_open_change(move |open, w, cx| change(open, w, cx))
            })
            .trigger(move |handle, window, cx| {
                let inner = trigger.map(|trigger| trigger(handle, window, cx));
                let (handle, upward) = (handle.clone(), upward.clone());
                div()
                    .flex_none()
                    .children(inner)
                    // the arrows open it from its trigger, as a press does
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if matches!(key, "down" | "up") && !handle.is_open(cx) {
                            cx.stop_propagation();
                            upward.set(key == "up");
                            handle.show(window, cx);
                        }
                    })
            })
            .content(move |handle, room, window, cx| {
                let close = handle.clone();
                let least = least.max(room.trigger.size.width);
                let focus = handle.focus_handle(cx);
                list(
                    "menu".into(),
                    items,
                    (least, most),
                    corner,
                    room,
                    &place,
                    focus,
                    from_end.take(),
                    Rc::new(move |w, cx| close.hide(w, cx)),
                    window,
                    cx,
                )
            })
    }
}

/// Adds a menu to `el`. It opens at the place of a press with the right button.
pub fn context_menu(
    id: impl Into<ElementId>,
    el: Stateful<Div>,
    items: impl IntoIterator<Item = MenuItem>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let handle = popover_state(id.clone(), window, cx);
    let at = window.use_keyed_state((id.clone(), "at"), cx, |_, _| Point::default());
    let point = *at.read(cx);
    let menu = Menu::new(id, items).min_width(px(192.0)).held_by(&handle);
    el.when(handle.is_open(cx), |el| {
        el.child(anchored().position(point).child(menu))
    })
    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
        cx.stop_propagation();
        at.update(cx, |at, _| *at = event.position);
        handle.show(window, cx);
    })
}

fn list(
    id: ElementId,
    items: Vec<MenuItem>,
    (least, widest): (Pixels, Option<Pixels>),
    corner: Option<Pixels>,
    room: &Room,
    place: &Place,
    focus: gpui::FocusHandle,
    from_end: bool,
    close: Close,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let highlight = window.use_keyed_state((id.clone(), "highlight"), cx, |window, _| {
        let mut highlight = Highlight::default();
        if window.last_input_was_keyboard() {
            highlight.step(!from_end, &items.iter().map(MenuItem::takes).collect::<Vec<_>>());
        }
        highlight
    });
    let at = highlight.read(cx).at;
    let gutter = items
        .iter()
        .any(|i| matches!(i, MenuItem::Check { .. } | MenuItem::Radio { .. }));
    // asked for while drawing: a key's handler can ask for no state
    let subs: Vec<Option<PopoverHandle>> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            matches!(item, MenuItem::Sub { .. }).then(|| popover_state((id.clone(), format!("sub-{i}")), window, cx))
        })
        .collect();
    let keys = {
        let items = items.clone();
        let subs = subs.clone();
        let highlight = highlight.clone();
        let close = close.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let takes: Vec<bool> = items.iter().map(MenuItem::takes).collect();
            let key = event.keystroke.key.as_str();
            let now = cx.background_executor().now();
            let mut acted = true;
            match key {
                "down" | "up" => highlight.update(cx, |h, cx| {
                    h.step(key == "down", &takes);
                    cx.notify();
                }),
                "home" | "end" => highlight.update(cx, |h, cx| {
                    h.at = None;
                    h.step(key == "home", &takes);
                    cx.notify();
                }),
                "enter" | "space" | "right" => {
                    let at = highlight.read(cx).at;
                    match at.and_then(|at| Some((items.get(at)?, subs.get(at)?))) {
                        Some((_, Some(sub))) => sub.show(window, cx),
                        Some((item, None)) if key != "right" => take(item, &close, &ClickEvent::default(), window, cx),
                        _ => acted = false,
                    }
                }
                _ => match event.keystroke.key_char.as_deref().filter(|c| !c.trim().is_empty()) {
                    Some(typed) if !event.keystroke.modifiers.modified() => highlight.update(cx, |h, cx| {
                        let words: Vec<Option<&str>> = items
                            .iter()
                            .map(|i| i.words().filter(|_| i.takes()).map(|w| w.as_ref()))
                            .collect();
                        h.type_ahead(typed, &words, now);
                        cx.notify();
                    }),
                    _ => acted = false,
                },
            }
            if acted {
                cx.stop_propagation();
            }
        }
    };
    let most = room.height(place);
    let rows: Vec<AnyElement> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let highlight = highlight.clone();
            let over = move |over: bool, cx: &mut App| {
                highlight.update(cx, |h, cx| {
                    let at = if over { Some(i) } else { h.at.filter(|at| *at != i) };
                    if h.at != at {
                        h.at = at;
                        cx.notify();
                    }
                })
            };
            if let MenuItem::Drawn(draw) = item {
                return draw(window, cx);
            }
            let over = Rc::new(over);
            draw_row(
                &id,
                i,
                item,
                subs[i].as_ref(),
                at == Some(i),
                gutter,
                corner,
                close.clone(),
                over,
                &t,
            )
            .into_any_element()
        })
        .collect();
    let pad = px(if corner.is_some() { 8.0 } else { 4.0 });
    popup_surface(&t)
        .when_some(corner, |surface, corner| surface.rounded(corner))
        .id(id.clone())
        .role(Role::Menu)
        .track_focus(&focus)
        .on_key_down(keys)
        .min_w(least)
        .max_w(widest.unwrap_or(Pixels::MAX).min(room.window.width - px(32.0)))
        .max_h(most)
        .child(scroll_area((id, "rows"), window, cx, |area| area.p(pad).children(rows)).min_h_0())
}

fn take(item: &MenuItem, close: &Close, event: &ClickEvent, window: &mut Window, cx: &mut App) {
    match item {
        MenuItem::Action(action) if !action.disabled => {
            if !action.stays {
                close(window, cx);
            }
            (action.act)(event, window, cx);
        }
        MenuItem::Check {
            act, disabled: false, ..
        }
        | MenuItem::Radio {
            act,
            disabled: false,
            closes: false,
            ..
        } => act(event, window, cx),
        MenuItem::Radio {
            act, disabled: false, ..
        } => {
            close(window, cx);
            act(event, window, cx);
        }
        _ => {}
    }
}

fn draw_row(
    id: &ElementId,
    i: usize,
    item: MenuItem,
    sub: Option<&PopoverHandle>,
    lit: bool,
    gutter: bool,
    corner: Option<Pixels>,
    close: Close,
    over: Rc<dyn Fn(bool, &mut App)>,
    t: &Tokens,
) -> impl IntoElement + use<> {
    let paint = |state: &str, piece: &str| t.paint(&format!("dropdown-menu.base.{state}.{piece}"));
    let height = t.target(t.density("control"));
    let start = |inset: bool| px(if gutter || inset { 28.0 } else { 6.0 });
    let name = item.words().cloned().unwrap_or_default();
    let base = |piece: &str, state: &str, role: Role| {
        let over = over.clone();
        row()
            .id(("row", i))
            .role(role)
            .aria_label(name.clone())
            .relative()
            .min_h(height)
            .gap(px(6.0))
            .pr(px(6.0))
            .py(px(2.0))
            .rounded(t.length("radius-md"))
            .text_role(t, TextRole::Body)
            .whitespace_nowrap()
            .paint(paint(state, piece))
            .on_hover(move |on, _, cx| over(*on, cx))
            .child(probe(name.clone()))
    };
    match item.clone() {
        MenuItem::Drawn(_) => div().into_any_element(),
        MenuItem::Separator => div()
            .flex_none()
            .h(px(1.0))
            .my(px(4.0))
            .mx(px(if corner.is_some() { -8.0 } else { -4.0 }))
            .paint(paint("rest", "separator"))
            .into_any_element(),
        MenuItem::Label(words) => div()
            .pl(start(false))
            .pr(px(6.0))
            .py(px(4.0))
            .text_role(t, TextRole::Badge)
            .paint(paint("rest", "label"))
            .child(words)
            .into_any_element(),
        MenuItem::Action(action) => {
            let state = match (action.disabled, action.destructive, lit) {
                (true, ..) => "disabled",
                (_, true, true) => "destructive+highlighted",
                (_, true, false) => "destructive",
                (_, false, true) => "highlighted",
                _ => "rest",
            };
            let keys = paint(if lit { "highlighted" } else { "rest" }, "shortcut");
            let own = match &action.lead {
                Lead::Icon(icon) => Some(match action.turning {
                    true => icon.size(px(16.0)).spin(("turning", i)).into_any_element(),
                    false => icon.size(px(16.0)).into_any_element(),
                }),
                lead => draw_lead(lead, None),
            };
            let lead = |r: Stateful<Div>| match (own, action.detail.is_some()) {
                // level with the first of two lines
                (Some(own), true) => r.child(div().self_start().pt(px(3.0)).child(own)),
                (own, _) => r.children(own),
            };
            lead(base("item", state, Role::MenuItem).pl(start(action.inset)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(action.label)
                        .children(action.detail.clone().map(|words| {
                            div()
                                .text_role(t, TextRole::Help)
                                .text_color(t.color("muted-foreground"))
                                .child(words)
                        })),
                )
                .children(action.shortcut.map(|words| {
                    div()
                        .pl(px(16.0))
                        .text_role(t, TextRole::Help)
                        .paint(keys)
                        .child(tracked(words, 0.1))
                }))
                .children(action.end.map(|words| {
                    div()
                        .pl(px(16.0))
                        .text_role(t, TextRole::Help)
                        .tabular()
                        .paint(keys)
                        .child(words)
                }))
                .when(!action.disabled, |r| {
                    r.cursor_pointer()
                        .on_click(move |event, window, cx| take(&item, &close, event, window, cx))
                })
                .into_any_element()
        }
        MenuItem::Check {
            label,
            lead,
            row: drawn,
            note,
            checked: on,
            disabled,
            ..
        }
        | MenuItem::Radio {
            label,
            lead,
            row: drawn,
            note,
            chosen: on,
            disabled,
            ..
        } => {
            let role = if matches!(item, MenuItem::Check { .. }) {
                Role::MenuItemCheckBox
            } else {
                Role::MenuItemRadio
            };
            let state = if disabled {
                "disabled"
            } else if lit {
                "highlighted"
            } else {
                "rest"
            };
            base("checkItem", state, role)
                .aria_toggled(on.into())
                .pl(px(28.0))
                .when(on, |r| {
                    r.child(
                        row()
                            .absolute()
                            .left(px(6.0))
                            .top_0()
                            .bottom_0()
                            .child(icons::CHECK.size(px(16.0))),
                    )
                })
                .children(draw_lead(&lead, paint(state, "checkItem").ink))
                .child(match drawn {
                    Some(LeadPicture(draw)) => row().flex_1().min_w_0().child(draw()),
                    None => div().flex_1().min_w_0().truncate().child(label),
                })
                .children(note.map(|words| {
                    let ink = paint(if lit { "highlighted" } else { "rest" }, "shortcut").ink;
                    div()
                        .flex_none()
                        .pl(px(16.0))
                        .when_some(ink, |b, ink| b.text_color(ink))
                        .child(words)
                }))
                .when(!disabled, |r| {
                    r.cursor_pointer()
                        .on_click(move |event, window, cx| take(&item, &close, event, window, cx))
                })
                .into_any_element()
        }
        MenuItem::Sub {
            label,
            icon,
            items,
            least,
        } => {
            let row = base("subTrigger", if lit { "highlighted" } else { "rest" }, Role::MenuItem)
                .pl(start(false))
                .children(icon.map(|icon| icon.size(px(16.0))))
                .child(div().flex_1().min_w_0().child(label))
                .child(icons::CHEVRON_RIGHT.size(px(16.0)));
            let open = paint("subOpen", "subTrigger");
            let place = Place::new(Side::Right, Align::Start).gap(px(0.0)).shift(px(-3.0));
            Popover::new((id.clone(), format!("sub-{i}")))
                .place(place)
                .when_some(sub, |p, sub| p.held_by(sub))
                .trigger(move |handle, _, cx| {
                    row.when(handle.is_open(cx), |r| r.paint(open).aria_expanded(true))
                        .cursor_pointer()
                        .on_click(handle.toggles())
                })
                .content(move |handle, room, window, cx| {
                    let handle = handle.clone();
                    let focus = handle.focus_handle(cx);
                    let back = handle.clone();
                    let shut = Rc::new(move |window: &mut Window, cx: &mut App| {
                        handle.hide(window, cx);
                        close(window, cx);
                    });
                    div()
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "left" {
                                cx.stop_propagation();
                                back.hide(window, cx);
                            }
                        })
                        .child(list(
                            "submenu".into(),
                            items,
                            (least, None),
                            corner,
                            room,
                            &place,
                            focus,
                            false,
                            shut,
                            window,
                            cx,
                        ))
                })
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highlight_skips_what_cannot_be_taken_and_stops_at_the_ends() {
        let takes = [false, true, false, true];
        let mut h = Highlight::default();
        h.step(true, &takes);
        assert_eq!(h.at, Some(1));
        h.step(true, &takes);
        h.step(true, &takes);
        assert_eq!(h.at, Some(3));
        h.step(false, &takes);
        h.step(false, &takes);
        assert_eq!(h.at, Some(1));
    }

    #[test]
    fn typing_finds_the_next_row_that_starts_so() {
        let words = [Some("Rename"), None, Some("Remove"), Some("Duplicate")];
        let now = Instant::now();
        let mut h = Highlight::default();
        h.type_ahead("r", &words, now);
        assert_eq!(h.at, Some(0));
        h.type_ahead("r", &words, now + Duration::from_secs(2));
        assert_eq!(h.at, Some(2));
        h.type_ahead("d", &words, now + Duration::from_secs(4));
        assert_eq!(h.at, Some(3));
    }
}

//! The tools of a graph editor in one bar, with a menu for the layout of the graph.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Div, ElementId, Role, SharedString, Stateful, Window, div, prelude::*, px};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, Icon, Menu, MenuItem, Outline, PaintExt, Place, Side, TextExt, TextRole, Tokens, Tooltip, focus_outline,
    icons, ring, row, shortcut_label, tokens, word, words::phrase,
};

use crate::controls::GraphControls;
use crate::edge::GraphRouting;
use crate::layout::{GraphDirection, GraphSpacing};

/// The bar's height: a button, the padding and the edge.
pub(crate) const TOOLBAR_HEIGHT: f32 = BUTTON + 6.0;
const BUTTON: f32 = 28.0;
const GLYPH: f32 = 14.0;

type Act = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button with the look of a [`GraphToolbar`]: an icon with a tooltip. The tooltip shows its
/// label, or a longer sentence if there is one, and the key with the same function.
#[derive(IntoElement)]
pub struct GraphToolbarButton {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    tooltip: Option<SharedString>,
    shortcut: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    menu: Option<Vec<MenuItem>>,
    act: Option<Act>,
}

impl GraphToolbarButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            tooltip: None,
            shortcut: None,
            disabled: false,
            reason: None,
            menu: None,
            act: None,
        }
    }

    pub fn tooltip(mut self, words: impl Into<SharedString>) -> Self {
        self.tooltip = Some(words.into());
        self
    }

    /// The keys with the same function, such as `mod-z`.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// Whether the button is disabled. Use [`Self::reason`] when the bar does not show the reason.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The reason why the button is disabled now. Its tooltip shows it.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Opens a menu in place of an action on a press.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = Some(items.into_iter().collect());
        self
    }

    pub fn on_click(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.act = Some(Rc::new(act));
        self
    }

    fn face(self, act: Act, open: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let id = ElementId::from((self.id, "button"));
        let (el, focus) = tool(id.clone(), self.label.clone(), &t, window, cx);
        let shut = self.disabled || self.reason.is_some();
        let el = el
            .justify_center()
            .size(t.target(px(BUTTON)))
            .text_color(t.color("muted-foreground"))
            .when(open, |el| el.bg(t.color("hover")).text_color(t.color("foreground")))
            .when(shut, |el| el.opacity(0.4).cursor_default())
            .when(!shut, |el| {
                let (ink, wash) = (t.color("foreground"), t.color("hover"));
                el.hover(move |el| el.text_color(ink).bg(wash))
                    .on_click(move |event, window, cx| act(event, window, cx))
            })
            .child(self.icon.size(px(GLYPH)));
        if open {
            return el.into_any_element();
        }
        let tip = match self.reason {
            Some(reason) => Tooltip::new(reason),
            None => {
                let keys = self.shortcut.map(|keys| shortcut_label(&keys, cx));
                Tooltip::new(self.tooltip.unwrap_or(self.label)).keys(keys)
            }
        };
        let tip = tip.side(Side::Bottom);
        tip.on(id, focus, el, window, cx).into_any_element()
    }
}

impl RenderOnce for GraphToolbarButton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let menu = self.menu.take().filter(|_| !self.disabled && self.reason.is_none());
        let Some(items) = menu else {
            let act = self.act.take().unwrap_or_else(|| Rc::new(|_, _, _| {}));
            return self.face(act, false, window, cx);
        };
        let menu = Menu::new((self.id.clone(), "menu"), items);
        menu.place(Place::new(Side::Bottom, Align::End))
            .min_width(px(192.0))
            .trigger(move |handle, window, cx| {
                let (open, handle) = (handle.is_open(cx), handle.clone());
                self.face(
                    Rc::new(move |_, window, cx| handle.toggle(window, cx)),
                    open,
                    window,
                    cx,
                )
            })
            .into_any_element()
    }
}

/// What every button of the bar is, and whether to draw its focus: the ring is inside, clear of
/// the button beside it.
fn tool(id: ElementId, name: SharedString, t: &Tokens, window: &mut Window, cx: &mut App) -> (Stateful<Div>, bool) {
    let (el, focus) = pressable(id, name, window, cx);
    let outline = focus_outline(t);
    let inside = Outline {
        offset: -outline.width,
        ..outline
    };
    let radius = t.radius("chip");
    let el = el
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .rounded(radius)
        .when(focus.visible, |el| el.child(ring(inside, radius, px(0.0))));
    (el, focus.visible)
}

/// A bar with undo and redo, a tidy layout, the zoom and the fit of the view, and the number of
/// steps with a problem. The app's own buttons are after them. Each group shows only when it has a
/// handler or data. The zoom, the fit and the tidy layout do not show while the canvas is empty.
#[derive(IntoElement)]
pub struct GraphToolbar {
    id: ElementId,
    controls: Option<GraphControls>,
    history: Option<((bool, Act), (bool, Act))>,
    layout: Option<Act>,
    issues: Option<(usize, Option<Act>)>,
    children: Vec<AnyElement>,
}

impl GraphToolbar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            controls: None,
            history: None,
            layout: None,
            issues: None,
            children: Vec::new(),
        }
    }

    /// The controls that zoom and fit the canvas. Do not set them when the canvas has its own
    /// buttons.
    pub fn controls(mut self, controls: &GraphControls) -> Self {
        self.controls = Some(controls.clone());
        self
    }

    /// Undo and redo, each with whether there is a step to undo or redo.
    pub fn history(
        mut self,
        (can_undo, can_redo): (bool, bool),
        undo: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        redo: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.history = Some(((can_undo, Rc::new(undo)), (can_redo, Rc::new(redo))));
        self
    }

    /// Called to do the layout of the graph again.
    pub fn on_layout(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.layout = Some(Rc::new(act));
        self
    }

    /// The number of things with a problem.
    pub fn issues(mut self, count: usize) -> Self {
        self.issues = Some((count, self.issues.and_then(|(_, act)| act)));
        self
    }

    /// Called on a press on the count, to go to the first problem.
    pub fn on_issues(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.issues = Some((self.issues.map_or(0, |(count, _)| count), Some(Rc::new(act))));
        self
    }
}

impl ParentElement for GraphToolbar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for GraphToolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let button = |key: &'static str, icon: Icon, act: Act| {
            GraphToolbarButton::new(key, icon, word(cx, key)).on_click(move |event, window, cx| act(event, window, cx))
        };
        let empty = self.controls.as_ref().is_some_and(|controls| controls.is_empty(cx));
        let mut groups: Vec<AnyElement> = Vec::new();
        if let Some(((can_undo, undo), (can_redo, redo))) = self.history {
            let undo = button("graphToolbar.undo", icons::UNDO_2, undo).shortcut("mod-z");
            let redo = button("graphToolbar.redo", icons::REDO_2, redo).shortcut("mod-shift-z");
            let pair = row().child(undo.disabled(!can_undo)).child(redo.disabled(!can_redo));
            groups.push(pair.into_any_element());
        }
        let layout = self.layout.filter(|_| !empty);
        let controls = self.controls.filter(|_| !empty);
        if layout.is_some() || controls.is_some() {
            type Move = fn(&GraphControls, &mut App);
            let views: [(&'static str, Icon, Move); 3] = [
                ("graphToolbar.zoomOut", icons::ZOOM_OUT, GraphControls::zoom_out),
                ("graphToolbar.zoomIn", icons::ZOOM_IN, GraphControls::zoom_in),
                ("graphToolbar.fit", icons::SCAN, GraphControls::fit),
            ];
            let views = controls.map(|controls| {
                views.map(|(key, icon, act)| {
                    let controls = controls.clone();
                    button(key, icon, Rc::new(move |_, _, cx| act(&controls, cx)))
                })
            });
            let group = row()
                .children(layout.map(|act| button("graphToolbar.layout", icons::NETWORK, act)))
                .children(views.into_iter().flatten());
            groups.push(group.into_any_element());
        }
        if let Some((count, act)) = self.issues {
            groups.push(problems(count, act, &t, window, cx));
        }
        if !self.children.is_empty() {
            groups.push(row().gap(px(4.0)).children(self.children).into_any_element());
        }
        let divider = || {
            let line = div().flex_none().mx(px(2.0)).w(px(1.0)).h(px(16.0));
            line.bg(t.color("border")).into_any_element()
        };
        let parts = groups.into_iter().enumerate();
        let parts = parts.flat_map(|(nth, group)| (nth > 0).then(divider).into_iter().chain([group]));
        row()
            .id(self.id)
            .role(Role::Toolbar)
            .aria_label(word(cx, "graphToolbar.label"))
            .max_w_full()
            .gap(px(2.0))
            .p(px(2.0))
            .border_1()
            .border_color(t.color("border"))
            .corner(&t, "control")
            .bg(t.color("card"))
            .elevation(&t, "node")
            .overflow_x_scroll()
            .children(parts)
    }
}

/// How many things have a problem, a button where it leads somewhere.
fn problems(count: usize, act: Option<Act>, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
    let bad = count > 0;
    let words: SharedString = match bad {
        true => phrase(cx, "graphToolbar.issues", &[("count", count.into())]),
        false => word(cx, "graphToolbar.clean"),
    };
    let (icon, role, ink) = match bad {
        true => (icons::CIRCLE_ALERT, TextRole::Badge, t.color("critical-ink")),
        false => (icons::CIRCLE_CHECK, TextRole::Help, t.color("muted-foreground")),
    };
    let fill = |el: Div| {
        el.gap(px(6.0))
            .px(px(6.0))
            .text_role(t, role)
            .text_color(ink)
            .whitespace_nowrap()
            .child(icon.size(px(GLYPH)))
            .child(words.clone())
    };
    let height = t.target(px(BUTTON));
    match act.filter(|_| bad) {
        Some(act) => {
            let (el, _) = tool("issues".into(), words.clone(), t, window, cx);
            let wash = t.color("hover");
            let el = el.h(height).hover(move |el| el.bg(wash));
            el.child(fill(row()))
                .on_click(move |event, window, cx| act(event, window, cx))
                .into_any_element()
        }
        None => fill(row()).flex_none().h(height).into_any_element(),
    }
}

/// The layout of a graph, as the user chose it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphLayoutChoice {
    pub direction: GraphDirection,
    pub routing: GraphRouting,
    pub spacing: GraphSpacing,
}

/// A toolbar button that opens a menu for the layout of the graph. The user chooses its direction,
/// the path of its edges and its spacing. The menu closes after a choice.
#[derive(IntoElement)]
pub struct GraphLayoutMenu {
    id: ElementId,
    value: GraphLayoutChoice,
    direction: bool,
    change: Option<Rc<dyn Fn(&GraphLayoutChoice, &mut Window, &mut App)>>,
}

impl GraphLayoutMenu {
    /// A menu with `value` as the current choice.
    pub fn new(id: impl Into<ElementId>, value: GraphLayoutChoice) -> Self {
        Self {
            id: id.into(),
            value,
            direction: true,
            change: None,
        }
    }

    pub fn on_change(mut self, change: impl Fn(&GraphLayoutChoice, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Removes the direction from the menu, for an app that sets it itself.
    pub fn no_direction(mut self) -> Self {
        self.direction = false;
        self
    }
}

impl RenderOnce for GraphLayoutMenu {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = self.value;
        let choice = |key: &str, to: GraphLayoutChoice| {
            let change = self.change.clone();
            MenuItem::radio(word(cx, key), to == now, move |_, window, cx| {
                if let Some(change) = &change {
                    change(&to, window, cx);
                }
            })
        };
        let label = |key: &str| MenuItem::label(word(cx, key));
        let mut items = Vec::new();
        if self.direction {
            let to = |direction| GraphLayoutChoice { direction, ..now };
            items.extend([
                label("graphLayoutMenu.direction"),
                choice("graphLayoutMenu.right", to(GraphDirection::Right)),
                choice("graphLayoutMenu.down", to(GraphDirection::Down)),
                MenuItem::Separator,
            ]);
        }
        let to = |routing| GraphLayoutChoice { routing, ..now };
        items.extend([
            label("graphLayoutMenu.routing"),
            choice("graphLayoutMenu.orthogonal", to(GraphRouting::Orthogonal)),
            choice("graphLayoutMenu.polyline", to(GraphRouting::Polyline)),
            choice("graphLayoutMenu.splines", to(GraphRouting::Splines)),
            MenuItem::Separator,
        ]);
        let to = |spacing| GraphLayoutChoice { spacing, ..now };
        items.extend([
            label("graphLayoutMenu.spacing"),
            choice("graphLayoutMenu.compact", to(GraphSpacing::COMPACT)),
            choice("graphLayoutMenu.normal", to(GraphSpacing::NORMAL)),
            choice("graphLayoutMenu.roomy", to(GraphSpacing::ROOMY)),
        ]);
        GraphToolbarButton::new(self.id, icons::SLIDERS_HORIZONTAL, word(cx, "graphLayoutMenu.label")).menu(items)
    }
}

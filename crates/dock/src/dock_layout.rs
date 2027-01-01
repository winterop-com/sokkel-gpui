//! Dock layout (sokkel-design `parts/dock-layout`): the workspace of an editor, with panes around
//! its documents.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Orientation, Pixels, Point, Role, SharedString, Size, Stateful, Subscription, WeakEntity, Window,
    canvas, container_query, div, point, prelude::*, px,
};
use sokkel_gpui::memory::{keep, kept};
use sokkel_gpui::parts::keep_focus;
use sokkel_gpui::{
    ControlSize, DragData, DragPreview, Icon, IconButton, MenuAction, MenuItem, Paint, PaintExt, PaneTab, PaneTabs,
    PaneTabsSize, ResizeEdge, Side, TextExt, TextRole, Tokens, Weight, col, dialogs_open, focus, focus_outline, icons,
    phrase, probe, ring, row, scroll_area, sideways, spoken, tokens, tracked, word,
};

use crate::{
    carry::{Carried, Carry, Place, Target, most, spot, step, under},
    layout::{
        DOCK_SIDES, DockAction, DockLayoutInput, DockLayoutValue, DockSide, dock_layout, dock_pane_min, dock_pane_size,
    },
};

/// One panel of a dock layout.
pub struct DockPanel {
    id: SharedString,
    title: SharedString,
    icon: Option<Icon>,
    content: Option<AnyElement>,
    fill: bool,
    actions: Vec<AnyElement>,
}

impl DockPanel {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            content: None,
            fill: false,
            actions: Vec::new(),
        }
    }

    /// Sets the icon of the panel. It shows in the strip of a folded pane, and on the tab when the
    /// titles do not fit.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Makes the content as tall as the pane. Use it for content that scrolls by itself, such as a
    /// log, or a chat above its composer.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Adds a button that acts on the panel. It is in the header of the pane while the panel shows.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

/// The width of the bottom pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DockBottomSpan {
    /// Only below the documents, between the side panes.
    #[default]
    Documents,
    /// Across the full workspace, also below the side panes, as the timeline of a video editor.
    Full,
}

type Change = Rc<dyn Fn(&DockLayoutValue, &mut Window, &mut App)>;
type Dispatch = Rc<dyn Fn(DockAction, &mut Window, &mut App)>;

/// Panes on the left, the right and the bottom around the documents, which are the children. Each
/// pane is a strip of panels. The layout fills its box.
///
/// The user can drag a tab onto another tab, a pane, a folded strip or the edge of an empty side.
/// Space or Enter on the current tab picks it up, and the arrow keys then move it. A double click
/// on a tab gives its pane the full workspace until Escape. The menu of the pane does every move
/// without a drag.
#[derive(IntoElement)]
pub struct DockLayout {
    id: ElementId,
    panels: Vec<DockPanel>,
    value: Option<DockLayoutInput>,
    default_value: Option<DockLayoutInput>,
    change: Option<Change>,
    span: DockBottomSpan,
    remember: Option<String>,
    outside: Vec<DockSide>,
    documents: Vec<AnyElement>,
}

impl DockLayout {
    pub fn new(id: impl Into<ElementId>, panels: impl IntoIterator<Item = DockPanel>) -> Self {
        Self {
            id: id.into(),
            panels: panels.into_iter().collect(),
            value: None,
            default_value: None,
            change: None,
            span: DockBottomSpan::default(),
            remember: None,
            outside: Vec::new(),
            documents: Vec::new(),
        }
    }

    /// The layout, when the app controls it. Without it, the part controls its own layout.
    pub fn value(mut self, value: impl Into<DockLayoutInput>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Stores the layout under a name while the app does not control it. The stored layout replaces
    /// the one at the start. Every dock layout with the name shows it, and the app's
    /// [`set_memory`](sokkel_gpui::set_memory) keeps it between runs.
    pub fn remember(mut self, name: impl std::fmt::Display) -> Self {
        self.remember = Some(format!("dock-layout.{name}"));
        self
    }

    /// The layout at the start, such as one that the app saved. Without it, every panel is on the
    /// left.
    pub fn default_value(mut self, value: impl Into<DockLayoutInput>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    /// Called with the full layout on every change. It serializes to the JSON of the web, so that
    /// the app can store it.
    pub fn on_change(mut self, change: impl Fn(&DockLayoutValue, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The sides whose fold button and open button the app draws in another place. For these sides, the part does not
    /// draw them. An editor gives its left side here, and folds it with the sidebar button of its top bar:
    /// [`TopBar::sidebar`](sokkel_gpui::TopBar::sidebar) with [`DockLayoutValue::is_open`] and
    /// [`DockLayoutValue::with_open`]. The strip of the side keeps a button for each panel, and the menu of its pane
    /// keeps fold. Below 768, this has no effect on the left and the right side.
    pub fn toggle_outside(mut self, sides: impl IntoIterator<Item = DockSide>) -> Self {
        self.outside = sides.into_iter().collect();
        self
    }

    pub fn bottom_span(mut self, span: DockBottomSpan) -> Self {
        self.span = span;
        self
    }
}

impl ParentElement for DockLayout {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.documents.extend(children);
    }
}

/// What the workspace keeps from frame to frame.
struct DockState {
    /// The layout when the app holds none.
    own: Option<DockLayoutValue>,
    /// The layout as drawn, or as changed since.
    layout: DockLayoutValue,
    dispatch: Option<Dispatch>,
    /// On a phone, the side pane open over the documents.
    overlay: Option<DockSide>,
    carry: Option<Carry>,
    places: Vec<Place>,
    /// The focus while the arrows carry a panel, and the panel that takes it back.
    focus: FocusHandle,
    refocus: Option<SharedString>,
    _keys: Subscription,
}

impl DockState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = window.window_handle();
        let keys = cx.observe_keystrokes(move |this, event, window, cx| {
            let free = window.window_handle() == own && event.action.is_none() && dialogs_open(window, cx) == 0;
            if free && event.keystroke.key == "escape" {
                this.escape(window, cx);
            }
        });
        Self {
            own: None,
            layout: dock_layout(None, &[]),
            dispatch: None,
            overlay: None,
            carry: None,
            places: Vec::new(),
            focus: cx.focus_handle(),
            refocus: None,
            _keys: keys,
        }
    }

    /// Escape where nothing else took it: puts a dragged tab back, folds the pane over the
    /// documents, or gives the room back from a maximized one.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.carry.take().is_some() {
            cx.stop_active_drag(window);
        } else if self.overlay.take().is_none()
            && self.layout.maximized.is_some()
            && let Some(dispatch) = self.dispatch.clone()
        {
            window.defer(cx, move |window, cx| {
                dispatch(DockAction::Maximize { side: None }, window, cx)
            });
        }
        cx.notify();
    }

    fn set_over(&mut self, over: Option<Target>, cx: &mut Context<Self>) {
        if let Some(carry) = &mut self.carry
            && carry.over != over
        {
            carry.over = over;
            cx.notify();
        }
    }

    fn by_keys(&self) -> bool {
        self.carry.as_ref().is_some_and(|carry| carry.copy.is_some())
    }

    /// Lets the panel go where it is, or puts it back; from the keyboard its tab takes the focus.
    fn let_go(&mut self, land: bool, phone: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(carry) = self.carry.take() else {
            return;
        };
        cx.notify();
        if carry.copy.is_some() {
            self.refocus = Some(carry.panel.clone());
        }
        let Some(over) = carry.over.filter(|_| land) else {
            return;
        };
        let (side, at) = (over.side(), over.at());
        let itself = at.is_some_and(|at| {
            self.layout
                .pane(side)
                .panels
                .get(at)
                .is_some_and(|id| **id == *carry.panel)
        });
        if itself {
            return;
        }
        if phone && side != DockSide::Bottom {
            self.overlay = Some(side);
        }
        if let Some(dispatch) = self.dispatch.clone() {
            let panel = carry.panel.to_string();
            window.defer(cx, move |window, cx| {
                dispatch(DockAction::Move { panel, to: side, at }, window, cx)
            });
        }
    }
}

impl RenderOnce for DockLayout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state((self.id.clone(), "dock"), cx, DockState::new);
        let ids: Vec<&str> = self.panels.iter().map(|panel| panel.id.as_ref()).collect();
        let remember = self.remember.filter(|_| self.value.is_none());
        let kept = remember.as_ref().and_then(|name| kept(name, cx));
        let own = match kept.and_then(|kept| serde_json::from_str(&kept).ok()) {
            Some(kept) => Some(kept),
            None => state.read(cx).own.as_ref().map(DockLayoutInput::from),
        };
        let layout = dock_layout(
            self.value.as_ref().or(own.as_ref()).or(self.default_value.as_ref()),
            &ids,
        );
        let (held, change) = (self.value.is_some(), self.change);
        // weak: the state holds this for its keys
        let weak = state.downgrade();
        let dispatch: Dispatch = Rc::new(move |action, window, cx| {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let now = &state.read(cx).layout;
            let next = now.reduce(&action);
            if next == *now {
                return;
            }
            state.update(cx, |state, cx| {
                state.layout = next.clone();
                if !held {
                    state.own = Some(next.clone());
                }
                cx.notify();
            });
            if let Some(name) = &remember
                && let Ok(layout) = serde_json::to_string(&next)
            {
                keep(name, layout, cx);
            }
            if let Some(change) = &change {
                change(&next, window, cx);
            }
        });
        let phone = t.phone;
        state.update(cx, |state, cx| {
            state.layout = layout.clone();
            state.dispatch = Some(dispatch.clone());
            state.overlay = state
                .overlay
                .filter(|side| phone && layout.maximized.is_none() && !layout.pane(*side).panels.is_empty());
            // a drag gpui ended by itself, as when another window took it
            if state.carry.is_some() && !state.by_keys() && !cx.has_active_drag() {
                state.carry = None;
            }
        });
        let handle = state.read(cx).focus.clone();
        // a pane folded or emptied by its own button is drawn no more
        keep_focus((self.id.clone(), "kept"), &handle, &handle, window, cx);
        let (span, panels, documents, outside) = (self.span, self.panels, self.documents, self.outside);
        let weak = state.downgrade();
        div()
            .id(self.id)
            .size_full()
            .min_w_0()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .paint(t.paint("dock-layout.base.rest.workspace"))
            .track_focus(&handle.tab_stop(false))
            .on_key_down(move |event, window, cx| carry_by_key(&weak, event, phone, window, cx))
            .child(container_query(move |room, window, cx| {
                state.update(cx, |state, _| state.places.clear());
                let dock = Dock {
                    room,
                    state: state.downgrade(),
                    dispatch,
                    carried: state.read(cx).carry.as_ref().map(|carry| carry.panel.clone()),
                    over: state.read(cx).carry.as_ref().and_then(|carry| carry.over),
                    overlay: state.read(cx).overlay,
                    refocus: state.read(cx).refocus.clone(),
                    layout,
                    outside,
                    t,
                };
                dock.draw(span, panels, documents, window, cx)
            }))
    }
}

/// The arrows, Space, Enter and Escape while a panel is carried from the keyboard.
fn carry_by_key(state: &WeakEntity<DockState>, event: &KeyDownEvent, phone: bool, window: &mut Window, cx: &mut App) {
    let toward = match event.keystroke.key.as_str() {
        "left" => point(-1.0, 0.0),
        "right" => point(1.0, 0.0),
        "up" => point(0.0, -1.0),
        "down" => point(0.0, 1.0),
        _ => Point::default(),
    };
    let key = event.keystroke.key.clone();
    let held = event.is_held;
    let _ = state.update(cx, |state, cx| {
        if !state.by_keys() {
            return;
        }
        cx.stop_propagation();
        match key.as_str() {
            "space" | "enter" if !held => state.let_go(true, phone, window, cx),
            "escape" => state.let_go(false, phone, window, cx),
            _ if toward != Point::default() => {
                let from = state.carry.as_ref().and_then(|carry| carry.over);
                if let Some(next) = from.and_then(|from| step(&state.places, from, toward)) {
                    state.set_over(Some(next), cx);
                }
            }
            _ => {}
        }
    });
}

fn side_of(side: DockSide) -> Side {
    match side {
        DockSide::Left => Side::Left,
        DockSide::Right => Side::Right,
        DockSide::Bottom => Side::Bottom,
    }
}

/// The side of a pane its documents are on.
fn toward_documents(side: DockSide) -> Side {
    match side {
        DockSide::Left => Side::Right,
        DockSide::Right => Side::Left,
        DockSide::Bottom => Side::Top,
    }
}

fn key_of(side: DockSide) -> &'static str {
    match side {
        DockSide::Left => "left",
        DockSide::Right => "right",
        DockSide::Bottom => "bottom",
    }
}

fn say(cx: &App, id: &str) -> SharedString {
    word(cx, &format!("dockLayout.{id}"))
}

/// `openLeft`, `moveBottom`: a word's id with the side at its end.
fn by_side(verb: &str, side: DockSide) -> String {
    let (first, rest) = key_of(side).split_at(1);
    format!("dockLayout.{verb}{}{rest}", first.to_uppercase())
}

/// A panel's title in small capitals.
const TRACKING: f32 = 0.025;

/// One frame's drawing.
struct Dock {
    room: Size<Pixels>,
    state: WeakEntity<DockState>,
    dispatch: Dispatch,
    layout: DockLayoutValue,
    /// The sides folded and opened by a button of the app.
    outside: Vec<DockSide>,
    carried: Option<SharedString>,
    over: Option<Target>,
    overlay: Option<DockSide>,
    refocus: Option<SharedString>,
    t: Rc<Tokens>,
}

/// What stands at a side.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Nothing,
    Pane,
    Strip,
    DropEdge,
}

impl Dock {
    fn paint(&self, state: &str, piece: &str) -> Paint {
        self.t.paint(&format!("dock-layout.base.{state}.{piece}"))
    }

    /// Whether a button of the app folds this side and opens it. A phone shows the side panes in
    /// another way, with their own buttons.
    fn is_outside(&self, side: DockSide) -> bool {
        self.outside.contains(&side) && (!self.t.phone || side == DockSide::Bottom)
    }

    fn look(&self, side: DockSide) -> Look {
        let pane = self.layout.pane(side);
        match self.layout.maximized {
            Some(at) if at == side => Look::Pane,
            Some(_) => Look::Nothing,
            None if pane.panels.is_empty() => {
                if self.carried.is_some() {
                    Look::DropEdge
                } else {
                    Look::Nothing
                }
            }
            None if pane.folded || (self.t.phone && side != DockSide::Bottom) => Look::Strip,
            None => Look::Pane,
        }
    }

    fn draw(
        self,
        span: DockBottomSpan,
        mut panels: Vec<DockPanel>,
        documents: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let maximized = self.layout.maximized;
        let mut edge = |side: DockSide, window: &mut Window, cx: &mut App| match self.look(side) {
            Look::Nothing => None,
            Look::Pane => Some(self.pane(side, false, &mut panels, cx)),
            Look::Strip => Some(self.strip(side, &panels, window, cx)),
            Look::DropEdge => Some(self.drop_edge(side, window, cx)),
        };
        let left = edge(DockSide::Left, window, cx);
        let right = edge(DockSide::Right, window, cx);
        let bottom = edge(DockSide::Bottom, window, cx);
        let overlay = self.overlay.map(|side| self.pane(side, true, &mut panels, cx));

        let shown = maximized.is_none();
        let documents = scroll_area("documents", window, cx, |area| area.children(documents)).map(|d| {
            if shown {
                d.flex_1().min_w_0()
            } else {
                // out of sight, but still there with all it keeps
                d.absolute().inset_0().invisible()
            }
        });
        let row = |fills: bool| {
            row()
                .relative()
                .items_stretch()
                .min_w_0()
                .min_h_0()
                .when(fills, |r| r.flex_1())
        };
        let page = match span {
            DockBottomSpan::Full => {
                let upper = maximized != Some(DockSide::Bottom);
                col()
                    .child(
                        row(upper)
                            .children(left)
                            .child(documents)
                            .children(right)
                            .children(self.scrim())
                            .children(overlay),
                    )
                    .children(bottom)
            }
            DockBottomSpan::Documents => {
                let middle = shown || maximized == Some(DockSide::Bottom);
                col().child(
                    row(true)
                        .children(left)
                        .child(
                            col()
                                .min_w_0()
                                .min_h_0()
                                .when(middle, |m| m.flex_1())
                                .child(documents)
                                .children(bottom),
                        )
                        .children(right)
                        .children(self.scrim())
                        .children(overlay),
                )
            }
        };
        page.size_full()
            .relative()
            .child(self.hears_the_pointer())
            .children(self.copy(cx))
            .children(self.said(&panels, cx))
            .into_any_element()
    }

    /// Follows a panel the pointer carries, wherever it goes.
    fn hears_the_pointer(&self) -> impl IntoElement + use<> {
        let (state, phone) = (self.state.clone(), self.t.phone);
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moved = state.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if !phase.capture() || !cx.has_active_drag() {
                        return;
                    }
                    let _ = moved.update(cx, |state, cx| {
                        let over = under(&state.places, event.position);
                        state.set_over(over, cx);
                    });
                });
                let pressed = state.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                    let _ = pressed.update(cx, |state, cx| {
                        if phase.capture() && state.by_keys() {
                            state.let_go(false, phone, window, cx);
                        }
                    });
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() && cx.has_active_drag() {
                        let _ = state.update(cx, |state, cx| state.let_go(true, phone, window, cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// The title the arrows carry, beside the place it would land.
    fn copy(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let state = self.state.upgrade()?;
        let state = state.read(cx);
        let carry = state.carry.as_ref()?;
        let (copy, over) = (carry.copy.clone()?, carry.over?);
        // last frame's places, for this frame's are still being laid out
        let place = self.state.clone();
        Some(
            canvas(
                move |bounds, window, cx| {
                    let state = place.upgrade()?;
                    let at = spot(&state.read(cx).places, over)?;
                    let mut copy = copy.into_any_element();
                    let taken = copy.layout_as_root(gpui::AvailableSpace::min_size(), window, cx);
                    let last = bounds.bottom_right() - point(taken.width, taken.height);
                    let at = point(at.x.min(last.x).max(bounds.left()), at.y.min(last.y).max(bounds.top()));
                    copy.prepaint_at(at, window, cx);
                    Some(copy)
                },
                |_, copy, window, cx| {
                    if let Some(mut copy) = copy {
                        copy.paint(window, cx);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    /// Where the carried panel is, for a screen reader.
    fn said(&self, panels: &[DockPanel], cx: &App) -> Option<impl IntoElement + use<>> {
        let title = |id: &str| panels.iter().find(|p| *p.id == *id).map(|p| p.title.clone());
        let item = title(self.carried.as_ref()?)?;
        let words = match self.over {
            Some(over) => {
                let side = over.side();
                let tab = over
                    .at()
                    .and_then(|at| title(self.layout.pane(side).panels.get(at)?.as_str()));
                let target = tab.unwrap_or_else(|| say(cx, key_of(side)));
                phrase(
                    cx,
                    "dragDrop.over",
                    &[("item", (&item).into()), ("target", (&target).into())],
                )
            }
            None => phrase(cx, "dragDrop.pickedUp", &[("item", (&item).into())]),
        };
        Some(spoken("carried", words))
    }

    /// Takes the presses beside a pane open over the documents; the strips stay.
    fn scrim(&self) -> Option<impl IntoElement + use<>> {
        self.overlay?;
        let state = self.state.clone();
        let strip = |side| match self.look(side) {
            Look::Strip => self.strip_width(),
            _ => px(0.0),
        };
        Some(
            div()
                .id("scrim")
                .absolute()
                .top_0()
                .bottom_0()
                .left(strip(DockSide::Left))
                .right(strip(DockSide::Right))
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    let _ = state.update(cx, |state, cx| {
                        state.overlay = None;
                        cx.notify();
                    });
                }),
        )
    }

    fn strip_width(&self) -> Pixels {
        ControlSize::Xs.height(&self.t) + px(9.0)
    }

    /// The ground of what stands at a side: its rule toward the documents and, with a panel carried
    /// over it, the ring inside it.
    fn ground(&self, side: DockSide, piece: &str) -> (Div, Option<Div>) {
        let over = self.over == Some(Target::End(side));
        let paint = self.paint(if over { "dropOver" } else { "rest" }, piece);
        let ground = div()
            .paint(paint)
            .when_some(paint.rule, |g, rule| g.border_color(rule))
            .map(|g| match side {
                DockSide::Left => g.border_r_1(),
                DockSide::Right => g.border_l_1(),
                DockSide::Bottom => g.border_t_1(),
            });
        let lit = paint
            .ring
            .map(|(color, width)| div().absolute().inset_0().border(width).border_color(color));
        (ground, lit)
    }

    fn fold(&self, side: DockSide) -> impl Fn(&mut Window, &mut App) + Clone + use<> {
        let (state, dispatch) = (self.state.clone(), self.dispatch.clone());
        let over = self.overlay == Some(side);
        move |window, cx| {
            if over {
                let _ = state.update(cx, |state, cx| {
                    state.overlay = None;
                    cx.notify();
                });
            } else {
                dispatch(DockAction::Fold { side, folded: true }, window, cx);
            }
        }
    }

    /// An open pane: its tabs with the add, menu and fold buttons, the shown panel, and its edge.
    fn pane(&self, side: DockSide, overlay: bool, panels: &mut [DockPanel], cx: &App) -> AnyElement {
        let pane = self.layout.pane(side);
        let fill = self.layout.maximized == Some(side);
        let name = say(cx, key_of(side));
        let act = |action: DockAction| {
            let dispatch = self.dispatch.clone();
            move |window: &mut Window, cx: &mut App| dispatch(action.clone(), window, cx)
        };
        let item = |label: SharedString, action: DockAction| {
            let act = act(action);
            MenuItem::action(label, move |_, window, cx| act(window, cx))
        };

        let mut menu: Vec<MenuItem> = if fill {
            vec![
                item(say(cx, "restore"), DockAction::Maximize { side: None })
                    .icon(icons::MINIMIZE_2)
                    .into(),
            ]
        } else {
            let fold = self.fold(side);
            vec![
                MenuItem::action(say(cx, "fold"), move |_, window, cx| fold(window, cx))
                    .icon(fold_icon(side))
                    .into(),
                item(say(cx, "maximize"), DockAction::Maximize { side: Some(side) })
                    .icon(icons::MAXIMIZE_2)
                    .into(),
            ]
        };
        let active = pane
            .active
            .as_ref()
            .and_then(|id| panels.iter().find(|panel| *panel.id == **id));
        if let Some(active) = active {
            let about = |id: &str| phrase(cx, id, &[("panel", (&active.title).into())]);
            let panel = active.id.to_string();
            menu.push(MenuItem::Separator);
            for to in DOCK_SIDES.into_iter().filter(|to| *to != side) {
                let action = DockAction::Move {
                    panel: panel.clone(),
                    to,
                    at: None,
                };
                menu.push(item(about(&by_side("move", to)), action).into());
            }
            menu.push(MenuItem::Separator);
            menu.push(item(about("dockLayout.close"), DockAction::Close { panel }).into());
        }
        let closed: Vec<MenuItem> = if self.layout.closed.is_empty() {
            let none: MenuAction = MenuItem::action(say(cx, "noneClosed"), |_, _, _| {}).disabled(true);
            vec![none.into()]
        } else {
            self.layout
                .closed
                .iter()
                .filter_map(|id| panels.iter().find(|panel| *panel.id == **id))
                .map(|panel| {
                    let action = DockAction::Reopen {
                        panel: panel.id.to_string(),
                        to: side,
                        at: None,
                    };
                    item(panel.title.clone(), action).into()
                })
                .collect()
        };
        let end = (fill || !self.is_outside(side)).then(|| {
            if fill {
                let restore = act(DockAction::Maximize { side: None });
                IconButton::new("fold", icons::MINIMIZE_2, say(cx, "restore"))
                    .pressed(true)
                    .on_click(move |_, window, cx| restore(window, cx))
            } else {
                let fold = self.fold(side);
                IconButton::new("fold", fold_icon(side), say(cx, "fold"))
                    .on_click(move |_, window, cx| fold(window, cx))
            }
        });

        let shown = pane.active.clone();
        let titles: Vec<(SharedString, SharedString)> = pane
            .panels
            .iter()
            .filter_map(|id| panels.iter().find(|panel| *panel.id == **id))
            .map(|panel| (panel.id.clone(), panel.title.clone()))
            .collect();
        let tabs: Vec<PaneTab> = pane
            .panels
            .iter()
            .filter_map(|id| {
                let panel = panels.iter_mut().find(|panel| *panel.id == **id)?;
                let mut tab = PaneTab::new(panel.id.clone(), panel.title.clone()).icon(panel.icon);
                if Some(id) == shown.as_ref() {
                    let content = panel.content.take();
                    tab = tab.content(match panel.fill {
                        // out of the flow, so that its own height does not make the pane scroll
                        true => col()
                            .relative()
                            .flex_1()
                            .child(col().absolute().inset_0().children(content)),
                        false => col().flex_1().children(content),
                    });
                    tab = panel.actions.drain(..).fold(tab, |tab, action| tab.action(action));
                }
                Some(tab)
            })
            .collect();
        let show = self.dispatch.clone();
        let strip = PaneTabs::new("tabs", tabs)
            .value(shown.clone().map(SharedString::from))
            .on_change(move |id, window, cx| show(DockAction::Show { panel: id.to_string() }, window, cx))
            .add_menu(closed)
            .add_words(say(cx, "reopen"))
            .menu(menu)
            .map(|tabs| match end {
                Some(end) => tabs.end(end.size(ControlSize::Xs)),
                None => tabs,
            })
            .side(side_of(side))
            .size(PaneTabsSize::Sm)
            .label(name.clone())
            .each_tab(self.tab(side, fill, shown, titles));

        let size = px(pane.size);
        let most = most(side, self.room);
        let size = if overlay {
            size.min(self.room.width - px(48.0))
        } else {
            size.min(most)
        };
        let edge = (!fill && !overlay && !self.t.phone).then(|| {
            let sized = self.dispatch.clone();
            ResizeEdge::new("edge", say(cx, "resize"), size)
                .side(toward_documents(side))
                .limits(px(dock_pane_min(side)), most)
                .reset(px(dock_pane_size(side)))
                .on_change(move |size, window, cx| {
                    let size = f32::from(*size);
                    sized(DockAction::Resize { side, size }, window, cx);
                })
        });
        let (ground, lit) = self.ground(side, "pane");
        let ground = ground.size_full().min_h_0().min_w_0().overflow_hidden();
        div()
            .id(key_of(side))
            .role(Role::Region)
            .aria_label(name.clone())
            .relative()
            .min_w_0()
            .min_h_0()
            .map(|p| match (fill, side) {
                (true, _) => p.flex_1().occlude(),
                (_, DockSide::Bottom) => p.flex_none().w_full().h(size),
                _ if overlay => p.absolute().top_0().bottom_0().w(size).occlude(),
                _ => p.flex_none().h_full().w(size),
            })
            .when(overlay, |p| {
                let strip = self.strip_width();
                let p = p.paint(self.paint("rest", "overlay")).elevation(&self.t, "pop");
                if side == DockSide::Left {
                    p.left(strip)
                } else {
                    p.right(strip)
                }
            })
            .text_color(self.t.color("sidebar-foreground"))
            .text_role(&self.t, TextRole::Body)
            .child(mark(&self.state, Target::End(side)))
            .child(
                if fill {
                    div().size_full().paint(self.paint("rest", "pane"))
                } else {
                    ground
                }
                .child(strip),
            )
            .children(lit)
            .child(probe(name))
            .children(edge)
            .into_any_element()
    }

    /// What a pane's tab does here beside showing its panel: it is dragged, it is picked up by the
    /// keyboard, it maximizes its pane, and it is a place to land before.
    fn tab(
        &self,
        side: DockSide,
        fill: bool,
        shown: Option<String>,
        titles: Vec<(SharedString, SharedString)>,
    ) -> impl Fn(&SharedString, &FocusHandle, Stateful<Div>, &mut Window, &mut App) -> Stateful<Div> + use<> {
        let (state, dispatch) = (self.state.clone(), self.dispatch.clone());
        let (carried, over, refocus) = (self.carried.clone(), self.over, self.refocus.clone());
        let insert = self.paint("rest", "insert");
        move |id, focus, face, window, cx| {
            let Some(at) = titles.iter().position(|(tab, _)| tab == id) else {
                return face;
            };
            if refocus.as_ref() == Some(id) {
                let (state, handle) = (state.clone(), focus.clone());
                window.defer(cx, move |window, cx| {
                    let _ = state.update(cx, |state, _| state.refocus = None);
                    window.focus(&handle, cx);
                });
            }
            let title = titles[at].1.clone();
            let is_shown = shown.as_deref() == Some(id.as_ref());
            let (picks, maximize) = (state.clone(), dispatch.clone());
            let (panel, name) = (id.clone(), title.clone());
            face.capture_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if !is_shown
                    || event.is_held
                    || !matches!(key, "enter" | "space")
                    || event.keystroke.modifiers.modified()
                {
                    return;
                }
                cx.stop_propagation();
                let copy = DragPreview::new(&DragData::new("", "", name.clone()), Point::default(), window, cx);
                let _ = picks.update(cx, |state, cx| {
                    state.carry = Some(Carry {
                        panel: panel.clone(),
                        copy: Some(copy),
                        over: Some(Target::Before(side, at)),
                    });
                    window.focus(&state.focus, cx);
                    cx.notify();
                });
            })
            .on_click(move |event, window, cx| {
                if event.click_count() == 2 {
                    let side = (!fill).then_some(side);
                    maximize(DockAction::Maximize { side }, window, cx);
                }
            })
            .map(|tab| drags(tab, &state, id, &title))
            .when(carried.as_ref() == Some(id), |tab| tab.opacity(0.5))
            .child(mark(&state, Target::Before(side, at)))
            .when(over == Some(Target::Before(side, at)), |tab| {
                tab.child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .bottom(px(4.0))
                        .left_0()
                        .w(px(2.0))
                        .paint(insert),
                )
            })
        }
    }

    /// A folded pane: its open button and a button for each of its panels.
    fn strip(&self, side: DockSide, panels: &[DockPanel], window: &mut Window, cx: &mut App) -> AnyElement {
        let across = side == DockSide::Bottom;
        let name = say(cx, key_of(side));
        let over_documents = self.t.phone && !across;
        let open = |panel: Option<SharedString>| {
            let (state, dispatch) = (self.state.clone(), self.dispatch.clone());
            move |window: &mut Window, cx: &mut App| {
                let panel = panel.as_ref().map(ToString::to_string);
                if !over_documents {
                    dispatch(DockAction::Open { side, panel }, window, cx);
                    return;
                }
                if let Some(panel) = panel {
                    dispatch(DockAction::Show { panel }, window, cx);
                }
                let _ = state.update(cx, |state, cx| {
                    state.overlay = Some(side);
                    cx.notify();
                });
            }
        };
        let toward = toward_documents(side);
        let ink = self.paint("rest", "stripButton").ink;
        let first = open(None);
        let buttons: Vec<AnyElement> = self
            .layout
            .pane(side)
            .panels
            .iter()
            .filter_map(|id| panels.iter().find(|panel| *panel.id == **id))
            .map(|panel| {
                let press = open(Some(panel.id.clone()));
                let id = ElementId::from(SharedString::from(format!("panel-{}", panel.id)));
                let button = match panel.icon {
                    Some(icon) => IconButton::new(id.clone(), icon, panel.title.clone())
                        .size(ControlSize::Xs)
                        .ink(ink)
                        .side(toward)
                        .on_click(move |_, window, cx| press(window, cx))
                        .into_any_element(),
                    None => self.standing_title(id.clone(), panel.title.clone(), side, press, window, cx),
                };
                div()
                    .id((id, "carry"))
                    .flex_none()
                    .child(button)
                    .map(|b| drags(b, &self.state, &panel.id, &panel.title))
                    .when(self.carried.as_ref() == Some(&panel.id), |b| b.opacity(0.5))
                    .into_any_element()
            })
            .collect();
        let (ground, lit) = self.ground(side, "strip");
        ground
            .id(key_of(side))
            .role(Role::Toolbar)
            .aria_label(name.clone())
            .aria_orientation(if across {
                Orientation::Horizontal
            } else {
                Orientation::Vertical
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .p(px(4.0))
            .gap(px(2.0))
            .overflow_hidden()
            .when(!across, |s| s.flex_col().w(self.strip_width()))
            .child(mark(&self.state, Target::End(side)))
            .children((!self.is_outside(side)).then(|| {
                IconButton::new("open", open_icon(side), word(cx, &by_side("open", side)))
                    .size(ControlSize::Xs)
                    .ink(ink)
                    .side(toward)
                    .on_click(move |_, window, cx| first(window, cx))
            }))
            .children(buttons)
            .children(lit)
            .child(probe(name))
            .into_any_element()
    }

    /// A strip's button for a panel without an icon: its title in small capitals, on its side but
    /// for the bottom strip.
    fn standing_title(
        &self,
        id: ElementId,
        title: SharedString,
        side: DockSide,
        press: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = &self.t;
        let focus = focus(id.clone(), window, cx);
        let mut spec = t.role(TextRole::TwoXs);
        spec.weight = t.weight(Weight::Medium);
        let words = title.to_uppercase();
        let small = ControlSize::Xs.height(t);
        let radius = ControlSize::Xs.radius(t);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(title.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(radius)
            .cursor_pointer()
            .text_spec(t, spec)
            .paint(self.paint("rest", "stripButton"))
            .hover(|b| b.paint(t.paint("button.ghost.hover.container")))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .on_click(move |_, window, cx| press(window, cx))
            .map(|b| match side {
                DockSide::Bottom => b.h(small).px(px(8.0)).child(tracked(words, TRACKING)),
                _ => b
                    .w(small)
                    .py(px(8.0))
                    .child(sideways(words, spec, TRACKING, side == DockSide::Left, t, window)),
            })
            .when(focus.visible, |b| b.child(ring(focus_outline(t), radius, px(0.0))))
            .child(probe(title))
            .into_any_element()
    }

    /// An empty pane's edge while a panel is carried, where it can be let go to start the pane.
    fn drop_edge(&self, side: DockSide, window: &mut Window, cx: &mut App) -> AnyElement {
        let words = say(cx, "drop");
        let spec = self.t.role(TextRole::TwoXs);
        let (ground, lit) = self.ground(side, "dropEdge");
        ground
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .text_spec(&self.t, spec)
            .map(|e| match side {
                DockSide::Bottom => e.h(px(32.0)).child(words),
                _ => e.w(px(32.0)).child(sideways(words, spec, 0.0, false, &self.t, window)),
            })
            .child(mark(&self.state, Target::End(side)))
            .children(lit)
            .child(probe(say(cx, key_of(side))))
            .into_any_element()
    }
}

/// Records where a place is drawn, as far as it is in sight.
fn mark(state: &WeakEntity<DockState>, target: Target) -> impl IntoElement + use<> {
    let state = state.clone();
    canvas(
        move |bounds, window, cx| {
            let bounds = bounds.intersect(&window.content_mask().bounds);
            let _ = state.update(cx, |state, _| state.places.push(Place { target, bounds }));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Makes a tab or a strip's button carry its panel by the pointer.
fn drags(
    tab: Stateful<Div>,
    state: &WeakEntity<DockState>,
    panel: &SharedString,
    title: &SharedString,
) -> Stateful<Div> {
    let (state, panel, title) = (state.clone(), panel.clone(), title.clone());
    tab.on_drag(Carried, move |_, offset, window, cx| {
        let _ = state.update(cx, |state, cx| {
            state.carry = Some(Carry {
                panel: panel.clone(),
                copy: None,
                over: None,
            });
            cx.notify();
        });
        DragPreview::new(&DragData::new("", "", title.clone()), offset, window, cx)
    })
}

fn fold_icon(side: DockSide) -> Icon {
    match side {
        DockSide::Left => icons::PANEL_LEFT_CLOSE,
        DockSide::Right => icons::PANEL_RIGHT_CLOSE,
        DockSide::Bottom => icons::PANEL_BOTTOM_CLOSE,
    }
}

fn open_icon(side: DockSide) -> Icon {
    match side {
        DockSide::Left => icons::PANEL_LEFT_OPEN,
        DockSide::Right => icons::PANEL_RIGHT_OPEN,
        DockSide::Bottom => icons::PANEL_BOTTOM_OPEN,
    }
}

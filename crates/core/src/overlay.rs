//! The layers that open above the page: popups attached to a trigger, and layers above the full
//! window. [`attach`] and [`over_window`] place and stack them. [`Popover`] adds the open state,
//! the focus and the ways to close. Menus and pickers use it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, DispatchPhase, Element, ElementId, Entity, EntityId, FocusHandle,
    Global, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, KeyDownEvent, LayoutId,
    LongPressEvent, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point,
    SharedString, Size, Subscription, Task, WeakEntity, Window, WindowId, div, point, prelude::*, px, size,
};

use crate::parts::keep_focus;
use crate::within::{Round, is_round, within};
use crate::{DialogState, TextExt, TextRole, row, themed, tokens};

/// The height of a layer above the page, with the numbers of the tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Drawer,
    Dialog,
    Popover,
    Toast,
}

impl Layer {
    fn priority(self) -> usize {
        match self {
            Self::Drawer => 40,
            Self::Dialog => 50,
            Self::Popover => 60,
            Self::Toast => 70,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// The place of a popup beside its trigger.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The side of the trigger. The popup uses the opposite side when there is not sufficient room
    /// here and more room there.
    pub side: Side,
    pub align: Align,
    pub gap: Pixels,
    /// The distance that the popup moves along the side, from its position for `align`.
    pub shift: Pixels,
    /// The minimum distance to the edge of the window.
    pub margin: Pixels,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            side: Side::Bottom,
            align: Align::Start,
            gap: px(4.0),
            shift: px(0.0),
            margin: px(5.0),
        }
    }
}

impl Place {
    pub fn new(side: Side, align: Align) -> Self {
        Self {
            side,
            align,
            ..Self::default()
        }
    }

    pub fn gap(mut self, gap: impl Into<Pixels>) -> Self {
        self.gap = gap.into();
        self
    }

    pub fn shift(mut self, shift: impl Into<Pixels>) -> Self {
        self.shift = shift.into();
        self
    }

    /// Laid over the trigger, `level` down the popup on the trigger's middle, where that fits.
    fn over(
        &self,
        level: Pixels,
        trigger: Bounds<Pixels>,
        popup: Size<Pixels>,
        window: Size<Pixels>,
    ) -> Option<Point<Pixels>> {
        let left = (trigger.left() + self.shift).min(window.width - self.margin - popup.width);
        let top = trigger.center().y - level;
        let fits = top >= self.margin && top + popup.height <= window.height - self.margin;
        fits.then_some(point(left.max(self.margin), top))
    }

    fn resolve(&self, trigger: Bounds<Pixels>, popup: Size<Pixels>, window: Size<Pixels>) -> (Side, Point<Pixels>) {
        let room = |side| match side {
            Side::Top => trigger.top(),
            Side::Bottom => window.height - trigger.bottom(),
            Side::Left => trigger.left(),
            Side::Right => window.width - trigger.right(),
        };
        let other = match self.side {
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        let upright = matches!(self.side, Side::Top | Side::Bottom);
        let need = if upright { popup.height } else { popup.width } + self.gap + self.margin;
        let side = if room(self.side) < need && room(other) > room(self.side) {
            other
        } else {
            self.side
        };
        let along = |start: Pixels, end: Pixels, length: Pixels| match self.align {
            Align::Start => start + self.shift,
            Align::Center => (start + end - length) / 2.0 + self.shift,
            Align::End => end - length - self.shift,
        };
        let origin = match side {
            Side::Top => point(
                along(trigger.left(), trigger.right(), popup.width),
                trigger.top() - self.gap - popup.height,
            ),
            Side::Bottom => point(
                along(trigger.left(), trigger.right(), popup.width),
                trigger.bottom() + self.gap,
            ),
            Side::Left => point(
                trigger.left() - self.gap - popup.width,
                along(trigger.top(), trigger.bottom(), popup.height),
            ),
            Side::Right => point(
                trigger.right() + self.gap,
                along(trigger.top(), trigger.bottom(), popup.height),
            ),
        };
        let inside = |at: Pixels, length: Pixels, room: Pixels| at.min(room - self.margin - length).max(self.margin);
        (
            side,
            point(
                inside(origin.x, popup.width, window.width),
                inside(origin.y, popup.height, window.height),
            ),
        )
    }
}

/// The room for a popup: the box of its trigger, and the window that must contain it.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub trigger: Bounds<Pixels>,
    pub window: Size<Pixels>,
}

impl Room {
    /// The maximum height of a popup, on the side of the trigger with the most room.
    pub fn height(&self, place: &Place) -> Pixels {
        let above = self.trigger.top();
        let below = self.window.height - self.trigger.bottom();
        let side = if place.side == Side::Top {
            above.max(below)
        } else {
            below.max(above)
        };
        side - place.gap - place.margin
    }
}

type Build = Box<dyn FnOnce(&Room, &mut Window, &mut App) -> AnyElement>;

/// Draws `trigger` in its place in the layout, and the popup of [`Attach::popup`] beside it, above
/// the page. It adds no box, so the trigger keeps its place in a flex row.
pub fn attach(trigger: impl IntoElement) -> Attach {
    Attach {
        trigger: trigger.into_any_element(),
        popup: None,
        place: Place::default(),
        layer: Layer::Popover,
        arrow: None,
        hover: None,
        long_press: None,
        tap: None,
        bounds: None,
        level: Rc::default(),
        hangs: false,
    }
}

pub struct Attach {
    trigger: AnyElement,
    popup: Option<Build>,
    place: Place,
    layer: Layer,
    arrow: Option<Hsla>,
    hover: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
    long_press: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    tap: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
    bounds: Option<Rc<Cell<Bounds<Pixels>>>>,
    /// Set as the popup is built: how far down it lies level with its trigger's middle.
    level: Rc<Cell<Option<Pixels>>>,
    hangs: bool,
}

impl Attach {
    /// Sets the popup. `build` runs on each frame, after the box of the trigger is known.
    pub fn popup<E: IntoElement>(mut self, build: impl FnOnce(&Room, &mut Window, &mut App) -> E + 'static) -> Self {
        self.popup = Some(Box::new(|room, window, cx| build(room, window, cx).into_any_element()));
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    pub fn layer(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }

    /// Adds an arrow that points to the trigger, in the background color of the popup.
    pub fn arrow(mut self, ground: Hsla) -> Self {
        self.arrow = Some(ground);
        self
    }

    /// Called when the pointer moves onto the trigger and when it leaves.
    pub fn on_hover(mut self, hover: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.hover = Some(Rc::new(hover));
        self
    }

    /// Told when a finger rests on the trigger, which no hover tells of.
    fn on_long_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.long_press = Some(Rc::new(press));
        self
    }

    /// Told of every tap of a finger: whether it was on the trigger.
    fn on_tap(mut self, tap: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.tap = Some(Rc::new(tap));
        self
    }

    /// Makes the popup use Escape while it is open, as a list does and a tooltip does not. It then
    /// counts for [`hangs_open`].
    pub fn hangs(mut self) -> Self {
        self.hangs = true;
        self
    }

    /// A cell that always has the current box of the trigger.
    pub fn track(mut self, bounds: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

impl Element for Attach {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.trigger.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        trigger: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        self.trigger.prepaint(window, cx);
        if let Some(bounds) = &self.bounds {
            bounds.set(trigger);
        }
        if let Some(build) = self.popup.take() {
            if self.hangs {
                window.use_keyed_state("hangs", cx, Hanging::new);
            }
            let room = Room {
                trigger,
                window: window.viewport_size(),
            };
            let mut popup = scoped(build(&room, window, cx), cx);
            let most = |side: Pixels| AvailableSpace::Definite(side - self.place.margin * 2.0);
            let wanted = popup.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx);
            let fits = wanted.width <= room.window.width - self.place.margin * 2.0;
            let taken = if fits {
                wanted
            } else {
                popup.layout_as_root(size(most(room.window.width), AvailableSpace::MaxContent), window, cx)
            };
            let (side, origin) = self.place.resolve(trigger, taken, room.window);
            let over = self.level.take();
            let over = over.and_then(|level| self.place.over(level, trigger, taken, room.window));
            let origin = over.unwrap_or(origin);
            window.defer_draw(popup, origin, self.layer.priority(), None);
            if let Some(ground) = self.arrow {
                let mut arrow = arrow(side, trigger, Bounds::new(origin, taken), ground).into_any_element();
                arrow.layout_as_root(room.window.map(AvailableSpace::Definite), window, cx);
                window.defer_draw(arrow, point(px(0.0), px(0.0)), self.layer.priority(), None);
            }
        }
        self.hover
            .is_some()
            .then(|| window.insert_hitbox(trigger, HitboxBehavior::Normal))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.trigger.paint(window, cx);
        if let (Some(hover), Some(hitbox)) = (self.hover.take(), hitbox.take()) {
            // out of the window straight from the trigger, with no move after it
            let left = hover.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                if phase.bubble() {
                    left(&false, window, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    hover(&hitbox.is_hovered(window), window, cx);
                }
            });
        }
        if let Some(press) = self.long_press.take() {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase.bubble() && bounds.contains(&event.position) {
                    press(window, cx);
                }
            });
        }
        if let Some(tap) = self.tap.take() {
            // before the trigger, which keeps the press to itself
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && window.last_input_was_touch() {
                    tap(&bounds.contains(&event.position), window, cx);
                }
            });
        }
    }
}

/// A 10 square turned 45 degrees, its center 2 inside the side that faces the trigger.
fn arrow(side: Side, trigger: Bounds<Pixels>, popup: Bounds<Pixels>, ground: Hsla) -> impl IntoElement {
    const REACH: f32 = 7.07;
    let (low, high) = (px(12.0), px(12.0));
    let x = trigger
        .center()
        .x
        .clamp(popup.left() + low, (popup.right() - high).max(popup.left() + low));
    let y = trigger
        .center()
        .y
        .clamp(popup.top() + low, (popup.bottom() - high).max(popup.top() + low));
    let inset = px(2.0);
    let center = match side {
        Side::Top => point(x, popup.bottom() - inset),
        Side::Bottom => point(x, popup.top() + inset),
        Side::Left => point(popup.right() - inset, y),
        Side::Right => point(popup.left() + inset, y),
    };
    gpui::canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let mut path = PathBuilder::fill();
            let corner = |dx: f32, dy: f32| center + point(px(dx * REACH), px(dy * REACH));
            path.move_to(corner(0.0, -1.0));
            path.line_to(corner(1.0, 0.0));
            path.line_to(corner(0.0, 1.0));
            path.line_to(corner(-1.0, 0.0));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, ground);
            }
        },
    )
    .size_0()
}

/// A layer above the full window, such as a dialog with its scrim. `build` gets the size of the
/// window and fills it. The layer uses no room at its place in the tree.
pub fn over_window<E: IntoElement>(
    layer: Layer,
    build: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> E + 'static,
) -> impl IntoElement {
    let layer = layer.priority();
    gpui::canvas(
        move |_, window, cx| {
            let room = window.viewport_size();
            let mut popup = scoped(build(room, window, cx).into_any_element(), cx);
            popup.layout_as_root(room.map(AvailableSpace::Definite), window, cx);
            window.defer_draw(popup, point(px(0.0), px(0.0)), layer, None);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// `child`, laid out where it stands and painted over all of the page, still cut off with what it
/// scrolls in: a message's bar over the day's head that stays at the top.
pub(crate) fn lifted(child: impl IntoElement) -> Lifted {
    Lifted(Some(child.into_any_element()))
}

pub(crate) struct Lifted(Option<AnyElement>);

impl Element for Lifted {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child = self.0.as_mut().expect("it is laid out before it is drawn");
        (child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        if let Some(child) = self.0.take() {
            let (offset, mask) = (window.element_offset(), window.content_mask());
            window.defer_draw(child, offset, 0, Some(mask));
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

/// The focus of a part that fills the window, such as the full screen of a player. The focus goes
/// to the part when it is first drawn. It goes back to its previous place when the part is not
/// drawn anymore.
pub fn held_focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> FocusHandle {
    let id = ElementId::from((id.into(), "held-focus"));
    let state = window.use_keyed_state(id, cx, DialogState::new);
    state.read(cx).focus.clone()
}

/// Keeps Tab inside `el`, from the last control to the first. `id` is the name of `el`, and `focus`
/// is its focus from [`held_focus`].
pub fn focus_inside<I: Into<ElementId>>(
    id: I,
    focus: &FocusHandle,
    el: gpui::Stateful<gpui::Div>,
) -> impl IntoElement + use<I> {
    use gpui_base::FocusTrapElement as _;
    div().child(el.focus_trap(id, focus))
}

/// What hangs open in each window, for as long as it is drawn.
#[derive(Default)]
struct Hangs(Vec<(WindowId, EntityId)>);

impl Global for Hangs {}

struct Hanging;

impl Hanging {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = (window.window_handle().window_id(), cx.entity_id());
        cx.global_mut::<Hangs>().0.push(own);
        cx.on_release(move |_, cx| cx.global_mut::<Hangs>().0.retain(|open| *open != own))
            .detach();
        Self
    }
}

/// Whether a list, a menu, a popover, a sheet or a dialog is open in this window and uses Escape.
/// It is for an app that gets the key before its controls.
pub fn hangs_open(window: &Window, cx: &App) -> bool {
    let own = window.window_handle().window_id();
    cx.global::<Hangs>().0.iter().any(|(at, _)| *at == own) || crate::dialogs_open(window, cx) > 0
}

/// The popovers whose content is being drawn, innermost last: what a popover opened from inside
/// one belongs to.
#[derive(Default)]
struct Open(RefCell<Vec<WeakEntity<PopoverState>>>);

impl Global for Open {}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Open::default());
    cx.set_global(Hangs::default());
    cx.set_global(TipClock::default());
}

/// A popup keeps the theme, the zoom and the popover it was built in, though it is drawn after both; its
/// controls keep their own corners.
fn scoped(popup: AnyElement, cx: &App) -> AnyElement {
    let popup = if is_round(cx) {
        within(Round(false), popup).into_any_element()
    } else {
        popup
    };
    let owner = cx.global::<Open>().0.borrow().last().cloned();
    let popup = match owner {
        Some(owner) => Owned { owner, child: popup }.into_any_element(),
        None => popup,
    };
    let popup = match crate::theme::zoom(cx) {
        Some(zoom) => within(zoom, popup).into_any_element(),
        None => popup,
    };
    match crate::theme::worn(cx) {
        Some(appearance) => themed(appearance, popup).into_any_element(),
        None => popup,
    }
}

struct Owned {
    owner: WeakEntity<PopoverState>,
    child: AnyElement,
}

impl Owned {
    fn within<R>(&mut self, cx: &mut App, f: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        cx.global::<Open>().0.borrow_mut().push(self.owner.clone());
        let out = f(&mut self.child, cx);
        cx.global::<Open>().0.borrow_mut().pop();
        out
    }
}

impl Element for Owned {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.within(cx, |child, cx| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.within(cx, |child, cx| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.within(cx, |child, cx| child.paint(window, cx));
    }
}

type Change = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// Whether a popover is open, and which element had the focus before it.
pub struct PopoverState {
    open: bool,
    focus: FocusHandle,
    before: Option<FocusHandle>,
    trigger: Rc<Cell<Bounds<Pixels>>>,
    popup: Rc<Cell<Bounds<Pixels>>>,
    level: Rc<Cell<Option<Pixels>>>,
    /// Those opened from inside this one: a press in them is not a press outside it.
    inner: Vec<WeakEntity<PopoverState>>,
    /// The focus stays where it is, as in a field whose list opens under it.
    keeps_focus: bool,
    change: Option<Change>,
}

impl PopoverState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            focus: cx.focus_handle(),
            before: None,
            trigger: Rc::default(),
            popup: Rc::default(),
            level: Rc::default(),
            inner: Vec::new(),
            keeps_focus: false,
            change: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The focus of the content, for content without its own control that can take the focus.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The box of the trigger when it was last drawn.
    pub fn trigger(&self) -> Bounds<Pixels> {
        self.trigger.get()
    }

    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set(true, window, cx);
    }

    pub fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set(false, window, cx);
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set(!self.open, window, cx);
    }

    fn set(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        if open {
            self.before = window.focused(cx);
            if !self.keeps_focus {
                window.focus(&self.focus, cx);
            }
        } else {
            let within = self.focus.contains_focused(window, cx);
            match self.before.take() {
                Some(before) if within => window.focus(&before, cx),
                None if within => window.blur(cx),
                _ => {}
            }
            for inner in std::mem::take(&mut self.inner) {
                inner.update(cx, |inner, cx| inner.hide(window, cx)).ok();
            }
        }
        cx.notify();
        if let Some(change) = self.change.clone() {
            window.defer(cx, move |window, cx| change(&open, window, cx));
        }
    }

    fn holds(&self, at: Point<Pixels>, cx: &App) -> bool {
        self.open
            && (self.popup.get().contains(&at)
                || self
                    .inner
                    .iter()
                    .filter_map(|i| i.upgrade())
                    .any(|i| i.read(cx).holds(at, cx)))
    }
}

/// A handle with which the trigger and the content of a popover open and close it.
#[derive(Clone)]
pub struct PopoverHandle(Entity<PopoverState>);

impl PopoverHandle {
    pub fn is_open(&self, cx: &App) -> bool {
        self.0.read(cx).open
    }

    pub fn show(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |state, cx| state.show(window, cx));
    }

    pub fn hide(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |state, cx| state.hide(window, cx));
    }

    pub fn toggle(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |state, cx| state.toggle(window, cx));
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.0.read(cx).focus.clone()
    }

    /// Lays the popup over its trigger where there is room, what stands `down` it level with the
    /// trigger's middle; for its content to say each time it is built.
    pub(crate) fn lay_over(&self, down: Pixels, cx: &App) {
        self.0.read(cx).level.set(Some(down));
    }

    pub fn state(&self) -> &Entity<PopoverState> {
        &self.0
    }

    /// Opens or closes the popover on a press: `Button::on_click(handle.toggles())`.
    pub fn toggles<E>(&self) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let handle = self.clone();
        move |_, window, cx| handle.toggle(window, cx)
    }
}

/// The state of the popover with the name `id`, for a part that must know it before it draws.
pub fn popover_state(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> PopoverHandle {
    let key = ElementId::from((id.into(), "popover"));
    PopoverHandle(window.use_keyed_state(key, cx, |_, cx| PopoverState::new(cx)))
}

type Trigger = Box<dyn FnOnce(&PopoverHandle, &mut Window, &mut App) -> AnyElement>;
type Content = Box<dyn FnOnce(&PopoverHandle, &Room, &mut Window, &mut App) -> AnyElement>;

/// A trigger and the popup that it opens beside itself.
///
/// When it opens, it takes the focus and keeps Tab inside. Escape or a press outside closes it, and
/// the focus goes back. It draws nothing itself: the content has its own surface.
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    place: Place,
    open: Option<bool>,
    default_open: bool,
    keeps_focus: bool,
    trigger: Option<Trigger>,
    content: Option<Content>,
    change: Option<Change>,
    held: Option<PopoverHandle>,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            place: Place::default(),
            open: None,
            default_open: false,
            keeps_focus: false,
            trigger: None,
            content: None,
            change: None,
            held: None,
        }
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// Sets whether the popover is open. A press then does not change it. Use it together with
    /// [`Popover::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Whether the popover is open at the start.
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Lets a handle from [`popover_state`] open and close the popover.
    pub fn held_by(mut self, handle: &PopoverHandle) -> Self {
        self.held = Some(handle.clone());
        self
    }

    /// Does not move the focus when the popover opens, as for a list below a text field.
    pub fn keeps_focus(mut self) -> Self {
        self.keeps_focus = true;
        self
    }

    pub fn trigger<E: IntoElement>(
        mut self,
        trigger: impl FnOnce(&PopoverHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(|handle, window, cx| {
            trigger(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn content<E: IntoElement>(
        mut self,
        content: impl FnOnce(&PopoverHandle, &Room, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(|handle, room, window, cx| {
            content(handle, room, window, cx).into_any_element()
        }));
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let started = window.use_keyed_state((self.id.clone(), "started"), cx, |_, _| false);
        let handle = match self.held {
            Some(held) => held,
            None => popover_state(self.id.clone(), window, cx),
        };
        handle.0.update(cx, |state, _| {
            state.change = self.change;
            state.keeps_focus = self.keeps_focus;
        });
        let first = !started.read(cx);
        if first {
            started.update(cx, |started, _| *started = true);
        }
        let wanted = self.open.or((first && self.default_open).then_some(true));
        if let Some(open) = wanted.filter(|open| *open != handle.is_open(cx)) {
            handle.0.update(cx, |state, cx| {
                // the app already knows: it asked
                let change = state.change.take();
                state.set(open, window, cx);
                state.change = change;
            });
        }
        let trigger = match self.trigger {
            Some(trigger) => trigger(&handle, window, cx),
            None => div().into_any_element(),
        };
        let (tracked, popup, level) = {
            let state = handle.0.read(cx);
            (state.trigger.clone(), state.popup.clone(), state.level.clone())
        };
        let mut attached = attach(trigger).place(self.place).track(tracked);
        attached.level = level;
        attached.hangs = true;
        let (Some(content), true) = (self.content, handle.is_open(cx)) else {
            return attached;
        };
        let outer = cx.global::<Open>().0.borrow().last().and_then(|outer| outer.upgrade());
        if let Some(outer) = outer {
            let own = handle.0.downgrade();
            outer.update(cx, |outer, _| {
                outer.inner.retain(|inner| inner.upgrade().is_some());
                if !outer.inner.contains(&own) {
                    outer.inner.push(own);
                }
            });
        }
        let id = self.id;
        attached.popup(move |room, window, cx| {
            let owner = handle.0.downgrade();
            let focus = handle.focus_handle(cx);
            keep_focus((id.clone(), "kept"), &focus, &focus, window, cx);
            let child = Owned {
                owner,
                child: Building::new(handle.clone(), *room, content).into_any_element(),
            };
            surface(id, handle, focus, popup, child)
        })
    }
}

/// The box a popover's content stands in: it hears Escape and a press outside, and knows its
/// own place.
fn surface(
    id: ElementId,
    handle: PopoverHandle,
    focus: FocusHandle,
    popup: Rc<Cell<Bounds<Pixels>>>,
    child: Owned,
) -> impl IntoElement {
    use gpui_base::FocusTrapElement as _;
    let outside = handle.clone();
    div()
        .occlude()
        .relative()
        .child(
            gpui::canvas(move |bounds, _, _| popup.set(bounds), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(child)
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            let state = outside.0.read(cx);
            if !state.trigger.get().contains(&event.position) && !state.holds(event.position, cx) {
                outside.hide(window, cx);
            }
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                handle.hide(window, cx);
            }
        })
        .focus_trap(ElementId::from((id, "content")), &focus)
}

/// Builds the content inside the popover's own scope, so what it opens belongs to it.
struct Building {
    handle: PopoverHandle,
    room: Room,
    content: Option<Content>,
    child: Option<AnyElement>,
}

impl Building {
    fn new(handle: PopoverHandle, room: Room, content: Content) -> Self {
        Self {
            handle,
            room,
            content: Some(content),
            child: None,
        }
    }
}

impl Element for Building {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        if let Some(content) = self.content.take() {
            self.child = Some(content(&self.handle, &self.room, window, cx));
        }
        (self.child.as_mut().expect("built above").request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = &mut self.child {
            child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = &mut self.child {
            child.paint(window, cx);
        }
    }
}

/// When the last tooltip went: its neighbor then shows at once.
#[derive(Default)]
struct TipClock(Option<Instant>);

impl Global for TipClock {}

const TIP_DELAY: Duration = Duration::from_millis(500);
const TIP_NEIGHBOR: Duration = Duration::from_millis(400);
/// How long a finger's stands, which no pointer leaves.
const TIP_HELD: Duration = Duration::from_secs(4);

#[derive(Default)]
struct TipState {
    over: bool,
    shown: bool,
    /// Shown by a finger, whose lift is not a pointer that leaves.
    held: bool,
    waiting: Option<Task<()>>,
    /// Escape hid it: it stays away until the pointer or the focus comes anew.
    hushed: bool,
    escape: Option<Subscription>,
}

impl TipState {
    fn hover(&mut self, over: bool, delay: Duration, cx: &mut Context<Self>) {
        if self.over == over || self.held {
            return;
        }
        self.over = over;
        self.hushed = false;
        let now = cx.background_executor().now();
        if !over {
            self.waiting = None;
            if self.shown {
                self.shown = false;
                cx.global_mut::<TipClock>().0 = Some(now);
                cx.notify();
            }
            return;
        }
        if cx
            .global::<TipClock>()
            .0
            .is_some_and(|gone| now.duration_since(gone) < TIP_NEIGHBOR)
        {
            self.shown = true;
            cx.notify();
            return;
        }
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                this.shown = this.over;
                cx.notify();
            })
            .ok();
        }));
    }

    /// A tap on the trigger shows it for a while, the next one hides it wherever it is.
    fn tapped(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && !self.held {
            self.hold(cx);
        } else if self.held {
            self.held = false;
            self.shown = false;
            self.waiting = None;
            cx.notify();
        }
    }

    /// Shows it for as long as a finger's stands.
    fn hold(&mut self, cx: &mut Context<Self>) {
        self.held = true;
        self.shown = true;
        self.hushed = false;
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TIP_HELD).await;
            this.update(cx, |this, cx| {
                this.held = false;
                this.shown = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Hears Escape while it is `shown`. The key goes on: a dialog around it closes by it too.
    fn listen(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.escape.is_some() == shown {
            return;
        }
        let this = cx.weak_entity();
        self.escape = shown.then(|| {
            cx.intercept_keystrokes(move |event, _, cx| {
                if event.keystroke.key == "escape" {
                    this.update(cx, |this, cx| {
                        this.hushed = true;
                        cx.notify();
                    })
                    .ok();
                }
            })
        });
    }
}

/// The tooltip of the library: a short line about a control.
///
/// It shows after the pointer rests on the control for half a second, immediately on keyboard
/// focus, or while a finger rests on the control. Escape hides it.
#[derive(Clone)]
pub struct Tooltip {
    text: SharedString,
    draws: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>>,
    keys: Option<SharedString>,
    place: Place,
    delay: Duration,
    tap: bool,
    open: bool,
}

impl Tooltip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            draws: None,
            keys: None,
            place: Place::new(Side::Top, Align::Center).gap(px(6.0)),
            delay: TIP_DELAY,
            tap: false,
            open: false,
        }
    }

    /// Draws more than a line, in the text color of the tooltip. The text of the tooltip then does
    /// not show.
    pub fn drawn<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.draws = Some(Rc::new(move |window, cx| draw(window, cx).into_any_element()));
        self
    }

    /// The key with the same function, as a key cap after the text.
    pub fn keys(mut self, keys: impl Into<Option<SharedString>>) -> Self {
        self.keys = keys.into();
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

    /// The distance to the trigger. The default is 6.
    pub fn gap(mut self, gap: impl Into<Pixels>) -> Self {
        self.place = self.place.gap(gap);
        self
    }

    /// Puts the tooltip beside an icon in a narrow column, on the side of the page.
    pub fn beside(mut self) -> Self {
        self.place = Place::new(Side::Right, Align::Center).gap(px(8.0));
        self
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Also shows the tooltip on a tap on the trigger. Use it for a trigger where a tap does
    /// nothing else, such as a disabled button that gives its reason. The tooltip stays for four
    /// seconds or until the next tap.
    pub fn tap(mut self) -> Self {
        self.tap = true;
        self
    }

    /// Shows the tooltip at all times, with no effect from the pointer.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Puts the tooltip on a trigger. `id` is the name of the pair here. `focused` is whether the
    /// trigger has keyboard focus ([`crate::Focus::visible`]).
    pub fn on(
        self,
        id: impl Into<ElementId>,
        focused: bool,
        trigger: impl IntoElement,
        window: &mut Window,
        cx: &mut App,
    ) -> Attach {
        let state = window.use_keyed_state(ElementId::from((id.into(), "tip")), cx, |_, _| TipState::default());
        let shown = state.update(cx, |state, cx| {
            if !focused && !state.shown {
                state.hushed = false;
            }
            let shown = (focused || state.shown) && !state.hushed;
            state.listen(shown, cx);
            shown
        }) || self.open;
        let (held, tapped) = (state.clone(), state.clone());
        let ground = tokens(window, cx).color("foreground");
        let place = self.place;
        let delay = self.delay;
        let attached = attach(trigger).place(place).on_hover(move |over, _, cx| {
            state.update(cx, |state, cx| state.hover(*over, delay, cx));
        });
        let attached = attached.on_long_press(move |_, cx| held.update(cx, |state, cx| state.hold(cx)));
        let attached = if self.tap {
            attached.on_tap(move |on, _, cx| tapped.update(cx, |state, cx| state.tapped(*on, cx)))
        } else {
            attached
        };
        if !shown {
            return attached;
        }
        attached.arrow(ground).popup(move |_, window, cx| self.draw(window, cx))
    }

    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let wash = if t.dark { 0.1 } else { 0.2 };
        let content = match &self.draws {
            Some(draw) => draw(window, cx),
            None => self.text.into_any_element(),
        };
        row()
            .max_w(px(320.0))
            .gap(px(6.0))
            .px(px(12.0))
            .when(self.keys.is_some(), |tip| tip.pr(px(6.0)))
            .py(px(6.0))
            .rounded(t.length("radius-md"))
            .bg(t.color("foreground"))
            .text_color(t.color("background"))
            .text_role(&t, TextRole::Help)
            .child(div().min_w_0().child(content))
            .children(self.keys.map(|keys| {
                row()
                    .flex_none()
                    .justify_center()
                    .h(px(20.0))
                    .min_w(px(20.0))
                    .px(px(4.0))
                    .rounded(t.length("radius-sm"))
                    .bg(t.color_at("background", wash))
                    .text_role(&t, TextRole::Badge)
                    .child(keys)
            }))
    }
}

/// Fades in a layer that opened, if motion is permitted.
pub fn fade_in<I: Into<ElementId>>(id: I, t: &crate::Tokens, child: gpui::Div) -> impl IntoElement + use<I> {
    use gpui::AnimationExt as _;
    child.with_animation(id, gpui::Animation::new(t.duration("motion-fast")), |child, share| {
        child.opacity(share)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn a_popup_moves_to_the_side_with_room() {
        let window = size(px(400.0), px(300.0));
        let place = Place::default();
        let popup = size(px(120.0), px(100.0));
        let (side, at) = place.resolve(bounds(20.0, 20.0, 80.0, 32.0), popup, window);
        assert_eq!((side, at), (Side::Bottom, point(px(20.0), px(56.0))));
        let (side, at) = place.resolve(bounds(20.0, 250.0, 80.0, 32.0), popup, window);
        assert_eq!((side, at), (Side::Top, point(px(20.0), px(146.0))));
        let (_, at) = place.resolve(bounds(350.0, 20.0, 40.0, 32.0), popup, window);
        assert_eq!(at.x, px(275.0));
    }
}

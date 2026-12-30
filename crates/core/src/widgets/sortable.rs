//! Items that the user puts in order with a drag or with the arrow keys. During a drag, the other items move to show
//! the new place. The rows of a repeated group and the cards of a sortable grid use this.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, FocusHandle, KeyDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Render, ScrollHandle, SharedString, Size, Stateful, Subscription, Window, canvas, div, point, prelude::*,
    px, size,
};

use super::surface::Glide;
use crate::parts::home_focus;
use crate::within::around;
use crate::{DragData, DragPreview, IconButton, focus, icons, phrase, spoken, tokens};

/// The move of an item from one place of its list to another: its key, its old place and its new place. The new place
/// is counted after the item leaves the old one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub id: SharedString,
    pub from: usize,
    pub to: usize,
}

pub(crate) type Moves = Rc<dyn Fn(&Moved, &mut Window, &mut App)>;

#[derive(Default)]
struct Order {
    /// The things in the order they were last given, and where they and their area were then drawn.
    keys: Vec<SharedString>,
    boxes: Vec<Bounds<Pixels>>,
    area: Bounds<Pixels>,
    /// The thing the pointer carries: where it was, and where it would land.
    carried: Option<Carried>,
    /// The thing picked up by a key, and the place it was picked up from.
    held: Option<Held>,
    /// The thing whose grip has the focus.
    focused: Option<SharedString>,
    said: SharedString,
    glide: Glide,
    /// The things on their way to the places they were moved aside to: from how far off.
    aside: HashMap<SharedString, Point<Pixels>>,
    since: Option<Instant>,
}

struct Held {
    key: SharedString,
    from: usize,
    /// It is put down where it stands when the focus leaves it.
    _left: Subscription,
}

struct Carried {
    key: SharedString,
    /// The pointer when it was picked up, from the thing's corner, and how large the thing was.
    grab: Point<Pixels>,
    size: Size<Pixels>,
    to: usize,
}

/// The order of the items of an area for one frame. Make a new one in each render. Draw the items in the order of
/// [`Sorting::order`], each in [`Sorting::item`], in one [`Sorting::area`].
#[derive(Clone)]
pub struct Sorting {
    id: ElementId,
    state: Entity<Order>,
    items: Rc<[(SharedString, SharedString)]>,
    /// The things are not those last drawn: they are measured anew, even while one is carried.
    fresh: bool,
    /// How far each thing still is from its place.
    off: Rc<[Point<Pixels>]>,
    moves: Option<Moves>,
    grid: bool,
    kind: Option<SharedString>,
    heights: Option<Rc<[Pixels]>>,
    /// The area's own focus, for when a thing that has it leaves the list.
    home: FocusHandle,
}

/// Where the thing at `from` lands when it is carried to `at`: past every thing whose middle its
/// leading edge has crossed, or in a grid at the place it is nearest.
fn landing(boxes: &[Bounds<Pixels>], from: usize, at: Bounds<Pixels>, grid: bool) -> usize {
    if grid {
        let away = |each: &Bounds<Pixels>| (each.center() - at.center()).magnitude();
        let near = (0..boxes.len()).min_by(|a, b| away(&boxes[*a]).total_cmp(&away(&boxes[*b])));
        return near.unwrap_or(from);
    }
    let before = boxes[..from].iter().filter(|each| at.top() < each.center().y).count();
    let after = boxes[from + 1..]
        .iter()
        .filter(|each| at.bottom() > each.center().y)
        .count();
    from - before + after
}

/// Where each thing stands when the one at `from` is carried to `to`, by its place in `boxes`, the
/// places as they are at rest.
fn slots(boxes: &[Bounds<Pixels>], from: usize, to: usize, grid: bool) -> Vec<Point<Pixels>> {
    let mut order: Vec<_> = (0..boxes.len()).collect();
    order.remove(from);
    order.insert(to, from);
    let mut slots = vec![Point::default(); boxes.len()];
    let mut top = boxes.first().map_or(px(0.0), Bounds::top);
    for (place, at) in order.into_iter().enumerate() {
        slots[at] = boxes[place].origin;
        if !grid {
            // rows of any height, the room between two places staying as it is
            slots[at].y = top;
            let after = boxes
                .get(place + 1)
                .map_or(px(0.0), |next| next.top() - boxes[place].bottom());
            top += boxes[at].size.height + after;
        }
    }
    slots
}

/// How far of its way a thing has left once `share` of the time is gone.
fn left(share: f32) -> f32 {
    (1.0 - share.clamp(0.0, 1.0)).powi(3)
}

/// The step an arrow key moves a thing by.
fn step(key: &str, grid: bool) -> isize {
    match key {
        "up" => -1,
        "down" => 1,
        "left" if grid => -1,
        "right" if grid => 1,
        _ => 0,
    }
}

impl Sorting {
    /// The items, by their names and their keys. A key stays with its item when the item moves.
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = (SharedString, SharedString)>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let id = id.into();
        let items: Rc<[_]> = items.into_iter().collect();
        let state = window.use_keyed_state((id.clone(), "order"), cx, |_, _| Order::default());
        let keys = items.iter().map(|(key, _)| key);
        let fresh = !state.read(cx).keys.iter().eq(keys.clone());
        if fresh {
            let keys: Vec<_> = keys.cloned().collect();
            // what is carried goes back to its own place for the frame that measures the others
            state.update(cx, |order, _| {
                if let Some(carried) = &mut order.carried {
                    carried.to = keys.iter().position(|key| *key == carried.key).unwrap_or(0);
                }
                order.boxes = vec![Bounds::default(); keys.len()];
                order.keys = keys;
            });
        }
        let whole = tokens(window, cx).duration("motion-base");
        let gone = cx.background_executor().now();
        let gone = state.read(cx).since.map(|since| gone.saturating_duration_since(since));
        let still = gone.is_none_or(|gone| gone >= whole);
        let rest = gone.map_or(0.0, |gone| left(gone.as_secs_f32() / whole.as_secs_f32()));
        if still {
            state.update(cx, |order, _| (order.since, order.aside) = (None, HashMap::new()));
        } else {
            window.request_animation_frame();
        }
        let aside = &state.read(cx).aside;
        let off = items
            .iter()
            .map(|(key, _)| aside.get(key).map_or(Point::default(), |off| *off * rest));
        let off = off.collect();
        Self {
            state,
            off,
            home: home_focus(id.clone(), window, cx),
            id,
            items,
            fresh,
            moves: None,
            grid: false,
            kind: None,
            heights: None,
        }
    }

    pub fn on_move(mut self, moves: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }

    /// The items are in rows of more than one, not one below the other.
    pub fn grid(mut self) -> Self {
        self.grid = true;
        self
    }

    /// The kind of the items for a place outside that accepts them with `on_drop::<DragData>`.
    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// The height of each item, for a column that draws only the rows in view. The places of the items then come from
    /// these heights, and not from the items drawn. Draw the items of [`Sorting::kept`] also when they are out of view.
    pub fn heights(mut self, heights: impl IntoIterator<Item = Pixels>) -> Self {
        self.heights = Some(heights.into_iter().collect());
        self
    }

    /// The items that must stay drawn: the one that the user moves, and the one whose grip has the focus.
    pub fn kept(&self, cx: &App) -> Vec<usize> {
        let order = self.state.read(cx);
        let held = order.held.as_ref().map(|held| &held.key);
        let carried = order.carried.as_ref().map(|carried| &carried.key);
        let keys = [held, carried, order.focused.as_ref()].into_iter().flatten();
        keys.filter_map(|key| self.place(key)).collect()
    }

    fn place(&self, key: &SharedString) -> Option<usize> {
        self.items.iter().position(|(each, _)| each == key)
    }

    /// The thing at a place as an element's id, apart from those of other lists beside this one.
    pub(crate) fn key(&self, at: usize) -> ElementId {
        (self.id.clone(), self.items[at].0.clone()).into()
    }

    /// From where to where the pointer carries a thing.
    fn carried(&self, cx: &App) -> Option<(usize, usize)> {
        let carried = self.state.read(cx).carried.as_ref().filter(|_| cx.has_active_drag())?;
        Some((self.place(&carried.key)?, carried.to.min(self.items.len() - 1)))
    }

    /// The places in the order to draw them.
    pub fn order(&self, cx: &App) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.items.len()).collect();
        if let Some((from, to)) = self.carried(cx) {
            order.remove(from);
            order.insert(to, from);
        }
        order
    }

    /// Whether the user moves the item at a place now. The item is faint at its new place.
    pub fn moving(&self, at: usize, cx: &App) -> bool {
        let held = self.state.read(cx).held.as_ref();
        self.carried(cx).is_some_and(|(from, _)| from == at) || held.is_some_and(|held| held.key == self.items[at].0)
    }

    /// Marks the place where the item is drawn, for the next drag.
    pub fn item(&self, at: usize, el: Div) -> Div {
        let (state, fresh, off) = (self.state.clone(), self.fresh, self.off[at]);
        el.relative().left(off.x).top(off.y).child(
            canvas(
                move |bounds, _, cx| {
                    if fresh || !cx.has_active_drag() {
                        state.update(cx, |order, _| {
                            if let Some(seen) = order.boxes.get_mut(at) {
                                *seen = bounds - off;
                            }
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    /// The container of the items. It gets the drag above them and its release.
    pub fn area(&self, el: Div, cx: &App) -> Stateful<Div> {
        let said = self.state.read(cx).said.clone();
        let (state, sorting, fresh) = (self.state.clone(), self.clone(), self.fresh);
        let heights = self.heights.clone();
        let areas = around::<ScrollHandle>(cx);
        let ruler = canvas(
            move |bounds, _, cx| {
                if fresh || !cx.has_active_drag() {
                    state.update(cx, |order, _| {
                        order.area = bounds;
                        let mut top = bounds.top();
                        for (each, height) in order.boxes.iter_mut().zip(heights.iter().flat_map(|all| all.iter())) {
                            *each = Bounds::new(point(bounds.left(), top), size(bounds.size.width, *height));
                            top += *height;
                        }
                    });
                }
            },
            move |bounds, _, window, cx| {
                sorting.glide(&areas, bounds, window, cx);
                let over = sorting.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture() {
                        over.carry(event.position, bounds, window, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() {
                        sorting.carry(event.position, bounds, window, cx);
                        sorting.put_down(window, cx);
                    }
                });
            },
        );
        el.id((self.id.clone(), "area"))
            .track_focus(&self.home)
            .relative()
            .child(ruler.absolute().inset_0())
            .child(spoken("said", said))
    }

    /// While a thing is carried near an edge of an area around, scrolls that way.
    fn glide(&self, areas: &[ScrollHandle], area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        if self.carried(cx).is_none() {
            return;
        }
        let at = window.mouse_position();
        let mut glide = self.state.update(cx, |order, _| std::mem::take(&mut order.glide));
        let moved = glide.step(areas, at, window, cx);
        self.state.update(cx, |order, _| order.glide = glide);
        if moved {
            let sorting = self.clone();
            window.defer(cx, move |window, cx| sorting.carry(at, area, window, cx));
        }
    }

    fn carry(&self, pointer: Point<Pixels>, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let key = self.state.read(cx).carried.as_ref().map(|carried| carried.key.clone());
        let Some(key) = key.filter(|_| cx.has_active_drag()) else {
            return;
        };
        let Some(from) = self.place(&key) else {
            // it left the list on its way
            self.state.update(cx, |order, _| order.carried = None);
            cx.stop_active_drag(window);
            return;
        };
        // a thing another place may take goes back to its own while it is out of the area
        let out = self.kind.is_some() && !area.contains(&pointer);
        self.state.update(cx, |order, cx| {
            let Some(carried) = &mut order.carried else { return };
            let corner = order.area.origin + (pointer - area.origin) - carried.grab;
            let to = match out {
                true => from,
                false => landing(&order.boxes, from, Bounds::new(corner, carried.size), self.grid),
            };
            if carried.to != to {
                let was = std::mem::replace(&mut carried.to, to);
                if !cx.reduce_motion() {
                    let boxes = &order.boxes;
                    let places = slots(boxes, from, was, self.grid).into_iter();
                    let places = places.zip(slots(boxes, from, to, self.grid));
                    let ways = places.zip(self.items.iter()).zip(self.off.iter());
                    order.aside = ways
                        .map(|(((was, now), (key, _)), off)| (key.clone(), was + *off - now))
                        .collect();
                    order.since = Some(cx.background_executor().now());
                }
                cx.notify();
            }
        });
    }

    fn put_down(&self, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).carried.is_none() {
            return;
        }
        let carried = self.carried(cx);
        self.state.update(cx, |order, _| order.carried = None);
        if let Some((from, to)) = carried.filter(|(from, to)| from != to) {
            self.tell(from, to, window, cx);
        }
    }

    fn tell(&self, from: usize, to: usize, window: &mut Window, cx: &mut App) {
        if let Some(moves) = &self.moves {
            let id = self.items[from].0.clone();
            moves(&Moved { id, from, to }, window, cx);
        }
    }

    fn say(&self, words: &str, at: usize, to: usize, cx: &mut App) {
        let args = [
            ("item", (&self.items[at].1).into()),
            ("place", (to + 1).into()),
            ("count", self.items.len().into()),
        ];
        let said = phrase(cx, words, &args);
        self.state.update(cx, |order, cx| {
            order.said = said;
            cx.notify();
        });
    }

    /// Moves a thing by a key, saying so.
    fn go(&self, from: usize, to: usize, window: &mut Window, cx: &mut App) {
        self.say("sortable.moved", from, to, cx);
        self.tell(from, to, window, cx);
    }

    /// Picks the thing at a place up by a key, or puts it down.
    fn hold(&self, at: usize, focus: &FocusHandle, window: &mut Window, cx: &mut App) {
        let key = self.items[at].0.clone();
        let held = self.state.read(cx).held.as_ref().is_some_and(|held| held.key == key);
        let words = if held { "dragDrop.placed" } else { "dragDrop.pickedUp" };
        self.say(words, at, at, cx);
        self.state.update(cx, |order, cx| {
            order.held = (!held).then(|| {
                let state = cx.weak_entity();
                let left = window.on_focus_out(focus, cx, move |_, _, cx| {
                    state
                        .update(cx, |order, cx| {
                            order.held = None;
                            cx.notify();
                        })
                        .ok();
                });
                Held {
                    key,
                    from: at,
                    _left: left,
                }
            });
            cx.notify();
        });
    }

    /// Makes `el` the handle that drags the item at a place. `el` must have or contain the element that takes `focus`.
    /// While it has the focus, these keys work:
    ///
    /// - An arrow moves the item one place.
    /// - Space or Enter picks the item up and puts it down.
    /// - Escape puts the item back.
    pub fn handle(&self, at: usize, el: Stateful<Div>, focus: &FocusHandle) -> Stateful<Div> {
        self.handle_as(at, el, focus, |data, _, offset, window, cx| {
            DragPreview::new(data, offset, window, cx)
        })
    }

    /// [`Sorting::handle`] with a copy of its own under the pointer, made from what is dragged,
    /// where the thing stands, and where the pointer took what it is held by.
    pub(crate) fn handle_as<W: Render>(
        &self,
        at: usize,
        el: Stateful<Div>,
        focus: &FocusHandle,
        copy: impl Fn(&DragData, Bounds<Pixels>, Point<Pixels>, &mut Window, &mut App) -> Entity<W> + 'static,
    ) -> Stateful<Div> {
        let (key, label) = self.items[at].clone();
        let mut data = DragData::new(self.kind.clone().unwrap_or("sorted".into()), key.clone(), label);
        data.from = Some(self.id.clone());
        let (state, sorting, focus) = (self.state.clone(), self.clone(), focus.clone());
        el.cursor_grab()
            .on_drag(data, move |data, offset, window, cx| {
                let stands = state.update(cx, |order, _| {
                    let stands = order.boxes.get(at).copied().unwrap_or_default();
                    order.held = None;
                    order.carried = Some(Carried {
                        key: key.clone(),
                        grab: window.mouse_position() - stands.origin,
                        size: stands.size,
                        to: at,
                    });
                    stands
                });
                copy(data, stands, offset, window, cx)
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if stroke.modifiers.modified() || !focus.is_focused(window) {
                    return;
                }
                match (stroke.key.as_str(), step(&stroke.key, sorting.grid)) {
                    // a key kept down does not pick up and put down in turn
                    ("space" | "enter", _) if event.is_held => {}
                    ("space" | "enter", _) => sorting.hold(at, &focus, window, cx),
                    ("escape", _) => {
                        let dragged = cx.stop_active_drag(window);
                        let held = sorting.state.update(cx, |order, _| {
                            order.carried = None;
                            order.held.take()
                        });
                        if held.is_none() && !dragged {
                            return;
                        }
                        sorting.say("dragDrop.cancelled", at, at, cx);
                        if let Some(held) = held.filter(|held| held.from != at) {
                            sorting.tell(at, held.from.min(sorting.items.len() - 1), window, cx);
                        }
                    }
                    (_, 0) => return,
                    (_, by) => {
                        if let Some(to) = at.checked_add_signed(by).filter(|to| *to < sorting.items.len()) {
                            sorting.go(at, to, window, cx);
                        }
                    }
                }
                cx.stop_propagation();
            })
    }

    /// The button that drags an item, for an item with controls of its own.
    pub fn grip(&self, at: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        let (key, label) = (self.key(at), &self.items[at].1);
        let focus = focus((key.clone(), "grip"), window, cx).handle;
        let own = &self.items[at].0;
        let marked = self.state.read(cx).focused.as_ref() == Some(own);
        if focus.is_focused(window) != marked {
            self.state
                .update(cx, |order, _| order.focused = (!marked).then(|| own.clone()));
        }
        let name = phrase(cx, "sortable.move", &[("item", label.into())]);
        let button = IconButton::new((key.clone(), "grip"), icons::GRIP_VERTICAL, name)
            .focus(focus.clone())
            .grabs();
        let el = div().id((key, "dragged"));
        self.handle(at, el, &focus).child(button).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(all: &[(f32, f32, f32, f32)]) -> Vec<Bounds<Pixels>> {
        all.iter()
            .map(|(x, y, w, h)| Bounds::new(point(px(*x), px(*y)), size(px(*w), px(*h))))
            .collect()
    }

    fn carried(boxes: &[Bounds<Pixels>], from: usize, x: f32, y: f32, grid: bool) -> usize {
        let mut at = boxes[from];
        at.origin += point(px(x), px(y));
        landing(boxes, from, at, grid)
    }

    #[test]
    fn a_row_lands_past_those_whose_middle_its_edge_has_crossed() {
        // a tall row between short ones
        let rows = boxes(&[
            (0.0, 0.0, 100.0, 40.0),
            (0.0, 50.0, 100.0, 200.0),
            (0.0, 260.0, 100.0, 40.0),
        ]);
        assert_eq!(carried(&rows, 0, 0.0, 100.0, false), 0);
        assert_eq!(carried(&rows, 0, 0.0, 111.0, false), 1);
        assert_eq!(carried(&rows, 0, 0.0, 300.0, false), 2);
        assert_eq!(carried(&rows, 1, 0.0, -29.0, false), 1);
        assert_eq!(carried(&rows, 1, 0.0, -31.0, false), 0);
        assert_eq!(carried(&rows, 2, 0.0, -500.0, false), 0);
    }

    #[test]
    fn the_others_stand_aside_by_the_height_of_what_is_carried() {
        let rows = boxes(&[
            (0.0, 0.0, 100.0, 40.0),
            (0.0, 50.0, 100.0, 200.0),
            (0.0, 260.0, 100.0, 40.0),
        ]);
        let tops = |from, to| {
            slots(&rows, from, to, false)
                .iter()
                .map(|at| at.y.into())
                .collect::<Vec<f32>>()
        };
        assert_eq!(tops(0, 0), [0.0, 50.0, 260.0]);
        assert_eq!(tops(0, 1), [210.0, 0.0, 260.0]);
        assert_eq!(tops(2, 0), [50.0, 100.0, 0.0]);
        let cards = boxes(&[
            (0.0, 0.0, 90.0, 40.0),
            (100.0, 0.0, 90.0, 40.0),
            (0.0, 50.0, 90.0, 40.0),
        ]);
        assert_eq!(slots(&cards, 0, 2, true)[1], point(px(0.0), px(0.0)));
        assert_eq!(slots(&cards, 0, 2, true)[2], point(px(100.0), px(0.0)));
    }

    #[test]
    fn a_card_lands_at_the_place_it_is_nearest() {
        let cards = boxes(&[
            (0.0, 0.0, 100.0, 80.0),
            (110.0, 0.0, 100.0, 80.0),
            (0.0, 90.0, 100.0, 80.0),
            (110.0, 90.0, 100.0, 80.0),
        ]);
        assert_eq!(carried(&cards, 0, 20.0, 10.0, true), 0);
        assert_eq!(carried(&cards, 0, 70.0, 0.0, true), 1);
        assert_eq!(carried(&cards, 0, 80.0, 70.0, true), 3);
        assert_eq!(carried(&cards, 3, -90.0, 20.0, true), 2);
    }
}

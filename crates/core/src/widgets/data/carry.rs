//! Moves a thing from the keyboard, as sokkel-ui's `DragDrop` does. A grip lifts the thing with Space or Enter. The
//! arrows move it to the nearest place in that direction that accepts it. Space or Enter drops it there, and Escape
//! puts it back.
//!
//! gpui drags only with the pointer, so this code moves a pointer of its own. A part that gets a drag through
//! `on_drag_move` and `on_drop` thus gets this one too. The places must be known before the move, and each place gives
//! its position with a [`drop_place`].

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, FocusHandle, Global, Hsla, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, SharedString, Subscription, Window, WindowId, canvas,
    div, point, prelude::*, px,
};

use super::{DragData, DragPreview, gives_file};
use crate::{ControlSize, IconButton, focus, icons, phrase, spoken};

/// A place on the page and its name.
type Named = (Bounds<Pixels>, SharedString);

/// The thing carried by the keys. There is one keyboard, so one of them.
struct Carry {
    window: WindowId,
    /// The grip it was picked up by.
    grip: ElementId,
    data: DragData,
    /// Its middle, where the pointer of its own is, and how large the grip is.
    at: Point<Pixels>,
    size: gpui::Size<Pixels>,
    /// Where the reader's pointer was.
    back: Point<Pixels>,
    /// The places that take it, while they are asked for.
    places: Option<Vec<Named>>,
}

struct Carried(Option<Carry>);

impl Global for Carried {}

fn carry<'a>(window: &Window, cx: &'a App) -> Option<&'a Carry> {
    let carry = cx.try_global::<Carried>()?.0.as_ref()?;
    (carry.window == window.window_handle().window_id() && cx.has_active_drag()).then_some(carry)
}

/// Marks its parent box as a drop place for a thing that the user moves from the keyboard. A screen reader reads `name`
/// when the thing comes to the place. `takes` tells whether the place accepts the thing. The box must be `relative()`,
/// and gets the drop through `on_drop::<DragData>`.
pub fn drop_place(name: impl Into<SharedString>, takes: impl Fn(&DragData) -> bool + 'static) -> impl IntoElement {
    let name = name.into();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let taken = carry(window, cx).is_some_and(|carry| takes(&carry.data));
            let seen = bounds.intersect(&window.content_mask().bounds);
            if !taken || seen.is_empty() {
                return;
            }
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                if phase.capture()
                    && let Some(carry) = &mut cx.global_mut::<Carried>().0
                    && let Some(places) = &mut carry.places
                {
                    places.push((seen, name.clone()));
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn way(key: &str) -> Option<Point<f32>> {
    match key {
        "down" => Some(point(0.0, 1.0)),
        "up" => Some(point(0.0, -1.0)),
        "right" => Some(point(1.0, 0.0)),
        "left" => Some(point(-1.0, 0.0)),
        _ => None,
    }
}

/// How much a step across the arrow's way counts against one along it.
const ACROSS: f32 = 2.0;

/// Where the middle of a thing at `from` goes on an arrow: a pixel past the middle of the nearest
/// place ahead, so a row carried down stands after the row it reaches and one carried up before it,
/// or a pixel above that middle going sideways. Up and down keep to the places in line with the
/// thing; left and right take the nearest anywhere that way where none is in line. A place around
/// the one the thing is over, such as its list, is where it is rather than a step.
fn carried_to(way: Point<f32>, from: Bounds<Pixels>, places: &[Bounds<Pixels>]) -> Option<Point<Pixels>> {
    let middle = from.center();
    let size = |place: &Bounds<Pixels>| f32::from(place.size.width) * f32::from(place.size.height);
    let here = places
        .iter()
        .filter(|place| place.contains(&middle))
        .min_by(|a, b| size(a).total_cmp(&size(b)));
    let in_line = |place: &Bounds<Pixels>| {
        if way.x == 0.0 {
            from.left() < place.right() && place.left() < from.right()
        } else {
            from.top() < place.bottom() && place.top() < from.bottom()
        }
    };
    let nearest = |lined: bool| {
        places
            .iter()
            .filter(|place| here == Some(*place) || !place.contains(&middle))
            .filter(|place| !lined || in_line(place))
            .filter_map(|place| {
                let by = place.center() - middle;
                let (x, y) = (f32::from(by.x), f32::from(by.y));
                let along = x * way.x + y * way.y;
                let across = (x * way.y).abs() + (y * way.x).abs();
                (along > 0.5).then_some((along + ACROSS * across, place))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, place)| place.center())
    };
    let sideways = way.x != 0.0;
    let to = nearest(true).or_else(|| nearest(false).filter(|_| sideways))?;
    Some(to + point(px(way.x), px(if sideways { -1.0 } else { way.y })))
}

/// What the keys do with the thing they carry.
#[derive(Clone, Copy)]
enum Act {
    Go(Point<f32>),
    LetGo,
    PutBack,
}

fn point_at(at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseMove(moved), cx);
}

/// Picks `data` up where `grip` stands, by a press and a drag of the pointer there.
fn pick_up(id: ElementId, data: DragData, grip: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let at = grip.center();
    cx.set_global(Carried(Some(Carry {
        window: window.window_handle().window_id(),
        grip: id,
        data,
        at,
        size: grip.size,
        back: window.mouse_position(),
        places: None,
    })));
    let press = MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseDown(press), cx);
    // as far as gpui wants a drag to go before it is one
    point_at(at + point(px(3.0), px(0.0)), window, cx);
    point_at(at, window, cx);
}

/// The places that take what is carried, and the one it is over: the smallest there.
fn places(at: Point<Pixels>, window: &mut Window, cx: &mut App) -> Vec<Named> {
    if let Some(carry) = &mut cx.global_mut::<Carried>().0 {
        carry.places = Some(Vec::new());
    }
    // the reader's pointer may have strayed over the window since
    point_at(at, window, cx);
    let carry = cx.global_mut::<Carried>().0.as_mut();
    carry.and_then(|carry| carry.places.take()).unwrap_or_default()
}

fn over(places: &[Named], at: Point<Pixels>) -> Option<SharedString> {
    let size = |(place, _): &&Named| f32::from(place.size.width) * f32::from(place.size.height);
    let under = places.iter().filter(|(place, _)| place.contains(&at));
    let least = under.min_by(|a, b| size(a).total_cmp(&size(b)));
    least.map(|(_, name)| name.clone())
}

/// Does `act` with what is carried, and answers what to say of it.
fn steer(act: Act, window: &mut Window, cx: &mut App) -> Option<SharedString> {
    let (at, size, back) = carry(window, cx).map(|carry| (carry.at, carry.size, carry.back))?;
    let item = carry(window, cx)?.data.label.clone();
    let say = |words: &str, target: Option<SharedString>, cx: &App| {
        let mut args = vec![("item", (&item).into())];
        args.extend(target.as_ref().map(|target| ("target", target.into())));
        phrase(cx, words, &args)
    };
    match act {
        Act::Go(way) => {
            let places = places(at, window, cx);
            let boxes: Vec<_> = places.iter().map(|(place, _)| *place).collect();
            let from = Bounds::centered_at(at, size);
            let to = carried_to(way, from, &boxes)?;
            if let Some(carry) = &mut cx.global_mut::<Carried>().0 {
                carry.at = to;
            }
            point_at(to, window, cx);
            let target = over(&places, to)?;
            Some(say("dragDrop.over", Some(target), cx))
        }
        Act::LetGo => {
            let target = over(&places(at, window, cx), at);
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                click_count: 1,
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
            cx.set_global(Carried(None));
            point_at(back, window, cx);
            let words = if target.is_some() {
                "dragDrop.dropped"
            } else {
                "dragDrop.putBack"
            };
            Some(say(words, target, cx))
        }
        Act::PutBack => {
            cx.stop_active_drag(window);
            cx.set_global(Carried(None));
            point_at(back, window, cx);
            Some(say("dragDrop.cancelled", None, cx))
        }
    }
}

#[derive(Default)]
struct Grip {
    bounds: Bounds<Pixels>,
    said: SharedString,
    /// The keys used it last. The carry's own pointer hides that from the window.
    keyed: bool,
    left: Option<Subscription>,
}

type Lift = Rc<dyn Fn(&DragData, &mut Window, &mut App)>;

/// The grip to drag a thing to another place on the page. The user can drag it with the pointer or from the keyboard.
/// On the keyboard, Space or Enter lifts and drops it, and the arrows move it between the places that accept it
/// ([`drop_place`]).
#[derive(IntoElement)]
pub struct DragGrip {
    id: ElementId,
    label: SharedString,
    data: DragData,
    size: ControlSize,
    tab_stop: bool,
    focus: Option<FocusHandle>,
    group: Option<SharedString>,
    ground: Option<Hsla>,
    lift: Option<Lift>,
    file: Option<PathBuf>,
}

impl DragGrip {
    /// `label` tells what the grip drags: "Drag nightly-export".
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, data: DragData) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            data,
            size: ControlSize::Xs,
            tab_stop: true,
            focus: None,
            group: None,
            ground: None,
            lift: None,
            file: None,
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.tab_stop = stop;
        self
    }

    /// The focus handle of the grip, for a part that moves the focus to it.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Shows the grip only while the pointer is on the `group` around it, or the grip has the keyboard focus.
    pub fn on_hover(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Puts a light tint of this color behind the grip, for a place on top of a picture.
    pub fn ground(mut self, ground: Hsla) -> Self {
        self.ground = Some(ground);
        self
    }

    /// Called when the user lifts the thing with the pointer or the keys. Use it to fade the thing in its place while
    /// `App::has_active_drag` is true.
    pub fn on_lift(mut self, lift: impl Fn(&DragData, &mut Window, &mut App) + 'static) -> Self {
        self.lift = Some(Rc::new(lift));
        self
    }

    /// The file the thing is, for a program it is let go on out of the window.
    pub(crate) fn file(mut self, path: Option<PathBuf>) -> Self {
        self.file = path;
        self
    }
}

impl RenderOnce for DragGrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (id, data, lift) = (self.id, self.data, self.lift);
        let handle = self.focus.unwrap_or_else(|| focus(id.clone(), window, cx).handle);
        let state = window.use_keyed_state((id.clone(), "grip"), cx, |_, _| Grip::default());
        if state.read(cx).left.is_none() {
            let (grip, key) = (state.downgrade(), id.clone());
            let left = window.on_focus_out(&handle, cx, move |_, window, cx| {
                // what is carried is put back once the keys go elsewhere
                if carry(window, cx).is_some_and(|carry| carry.grip == key) {
                    steer(Act::PutBack, window, cx);
                }
                let _ = grip.update(cx, |grip, cx| {
                    grip.keyed = false;
                    grip.said = SharedString::default();
                    cx.notify();
                });
            });
            state.update(cx, |grip, _| grip.left = Some(left));
        }
        let grip = state.read(cx);
        let (said, keyed) = (grip.said.clone(), grip.keyed);
        let lit = handle.is_focused(window) && (keyed || window.last_input_was_keyboard());
        let button = IconButton::new((id.clone(), "button"), icons::GRIP_VERTICAL, self.label)
            .size(self.size)
            .tab_stop(self.tab_stop)
            .focus(handle.clone())
            .grabs();
        let ruler = {
            let state = state.clone();
            canvas(
                move |bounds, _, cx| state.update(cx, |grip, _| grip.bounds = bounds),
                |_, _, _, _| {},
            )
        };
        let (key, carried) = (id.clone(), data.clone());
        let keys = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let stroke = &event.keystroke;
            if stroke.modifiers.modified() || !handle.is_focused(window) {
                return;
            }
            let carrying = carry(window, cx).is_some_and(|carry| carry.grip == key);
            let act = match stroke.key.as_str() {
                // a key kept down does not pick up and let go in turn
                "space" | "enter" if event.is_held => return cx.stop_propagation(),
                "space" | "enter" => carrying.then_some(Act::LetGo),
                "escape" if carrying => Some(Act::PutBack),
                other => match way(other).filter(|_| carrying) {
                    Some(way) => Some(Act::Go(way)),
                    None => return,
                },
            };
            cx.stop_propagation();
            let (state, id, data) = (state.clone(), key.clone(), carried.clone());
            // a pointer's event is not told while a key's is
            window.defer(cx, move |window, cx| {
                let said = match act {
                    Some(act) => steer(act, window, cx),
                    None => {
                        let bounds = state.read(cx).bounds;
                        let said = phrase(cx, "dragDrop.pickedUp", &[("item", (&data.label).into())]);
                        pick_up(id, data, bounds, window, cx);
                        Some(said)
                    }
                };
                state.update(cx, |grip, cx| {
                    grip.keyed = true;
                    grip.said = said.unwrap_or_else(|| grip.said.clone());
                    cx.notify();
                });
            });
        };
        div()
            .id(id)
            .relative()
            .flex_none()
            .rounded(self.size.radius(&crate::tokens(window, cx)))
            .when_some(self.ground, |el, ground| el.bg(ground))
            .on_key_down(keys)
            // the thing around it is not pressed, nor picked up a second time
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_drag(data, move |data, offset, window, cx| {
                if let Some(lift) = &lift {
                    lift(data, window, cx);
                }
                DragPreview::new(data, offset, window, cx)
            })
            .when_some(self.file, gives_file)
            .when_some(self.group.filter(|_| !lit), |el, group| {
                el.opacity(0.0).group_hover(group, |el| el.opacity(1.0))
            })
            .child(ruler.absolute().inset_0())
            .child(button)
            .child(spoken("said", said))
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn boxed(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
    }

    fn go(key: &str, from: Bounds<Pixels>, places: &[Bounds<Pixels>]) -> Option<(f32, f32)> {
        let to = carried_to(way(key).expect("an arrow"), from, places)?;
        Some((to.x.into(), to.y.into()))
    }

    #[test]
    fn a_row_steps_over_the_middles_of_the_others() {
        let row = |top| boxed(0.0, top, 200.0, 40.0);
        let rows = [row(0.0), row(40.0), row(80.0), row(120.0)];
        assert_eq!(go("down", rows[0], &rows), Some((100.0, 61.0)));
        assert_eq!(go("down", row(41.0), &rows), Some((100.0, 101.0)));
        assert_eq!(go("up", row(81.0), &rows), Some((100.0, 99.0)));
        assert_eq!(go("up", row(79.0), &rows), Some((100.0, 59.0)));
        assert_eq!(go("up", rows[0], &rows), None);
        assert_eq!(go("down", row(121.0), &rows), None);
        assert!(way("space").is_none());
    }

    #[test]
    fn a_card_goes_along_its_column_and_across_to_the_nearest() {
        let zone = boxed(0.0, 0.0, 220.0, 300.0);
        let cards = [
            boxed(10.0, 10.0, 200.0, 40.0),
            boxed(10.0, 60.0, 200.0, 80.0),
            boxed(10.0, 150.0, 200.0, 60.0),
        ];
        let beside = boxed(240.0, 0.0, 220.0, 120.0);
        let other = boxed(250.0, 10.0, 200.0, 60.0);
        let board = [zone, cards[0], cards[1], cards[2], beside, other];
        assert_eq!(go("down", cards[0], &board), Some((110.0, 101.0)));
        assert_eq!(go("down", other, &board), None, "it keeps to its column");
        assert_eq!(go("right", cards[0], &board), Some((351.0, 39.0)));
        assert_eq!(
            go("right", cards[2], &board),
            Some((351.0, 59.0)),
            "the shorter column's end"
        );
        assert_eq!(go("left", other, &board), Some((109.0, 29.0)));
        assert_eq!(go("right", cards[0], &[zone, cards[0], beside]), Some((351.0, 59.0)));
    }
}

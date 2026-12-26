//! The parts on a map: layers above its background, tools that use its presses, and the things in
//! its corners. All are [`MapPart`]s, which [`MapView::with`](crate::MapView::with) adds.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, Entity, Modifiers, Pixels, Point, SharedString, Window, prelude::*};
use sokkel_gpui::Tokens;

use crate::paint::Brush;
use crate::{MapBounds, MapState, Position, Projection};

/// A corner of the map, where overlays stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MapCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl MapCorner {
    pub(crate) const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub(crate) fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    pub(crate) fn left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }
}

/// The priority of the labels of a layer. The labels of a layer do not cover the labels of the
/// ranks before its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LabelRank {
    Track,
    Zone,
    Link,
    #[default]
    Point,
}

/// Boxes on the screen by where they lie, so that one is compared only with those near it.
#[derive(Default)]
pub(crate) struct Crowd(HashMap<(i32, i32), Vec<Bounds<Pixels>>>);

impl Crowd {
    fn cells(of: &Bounds<Pixels>) -> impl Iterator<Item = (i32, i32)> + use<> {
        let cell = |at: Pixels| (at.as_f32() / 64.0).floor() as i32;
        let (columns, rows) = (cell(of.left())..=cell(of.right()), cell(of.top())..=cell(of.bottom()));
        columns.flat_map(move |x| rows.clone().map(move |y| (x, y)))
    }

    pub fn add(&mut self, one: Bounds<Pixels>) {
        for cell in Self::cells(&one) {
            self.0.entry(cell).or_default().push(one);
        }
    }

    pub fn touches(&self, one: &Bounds<Pixels>) -> bool {
        let near = Self::cells(one).filter_map(|cell| self.0.get(&cell));
        near.flatten().any(|other| other.intersects(one))
    }
}

/// The state of the map for one frame. Each part gets it.
pub struct MapFrame {
    pub map: Projection,
    /// The tokens of the map. On a dark background, they are those of the dark scheme.
    pub t: Rc<Tokens>,
    pub state: Entity<MapState>,
    pub selected: Option<SharedString>,
    pub hovered: Option<SharedString>,
    /// The position of the pointer on the map, while there is no drag.
    pub pointer: Option<Point<Pixels>>,
    /// The time of the map's own clock in seconds. The motion of a layer uses it.
    pub now: f64,
    /// Whether motion is off.
    pub still: bool,
    pub(crate) labels: Crowd,
    pub(crate) moving: bool,
}

impl MapFrame {
    /// Also draws the next frame, for a layer that moves.
    pub fn keep_moving(&mut self) {
        self.moving = true;
    }

    /// Whether a thing is selected, itself or with the thing that it is a part of.
    pub fn is_selected(&self, id: &str, group: Option<&SharedString>) -> bool {
        let selected = self.selected.as_deref();
        selected.is_some() && (selected == Some(id) || selected == group.map(AsRef::as_ref))
    }

    pub fn is_hovered(&self, id: &str) -> bool {
        self.hovered.as_deref() == Some(id)
    }

    /// Takes room for a label where no label stands yet, or in any case when it must; false when
    /// there is none.
    pub(crate) fn take(&mut self, room: Bounds<Pixels>, must: bool) -> bool {
        let free = must || !self.labels.touches(&room);
        if free {
            self.labels.add(room);
        }
        free
    }
}

pub(crate) type Grab = Rc<dyn Fn(&MapPress, &mut Window, &mut App)>;

/// The thing below the pointer.
#[derive(Clone)]
pub struct MapHit {
    pub id: SharedString,
    pub(crate) group: Option<SharedString>,
    pub(crate) act: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    pub(crate) grab: Option<Grab>,
}

impl MapHit {
    /// A thing that a press selects.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            group: None,
            act: None,
            grab: None,
        }
    }

    /// The thing that this is a part of. A press selects that thing in place of this one.
    pub fn group(mut self, group: impl Into<Option<SharedString>>) -> Self {
        self.group = group.into();
        self
    }

    /// Does this on a press, and does not select the thing.
    pub fn act(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.act = Some(Rc::new(act));
        self
    }

    /// Lets the user move the thing. The function is called with the press on it until the press
    /// ends, and the map does not move. A press without movement selects the thing.
    pub fn grab(mut self, grab: impl Fn(&MapPress, &mut Window, &mut App) + 'static) -> Self {
        self.grab = Some(Rc::new(grab));
        self
    }
}

/// A thing on the map for the keyboard: its name, and a point on the screen where a press finds it.
#[derive(Clone, Debug, PartialEq)]
pub struct MapStop {
    pub id: SharedString,
    pub name: SharedString,
    pub at: Point<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressPhase {
    Start,
    Move,
    End,
}

/// A press on the map, for a tool that uses the presses.
#[derive(Clone, Copy, Debug)]
pub struct MapPress {
    pub phase: PressPhase,
    pub at: Point<Pixels>,
    pub position: Position,
    /// Whether the press moved sufficiently to be a drag.
    pub dragged: bool,
    pub modifiers: Modifiers,
}

type Paint = Box<dyn FnOnce(&mut Window, &mut App)>;
type Ink = Box<dyn FnOnce(&mut Brush)>;

/// The things that a part draws on a frame, and its reactions to the user.
#[derive(Default)]
pub struct Drawn {
    pub(crate) ink: Option<Ink>,
    pub(crate) paint: Option<Paint>,
    pub(crate) over: Option<Paint>,
    pub(crate) elements: Vec<AnyElement>,
    pub(crate) corners: Vec<(MapCorner, AnyElement)>,
    pub(crate) top: Vec<AnyElement>,
    pub(crate) hit: Option<Rc<dyn Fn(Point<Pixels>) -> Option<MapHit>>>,
    pub(crate) stops: Vec<MapStop>,
    pub(crate) press: Option<Rc<dyn Fn(&MapPress, &mut Window, &mut App)>>,
    pub(crate) tap: Option<Rc<dyn Fn(Position, &mut Window, &mut App)>>,
    pub(crate) keys: Option<Rc<dyn Fn(&str, &mut Window, &mut App) -> bool>>,
    pub(crate) watches: bool,
}

impl Drawn {
    pub fn new() -> Self {
        Self::default()
    }

    /// As [`Self::paint`], and in a picture of the map.
    pub(crate) fn ink(mut self, ink: impl FnOnce(&mut Brush) + 'static) -> Self {
        self.ink = Some(Box::new(ink));
        self
    }

    /// Paints on the screen, above the background and the earlier layers. A picture of the map
    /// contains only the layers of this crate.
    pub fn paint(mut self, paint: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.paint = Some(Box::new(paint));
        self
    }

    /// Paints above every layer, as for labels.
    pub fn over(mut self, paint: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.over = Some(Box::new(paint));
        self
    }

    /// Adds an element above everything else on the map, also its corners. It has the position
    /// `absolute()`, as a child.
    pub fn top(mut self, child: impl IntoElement) -> Self {
        self.top.push(child.into_any_element());
        self
    }

    /// Adds an element above the map. It has the position `absolute()`, from the top left corner of
    /// the map.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.elements.push(child.into_any_element());
        self
    }

    /// Adds an element to a corner, after the elements that are already there.
    pub fn corner(mut self, corner: MapCorner, child: impl IntoElement) -> Self {
        self.corners.push((corner, child.into_any_element()));
        self
    }

    /// Gives the thing of this part at a point on the screen.
    pub fn hit(mut self, hit: impl Fn(Point<Pixels>) -> Option<MapHit> + 'static) -> Self {
        self.hit = Some(Rc::new(hit));
        self
    }

    /// Adds the things that the keyboard can go to. Tab goes from the map to one of them, and the
    /// arrow keys go to the next one in that direction. Enter presses it, and [`Drawn::hit`]
    /// answers this press.
    pub fn stops(mut self, stops: impl IntoIterator<Item = MapStop>) -> Self {
        self.stops.extend(stops);
        self
    }

    /// Takes every press on the map from now on, with a crosshair, in place of the map's own
    /// reaction.
    pub fn takes(mut self, press: impl Fn(&MapPress, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Takes the position of a press on the map, with a crosshair, in place of the selection. A
    /// drag still moves the map.
    pub fn taps(mut self, tap: impl Fn(Position, &mut Window, &mut App) + 'static) -> Self {
        self.tap = Some(Rc::new(tap));
        self
    }

    /// Called with a key while the map has the focus, and with Escape also while its controls have
    /// it. Return true when the part used the key.
    pub fn keys(mut self, take: impl Fn(&str, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.keys = Some(Rc::new(take));
        self
    }

    /// Draws the part again each time the pointer moves on the map.
    pub fn watches(mut self) -> Self {
        self.watches = true;
        self
    }
}

/// A thing on a map. It is made again on each frame, as elements are. It keeps its state with
/// `window.use_keyed_state`.
pub trait MapPart: 'static {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn;

    /// The area that the map shows when it fits its content.
    fn bounds(&self) -> Option<MapBounds> {
        None
    }

    /// The number of given things that the part cannot read and does not draw. The note below the
    /// map shows it.
    fn unreadable(&self) -> usize {
        0
    }

    /// The rank of its labels, which must not cover the labels of earlier ranks.
    fn rank(&self) -> LabelRank {
        LabelRank::default()
    }
}

/// Puts an element in a corner of the map, after the elements that are already there, such as a
/// legend or a card.
pub struct MapOverlay {
    corner: MapCorner,
    child: AnyElement,
}

impl MapOverlay {
    pub fn new(corner: MapCorner, child: impl IntoElement) -> Self {
        Self {
            corner,
            child: child.into_any_element(),
        }
    }
}

impl MapPart for MapOverlay {
    fn draw(self: Box<Self>, _: &mut MapFrame, _: &mut Window, _: &mut App) -> Drawn {
        Drawn::new().corner(self.corner, self.child)
    }
}

/// Where in a turn something keyed by `id` starts, from 0 to 1, the same every time.
pub(crate) fn id_phase(id: &str) -> f64 {
    let mut hash: u32 = 2_166_136_261;
    for unit in id.encode_utf16() {
        hash = (hash ^ u32::from(unit)).wrapping_mul(16_777_619);
    }
    f64::from(hash) / 4_294_967_296.0
}

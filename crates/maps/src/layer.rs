//! What stands on a map: layers drawn over its ground, tools that take its presses, and what waits
//! in its corners. All are [`MapPart`]s, given to [`MapView::with`](crate::MapView::with).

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

/// Whose labels keep clear of whose: a layer's stay off those of every rank before its own.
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

/// A frame of the map, as each part is given it.
pub struct MapFrame {
    pub map: Projection,
    /// The tokens the map wears: the dark scheme's over a dark ground.
    pub t: Rc<Tokens>,
    pub state: Entity<MapState>,
    pub selected: Option<SharedString>,
    pub hovered: Option<SharedString>,
    /// Where the pointer is over the map, while nothing is dragged.
    pub pointer: Option<Point<Pixels>>,
    /// Seconds on the map's own clock, which a layer's motion runs on.
    pub now: f64,
    /// Whether motion is off.
    pub still: bool,
    pub(crate) labels: Crowd,
    pub(crate) moving: bool,
}

impl MapFrame {
    /// Draws the next frame too, for a layer that moves.
    pub fn keep_moving(&mut self) {
        self.moving = true;
    }

    /// Whether something is selected, by itself or with the thing it is a part of.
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

/// What lies under the pointer.
#[derive(Clone)]
pub struct MapHit {
    pub id: SharedString,
    pub(crate) group: Option<SharedString>,
    pub(crate) act: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    pub(crate) grab: Option<Grab>,
}

impl MapHit {
    /// A press selects it.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            group: None,
            act: None,
            grab: None,
        }
    }

    /// The thing it is a part of, which a press selects in its place.
    pub fn group(mut self, group: impl Into<Option<SharedString>>) -> Self {
        self.group = group.into();
        self
    }

    /// A press does this in place of selecting it.
    pub fn act(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.act = Some(Rc::new(act));
        self
    }

    /// It is taken by hand: this hears the press on it through to its end, and the map stays where it
    /// is. A press that goes nowhere is still one that selects it.
    pub fn grab(mut self, grab: impl Fn(&MapPress, &mut Window, &mut App) + 'static) -> Self {
        self.grab = Some(Rc::new(grab));
        self
    }
}

/// A thing on the map the keyboard goes to: its name, and a point on the screen a press finds it at.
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

/// A press on the map, as a tool that takes them hears it.
#[derive(Clone, Copy, Debug)]
pub struct MapPress {
    pub phase: PressPhase,
    pub at: Point<Pixels>,
    pub position: Position,
    /// Whether it has gone far enough to be a drag.
    pub dragged: bool,
    pub modifiers: Modifiers,
}

type Paint = Box<dyn FnOnce(&mut Window, &mut App)>;
type Ink = Box<dyn FnOnce(&mut Brush)>;

/// What a part draws on a frame, and what it answers.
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

    /// Painted over the ground and the layers given before it, on the screen: a picture of the map
    /// has the crate's own layers alone.
    pub fn paint(mut self, paint: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.paint = Some(Box::new(paint));
        self
    }

    /// Painted over every layer, as labels are.
    pub fn over(mut self, paint: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.over = Some(Box::new(paint));
        self
    }

    /// An element over all else on the map, its corners too, placed `absolute()` as a child is.
    pub fn top(mut self, child: impl IntoElement) -> Self {
        self.top.push(child.into_any_element());
        self
    }

    /// Elements over the map, placed `absolute()` from its top left corner.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.elements.push(child.into_any_element());
        self
    }

    /// Stacked in a corner after what is there already.
    pub fn corner(mut self, corner: MapCorner, child: impl IntoElement) -> Self {
        self.corners.push((corner, child.into_any_element()));
        self
    }

    /// What of it lies under a point on the screen.
    pub fn hit(mut self, hit: impl Fn(Point<Pixels>) -> Option<MapHit> + 'static) -> Self {
        self.hit = Some(Rc::new(hit));
        self
    }

    /// Where of it the keyboard goes: Tab comes from the map to one of them, the arrows go on to the
    /// next that way, and Enter presses it, which [`Drawn::hit`] answers.
    pub fn stops(mut self, stops: impl IntoIterator<Item = MapStop>) -> Self {
        self.stops.extend(stops);
        self
    }

    /// Takes every press on the map from now on, under a crosshair, in place of the map's own.
    pub fn takes(mut self, press: impl Fn(&MapPress, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Takes where the map is pressed, under a crosshair, in place of selecting; a drag still moves
    /// the map.
    pub fn taps(mut self, tap: impl Fn(Position, &mut Window, &mut App) + 'static) -> Self {
        self.tap = Some(Rc::new(tap));
        self
    }

    /// Hears a key pressed while the map has the focus, and Escape also from its controls; true when
    /// the key was its to take.
    pub fn keys(mut self, take: impl Fn(&str, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.keys = Some(Rc::new(take));
        self
    }

    /// Drawn again whenever the pointer moves over the map.
    pub fn watches(mut self) -> Self {
        self.watches = true;
        self
    }
}

/// Something that stands on a map. It is made anew each frame, as elements are, and keeps what it
/// must with `window.use_keyed_state`.
pub trait MapPart: 'static {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn;

    /// What the map frames when it fits.
    fn bounds(&self) -> Option<MapBounds> {
        None
    }

    /// How many of the things it was given cannot be read and are not drawn, said under the map.
    fn unreadable(&self) -> usize {
        0
    }

    /// Which labels its own keep clear of.
    fn rank(&self) -> LabelRank {
        LabelRank::default()
    }
}

/// Puts anything in a corner of the map, stacked after what is there: a legend, a card.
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

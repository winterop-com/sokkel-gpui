//! The state that a map keeps between frames: its view, its selection, and its current movements.

use std::rc::Rc;
use std::time::{Duration, Instant};

use futures_channel::oneshot;
use gpui::{
    App, AppContext as _, Bounds, Context, Edges, EventEmitter, FocusHandle, Pixels, Point, SharedString, Size, Task,
    Window, point, px,
};

use crate::basemap::{Basemap, Land};
use crate::camera::{Ease, Flight, MAX_ZOOM, whole_globe};
use crate::coverage::readable;
use crate::geodesy::normalize_bearing;
use crate::layer::Grab;
use crate::streets::{Look, Streets};
use crate::tiles::Tiles;
use crate::{Camera, MapBounds, MapCorner, MapImage, Position, Projection, ZoomPitch};

/// The room a fit leaves around what it frames.
pub(crate) const FIT_PAD: f32 = 24.0;
/// The room it leaves beside what stands in a corner.
const CLEAR: f32 = 8.0;
/// The deepest a fit goes by itself, so one point is not shown at street level.
const FIT_ZOOM: f64 = 14.0;
const WORLD: MapBounds = [-170.0, -56.0, 180.0, 75.0];

#[derive(Clone, Debug, PartialEq)]
pub enum MapEvent {
    /// The view changed: by the user, or by a flight or a fit.
    Moved {
        by_hand: bool,
    },
    /// The user pressed a thing on the map, or a place without a thing.
    Selected(Option<SharedString>),
    Basemap(SharedString),
    /// The map became a globe, or became flat again.
    Globe(bool),
}

/// How long the flat map takes to roll up into a globe, in seconds.
const ROLL: f64 = 1.1;

/// The map on its way between flat and a globe.
#[derive(Clone, Copy, Debug)]
struct Roll {
    from: f64,
    began: f64,
}

/// A map let go of while it was moving, slowing down.
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: Camera,
    /// Pixels a second when it was let go.
    speed: Point<f32>,
    began: f64,
}

/// Pixels a second lost each second.
const SLOWS: f32 = 1600.0;
const FASTEST: f32 = 1400.0;

impl Glide {
    /// How far it has gone by now, and whether it has stopped.
    fn at(&self, now: f64) -> (Point<Pixels>, bool) {
        let speed = self.speed.x.hypot(self.speed.y);
        let most = speed / SLOWS;
        let time = ((now - self.began) as f32).min(most);
        let gone = speed * time - SLOWS * time * time / 2.0;
        let share = if speed > 0.0 { gone / speed } else { 0.0 };
        (point(px(self.speed.x * share), px(self.speed.y * share)), time >= most)
    }
}

/// A press the map itself follows.
#[derive(Clone)]
pub(crate) enum Press {
    Pan {
        at: Point<Pixels>,
        from: Camera,
        dragged: bool,
        trail: Vec<(Instant, Point<Pixels>)>,
    },
    Turn {
        at: Point<Pixels>,
        from: f64,
    },
    /// A tool follows it, or `by` the thing it took.
    Taken {
        at: Point<Pixels>,
        dragged: bool,
        by: Option<Grab>,
    },
}

/// What the map is to frame once it has had room.
#[derive(Clone, Copy, Debug)]
struct Wish {
    bounds: MapBounds,
    pad: f32,
    most: f64,
}

/// What the map is kept centered on.
#[derive(Clone, Copy, Debug)]
struct Followed {
    at: Position,
    /// The reader's own moves when it began.
    hands: usize,
    /// Whether it was there on this frame.
    kept: bool,
}

/// The state of a map, which the app holds: `cx.new(|_| MapState::at((60.4, 5.3), 7.0))`.
pub struct MapState {
    epoch: Option<Instant>,
    start: Option<Camera>,
    camera: Camera,
    bounds: Bounds<Pixels>,
    /// What the app asked the map to frame, and what its parts cover.
    asked: Option<MapBounds>,
    data: Option<MapBounds>,
    /// How far what stands in each corner reaches in from the map's edges, as last drawn.
    corners: [Option<Size<Pixels>>; 4],
    /// Whether one has changed since.
    refit: bool,
    /// Whether the reader, or a flight, has moved it from what it frames by itself.
    moved: bool,
    fit_zoom: f64,
    globe: bool,
    /// How far it is rolled up into a globe now, 0 to 1.
    roundness: f64,
    roll: Option<Roll>,
    /// How it leans by its zoom, as the view was last given it.
    pub(crate) lean: Option<ZoomPitch>,
    /// The flat map's zoom, to go back to, and the reader's own moves when it was left.
    flat: Option<(f64, usize)>,
    wish: Option<Wish>,
    flight: Option<Flight>,
    /// The point on the screen that stays over one place of the world while the map zooms.
    around: Option<(Point<Pixels>, (f64, f64))>,
    glide: Option<Glide>,
    /// Counts the reader's own moves.
    hands: usize,
    followed: Option<Followed>,
    selected: Option<SharedString>,
    pub(crate) hovered: Option<SharedString>,
    pub(crate) pointer: Option<Point<Pixels>>,
    pub(crate) basemap: Option<SharedString>,
    pub(crate) full: bool,
    /// The focus of the map over the whole window, for the frame being drawn.
    pub(crate) held: Option<FocusHandle>,
    pub(crate) press: Option<Press>,
    /// The thing the keyboard is at.
    pub(crate) stop: Option<SharedString>,
    /// Who waits for a picture of the map.
    pub(crate) asked_for: Vec<oneshot::Sender<MapImage>>,
    pub(crate) tiles: Tiles,
    pub(crate) streets: Streets,
    pub(crate) land: Rc<Land>,
}

impl EventEmitter<MapEvent> for MapState {}

impl Default for MapState {
    fn default() -> Self {
        Self::new()
    }
}

impl MapState {
    /// A map that fits its layers, or the world, until the user moves it.
    pub fn new() -> Self {
        Self {
            epoch: None,
            start: None,
            camera: Camera::new((20.0, 0.0), 0.0),
            bounds: Bounds::default(),
            asked: None,
            data: None,
            corners: [None; 4],
            refit: false,
            moved: false,
            fit_zoom: FIT_ZOOM,
            globe: false,
            roundness: 0.0,
            roll: None,
            lean: None,
            flat: None,
            wish: None,
            flight: None,
            around: None,
            glide: None,
            hands: 0,
            followed: None,
            selected: None,
            hovered: None,
            pointer: None,
            basemap: None,
            full: false,
            held: None,
            press: None,
            stop: None,
            asked_for: Vec::new(),
            tiles: Tiles::default(),
            streets: Streets::default(),
            land: Rc::default(),
        }
    }

    /// A map that starts at a position.
    pub fn at(center: Position, zoom: f64) -> Self {
        Self::looking(Camera::new(center, zoom))
    }

    /// A map that starts at a view. If a number of the view is not valid, the map starts as with
    /// [`MapState::new`].
    pub fn looking(camera: Camera) -> Self {
        if !camera.is_finite() {
            return Self::new();
        }
        Self {
            start: Some(camera),
            camera,
            moved: true,
            ..Self::new()
        }
    }

    /// Starts with this thing selected.
    pub fn selecting(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Starts with this basemap, by its id.
    pub fn on_basemap(mut self, id: impl Into<SharedString>) -> Self {
        self.basemap = Some(id.into());
        self
    }

    /// Starts as a globe.
    pub fn as_globe(mut self) -> Self {
        self.globe = true;
        self.roundness = 1.0;
        self
    }

    /// The maximum zoom when the map fits its content automatically. The default is 14.
    pub fn fit_zoom(mut self, most: f64) -> Self {
        self.fit_zoom = most;
        self
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// The view when it was last drawn. It is `None` before the map has a size.
    pub fn projection(&self) -> Option<Projection> {
        (self.bounds.size.width > px(0.0) && self.bounds.size.height > px(0.0)).then(|| self.look(self.camera))
    }

    /// A view in the map's box, as round as the map is now.
    fn look(&self, camera: Camera) -> Projection {
        look_at(camera, self.bounds, self.roundness, self.lean)
    }

    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    pub fn select(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        if self.selected != id {
            self.selected = id.clone();
            cx.emit(MapEvent::Selected(id));
            cx.notify();
        }
    }

    /// The id of the basemap that the user chose on the map, after a choice.
    pub fn basemap(&self) -> Option<&SharedString> {
        self.basemap.as_ref()
    }

    pub fn choose_basemap(&mut self, id: impl Into<SharedString>, cx: &mut Context<Self>) {
        let id = id.into();
        if self.basemap.as_ref() != Some(&id) {
            self.basemap = Some(id.clone());
            cx.emit(MapEvent::Basemap(id));
            cx.notify();
        }
    }

    /// Whether the map fills the window.
    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn set_full(&mut self, full: bool, cx: &mut Context<Self>) {
        self.full = full;
        cx.notify();
    }

    /// A picture of the map the next time it is drawn, for the app's own menu. The button of the
    /// map does the same. The task never completes while the map is not on the screen.
    pub fn picture(&mut self, cx: &mut Context<Self>) -> Task<gpui::Result<MapImage>> {
        let (tell, told) = oneshot::channel();
        self.asked_for.push(tell);
        cx.notify();
        cx.background_spawn(async move { Ok(told.await?) })
    }

    /// Whether the map is a globe, or changes to one now.
    pub fn is_globe(&self) -> bool {
        self.globe
    }

    /// Changes the map to a globe that shows in full, or back to a flat map with its previous zoom.
    pub fn set_globe(&mut self, globe: bool, cx: &mut Context<Self>) {
        if self.globe == globe {
            return;
        }
        self.globe = globe;
        let began = self.now(cx);
        self.roll = Some(Roll {
            from: self.roundness,
            began,
        });
        let (camera, moved) = (self.bound_for(), self.moved);
        let zoom = if globe {
            self.flat = Some((camera.zoom, self.hands));
            let whole = whole_globe(self.bounds.size, camera.center.0);
            // one that nearly fits stays as large as it is
            if (whole - camera.zoom).abs() > 0.4 {
                whole
            } else {
                camera.zoom
            }
        } else {
            let kept = self.flat.take().filter(|(_, hands)| *hands == self.hands);
            kept.map_or(camera.zoom, |(zoom, _)| zoom)
        };
        if self.projection().is_some() {
            let to = Camera { zoom, ..camera }.held(self.bounds.size, globe);
            self.fly(to, ROLL, Ease::InOut, cx);
            self.moved = moved;
        }
        cx.emit(MapEvent::Globe(globe));
        cx.notify();
    }

    /// Seconds on the map's own clock.
    pub(crate) fn now(&mut self, cx: &App) -> f64 {
        let now = cx.background_executor().now();
        now.duration_since(*self.epoch.get_or_insert(now)).as_secs_f64()
    }

    /// Goes to a position in 900 ms and stays there. If `zoom` has a value, the map also goes to
    /// that zoom.
    pub fn fly_to(&mut self, center: Position, zoom: Option<f64>, cx: &mut Context<Self>) {
        let to = Camera {
            center,
            zoom: zoom.unwrap_or(self.bound_for().zoom),
            ..self.bound_for()
        };
        self.fly(to, 0.9, Ease::InOut, cx);
    }

    /// Brings a position into view, for example when the user chooses it in a list beside the map.
    ///
    /// The map goes to the position when it is out of view, near an edge or below the things in a
    /// corner. It also goes there when its zoom is lower than `least`. Otherwise the map does not
    /// move.
    pub fn reveal(&mut self, at: Position, least: f64, cx: &mut Context<Self>) {
        let map = self.look(self.bound_for());
        let edge = self.bounds.size.width.min(self.bounds.size.height) * 0.1;
        let spot = map.at(at);
        let inside = self.bounds.dilate(-edge).contains(&spot) && !self.under_corner(spot);
        let near = map.camera.zoom >= least;
        if !(near && inside && map.sees(at)) {
            self.fly_to(at, Some(map.camera.zoom.max(least)), cx);
        }
    }

    /// Goes to the view where `bounds` fill the map, and stays there. The maximum zoom is `most`.
    pub fn frame(&mut self, bounds: MapBounds, pad: f32, most: f64, cx: &mut Context<Self>) {
        if !bounds.iter().all(|side| side.is_finite()) {
            return;
        }
        let to = Camera::framing(bounds, self.bounds.size, pad, most);
        self.fly(to, 0.9, Ease::InOut, cx);
        if self.projection().is_none() {
            self.wish = Some(Wish { bounds, pad, most });
        }
    }

    /// Goes back to the area that the map fits automatically, and keeps fitting it from then on.
    pub fn fit(&mut self, cx: &mut Context<Self>) {
        let home = self.home();
        self.fly(home, 0.4, Ease::InOut, cx);
        self.moved = false;
    }

    /// Fits these bounds from now on, in place of the layers.
    pub fn set_bounds(&mut self, bounds: Option<MapBounds>, cx: &mut Context<Self>) {
        let told = bounds.is_none_or(|bounds| bounds.iter().all(|side| side.is_finite()));
        if told && self.asked != bounds {
            self.asked = bounds;
            self.fit(cx);
        }
    }

    pub fn turn_to(&mut self, bearing: f64, cx: &mut Context<Self>) {
        let moved = self.moved;
        let to = Camera {
            bearing: normalize_bearing(bearing),
            ..self.bound_for()
        };
        self.fly(to, 0.3, Ease::InOut, cx);
        self.moved = moved;
    }

    /// Turns it by some degrees from where it is on its way to.
    pub(crate) fn turn_by(&mut self, degrees: f64, cx: &mut Context<Self>) {
        self.turn_to(self.bound_for().bearing + degrees, cx);
    }

    /// Where a flight under way ends, or where the map is.
    fn bound_for(&self) -> Camera {
        let Some(flight) = self.flight else {
            return self.camera;
        };
        match self.around {
            Some((at, place)) => kept_under(self.look(flight.to), at, place),
            None => flight.to,
        }
    }

    /// Zooms in around the center, or zooms out when `steps` is below zero.
    pub fn zoom_by(&mut self, steps: f64, cx: &mut Context<Self>) {
        self.by_hand(cx);
        let from = self.bound_for();
        let to = Camera {
            zoom: (from.zoom + steps).min(MAX_ZOOM),
            ..from
        }
        .held(self.bounds.size, self.is_round());
        self.fly(to, 0.3, Ease::InOut, cx);
    }

    /// Keeps the camera on something that moves: goes to it first, no further out than `zoom`, then
    /// eases after each new place over `seconds`. True while it is on its way.
    pub(crate) fn follow(&mut self, at: Position, zoom: f64, seconds: f64, cx: &mut Context<Self>) -> bool {
        if self.projection().is_none() {
            return false;
        }
        if !readable(at) {
            // it is still there, though nobody knows where
            if let Some(followed) = &mut self.followed {
                followed.kept = true;
            }
            return self.flight.is_some();
        }
        let last = self.followed;
        self.followed = Some(Followed {
            at,
            hands: last.map_or(self.hands, |last| last.hands),
            kept: true,
        });
        self.moved = true;
        match last {
            None => {
                let to = Camera {
                    center: at,
                    zoom: self.camera.zoom.max(zoom),
                    ..self.camera
                };
                self.fly(to, 0.5, Ease::InOut, cx);
            }
            Some(last) if last.at != at => {
                let to = Camera {
                    center: at,
                    ..self.bound_for()
                };
                self.fly(to, seconds, Ease::Out, cx);
            }
            Some(_) => {}
        }
        self.flight.is_some()
    }

    /// Goes back to what it frames once what it followed is gone, unless the reader moved it
    /// meanwhile. True when it sets off.
    pub(crate) fn unfollow(&mut self, cx: &mut Context<Self>) -> bool {
        match &mut self.followed {
            Some(followed) if followed.kept => {
                followed.kept = false;
                false
            }
            Some(followed) => {
                let home = followed.hands == self.hands;
                self.followed = None;
                if home {
                    self.fit(cx);
                }
                home
            }
            None => false,
        }
    }

    /// Whether the reader drags the map now.
    pub(crate) fn is_dragged(&self) -> bool {
        matches!(self.press, Some(Press::Pan { dragged: true, .. }))
    }

    /// Sets off to a view and stays there; a view that is nowhere is not gone to.
    pub(crate) fn fly(&mut self, to: Camera, seconds: f64, ease: Ease, cx: &mut Context<Self>) {
        if !to.is_finite() {
            return;
        }
        self.moved = true;
        self.wish = None;
        let began = self.now(cx);
        self.glide = None;
        self.around = None;
        self.flight = Some(Flight {
            from: self.camera,
            to,
            seconds,
            ease,
            began,
        });
        cx.notify();
    }

    fn home(&self) -> Camera {
        let home = match (self.asked.or(self.data), self.start) {
            (Some(bounds), _) => self.clear_of_corners(bounds),
            (None, Some(start)) => return start,
            (None, None) => Camera::framing(WORLD, self.bounds.size, 0.0, self.fit_zoom),
        };
        if self.globe {
            // what is wider than one side of the earth shows no more from further out
            let whole = whole_globe(self.bounds.size, home.center.0);
            return Camera {
                zoom: home.zoom.max(whole),
                ..home
            };
        }
        home
    }

    /// The view that shows `bounds` largest with every corner's overlay off them, each cleared
    /// sideways or up and down.
    fn clear_of_corners(&self, bounds: MapBounds) -> Camera {
        let size = self.bounds.size;
        let framed = |pad| Camera::framing_in(bounds, size, pad, self.fit_zoom);
        let plain = Edges::all(px(FIT_PAD));
        let held: Vec<_> = MapCorner::ALL
            .into_iter()
            .filter_map(|corner| Some((corner, self.corners[corner as usize]?)))
            .collect();
        if self.globe || held.is_empty() {
            return framed(plain);
        }
        let ways = (0..1_u32 << held.len()).filter_map(|way| {
            let mut pad = plain;
            for (nth, (corner, reach)) in held.iter().enumerate() {
                let (side, room) = match (way >> nth & 1 == 1, corner.left(), corner.top()) {
                    (true, true, _) => (&mut pad.left, reach.width),
                    (true, false, _) => (&mut pad.right, reach.width),
                    (false, _, true) => (&mut pad.top, reach.height),
                    (false, _, false) => (&mut pad.bottom, reach.height),
                };
                *side = (*side).max(room + px(CLEAR));
            }
            let fits = pad.left + pad.right < size.width - px(16.0) && pad.top + pad.bottom < size.height - px(16.0);
            fits.then(|| framed(pad))
        });
        // of two as large, the first
        ways.reduce(|best, way| if way.zoom > best.zoom { way } else { best })
            .unwrap_or_else(|| framed(plain))
    }

    /// What stands in the corners reaches this far now; true when that has changed.
    pub(crate) fn hold_corners(&mut self, corners: [Option<Size<Pixels>>; 4]) -> bool {
        let same = |(was, now): (&Option<Size<Pixels>>, &Option<Size<Pixels>>)| match (was, now) {
            (Some(was), Some(now)) => {
                (was.width - now.width).abs() < px(0.5) && (was.height - now.height).abs() < px(0.5)
            }
            _ => was == now,
        };
        if self.corners.iter().zip(&corners).all(same) {
            return false;
        }
        self.corners = corners;
        self.refit = true;
        true
    }

    /// Whether a place on the screen lies under what stands in a corner.
    fn under_corner(&self, at: Point<Pixels>) -> bool {
        let map = self.bounds;
        MapCorner::ALL.into_iter().any(|corner| {
            let across = if corner.left() {
                at.x - map.left()
            } else {
                map.right() - at.x
            };
            let down = if corner.top() {
                at.y - map.top()
            } else {
                map.bottom() - at.y
            };
            self.corners[corner as usize].is_some_and(|reach| across < reach.width && down < reach.height)
        })
    }

    /// The reader has taken the map: whatever moved it stops.
    fn by_hand(&mut self, cx: &mut Context<Self>) {
        self.moved = true;
        self.hands += 1;
        self.glide = None;
        cx.emit(MapEvent::Moved { by_hand: true });
        cx.notify();
    }

    /// Brings the camera to this frame, in this box; true while it is on its way somewhere.
    pub(crate) fn step(
        &mut self,
        bounds: Bounds<Pixels>,
        data: Option<MapBounds>,
        still: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let resized = bounds.size != self.bounds.size;
        let first_data = self.data.is_none() && data.is_some();
        self.bounds = bounds;
        self.data = data;
        let now = self.now(cx);
        let before = self.camera;
        if let Some(Wish {
            bounds: wish,
            pad,
            most,
        }) = self.wish.take_if(|_| bounds.size.width > px(0.0))
        {
            self.flight = None;
            self.camera = Camera::framing(wish, bounds.size, pad, most);
        }
        let refit = std::mem::take(&mut self.refit);
        if !self.moved && (resized || first_data || refit) {
            self.flight = None;
            self.camera = self.home();
        }
        if let Some(roll) = self.roll {
            let share = if still {
                1.0
            } else {
                ((now - roll.began) / ROLL).clamp(0.0, 1.0)
            };
            let to = if self.globe { 1.0 } else { 0.0 };
            self.roundness = roll.from + (to - roll.from) * Ease::InOut.at(share);
            if share >= 1.0 {
                self.roll = None;
            }
        }
        if let Some(flight) = self.flight {
            let (camera, landed) = flight.at(now, still);
            self.camera = camera;
            if let Some((at, place)) = self.around {
                self.camera = kept_under(self.look(camera), at, place);
            }
            if landed {
                self.flight = None;
                self.around = None;
            }
        }
        if let Some(glide) = self.glide {
            let (gone, stopped) = glide.at(now);
            self.camera = self.look(glide.from).pulled(gone);
            if stopped || still {
                self.glide = None;
            }
        }
        self.camera = self.camera.held(bounds.size, self.is_round());
        if self.camera != before {
            cx.emit(MapEvent::Moved { by_hand: false });
        }
        self.flight.is_some() || self.glide.is_some() || self.roll.is_some()
    }

    /// Whether any of a globe is left to see.
    fn is_round(&self) -> bool {
        self.globe || self.roundness > 0.0
    }

    pub(crate) fn stop(&mut self) {
        self.flight = None;
        self.around = None;
        self.glide = None;
    }

    pub(crate) fn press_pan(&mut self, at: Point<Pixels>, now: Instant) {
        self.stop();
        self.press = Some(Press::Pan {
            at,
            from: self.camera,
            dragged: false,
            trail: vec![(now, at)],
        });
    }

    /// Moves the map with a drag; true once the press is one.
    pub(crate) fn drag(&mut self, to: Point<Pixels>, now: Instant, cx: &mut Context<Self>) {
        let (size, round) = (self.bounds.size, self.is_round());
        let (bounds, roundness, lean) = (self.bounds, self.roundness, self.lean);
        match &mut self.press {
            Some(Press::Pan {
                at,
                from,
                dragged,
                trail,
            }) => {
                if !*dragged && !is_drag(*at, to) {
                    return;
                }
                let first = !std::mem::replace(dragged, true);
                trail.retain(|(then, _)| now.duration_since(*then) < Duration::from_millis(100));
                trail.push((now, to));
                let map = look_at(*from, bounds, roundness, lean);
                self.camera = map.dragged(*at, to).held(size, round);
                if first {
                    self.pointer = None;
                    self.hovered = None;
                }
                self.by_hand(cx);
            }
            Some(Press::Turn { at, from }) => {
                self.camera.bearing = normalize_bearing(*from + 0.8 * (to.x - at.x).to_f64());
                self.by_hand(cx);
            }
            _ => {}
        }
    }

    /// Lets go of the map; true when the press was no drag.
    pub(crate) fn release(&mut self, at: Point<Pixels>, now: Instant, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Some(Press::Pan { dragged, trail, .. }) = self.press.take() else {
            return false;
        };
        if !dragged {
            return true;
        }
        let since = trail
            .iter()
            .find(|(then, _)| now.duration_since(*then) < Duration::from_millis(100));
        if let Some((then, from)) = since {
            let time = now.duration_since(*then).as_secs_f32().max(0.016);
            let speed = point((at.x - from.x).as_f32() / time, (at.y - from.y).as_f32() / time);
            let fast = speed.x.hypot(speed.y);
            if fast > 60.0 {
                let held = (FASTEST / fast).min(1.0);
                self.glide = Some(Glide {
                    from: self.camera,
                    speed: point(speed.x * held, speed.y * held),
                    began: self.now(cx),
                });
            }
        }
        false
    }

    /// Zooms with the place under `at` standing still, over `seconds`.
    pub(crate) fn zoom_at(&mut self, at: Point<Pixels>, steps: f64, seconds: f64, cx: &mut Context<Self>) {
        self.by_hand(cx);
        let map = self.look(self.camera);
        let place = map.unworld(at);
        let to = Camera {
            zoom: self.bound_for().zoom + steps,
            ..self.camera
        };
        self.fly(to.held(self.bounds.size, self.is_round()), seconds, Ease::Out, cx);
        // past a globe's rim there is nothing to keep under the pointer
        self.around = map.on_earth(at).then_some((at, place));
    }

    /// Moves the view by a part of itself, as the arrow keys do.
    pub(crate) fn nudge(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.by_hand(cx);
        let from = self.bound_for();
        let to = self.look(from).pulled(by);
        self.fly(to, 0.3, Ease::Out, cx);
    }

    pub(crate) fn point_at(
        &mut self,
        at: Option<Point<Pixels>>,
        over: Option<SharedString>,
        draws: bool,
        cx: &mut Context<Self>,
    ) {
        if self.hovered != over || (draws && self.pointer != at) {
            cx.notify();
        }
        self.hovered = over;
        self.pointer = at;
    }

    /// Asks for the tiles this view lacks: on its way, those of where it is going, not of all it
    /// passes.
    pub(crate) fn ask(&mut self, basemap: &Basemap, look: &Look, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(source), Some(map)) = (basemap.source(look, &self.streets), self.projection()) {
            let there = self.look(self.bound_for().held(self.bounds.size, self.is_round()));
            let mut tiles = std::mem::take(&mut self.tiles);
            tiles.ask(&basemap.id, &source, &there, window, cx, |state| &mut state.tiles);
            tiles.turn(&basemap.id, &map, source.max_zoom(), cx, |state| &mut state.tiles);
            self.tiles = tiles;
        }
    }
}

/// Whether a press has gone far enough to be a drag.
pub(crate) fn is_drag(from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let off = to - from;
    off.x.as_f32().hypot(off.y.as_f32()) > 3.0
}

/// A view in a box, as round as the map is, or leaning as it does at that zoom.
fn look_at(camera: Camera, bounds: Bounds<Pixels>, roundness: f64, lean: Option<ZoomPitch>) -> Projection {
    let map = Projection::new(camera, bounds).round(roundness);
    lean.map_or(map, |lean| map.leaning(lean.at(camera.zoom)))
}

/// The view moved so that `place` lies under `at`.
fn kept_under(map: Projection, at: Point<Pixels>, place: (f64, f64)) -> Camera {
    if map.leans() {
        return map.brought(place, at);
    }
    let mut map = map;
    // on a globe a pull brings it near, and another nearer
    for _ in 0..if map.roundness() > 0.0 { 3 } else { 1 } {
        let next = map.pulled(at - map.world(place));
        map = Projection::new(next, map.bounds).round(map.roundness());
    }
    map.camera
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn a_glide_slows_to_a_stop() {
        let glide = Glide {
            from: Camera::new((0.0, 0.0), 3.0),
            speed: point(800.0, 0.0),
            began: 1.0,
        };
        assert_eq!(glide.at(1.0), (point(px(0.0), px(0.0)), false));
        // 800 a second less 1600 a second each second: half a second, 200 pixels
        assert_eq!(glide.at(1.5), (point(px(200.0), px(0.0)), true));
        assert_eq!(glide.at(9.0).0.x, px(200.0));
    }

    #[test]
    fn a_place_stays_under_the_pointer_as_the_map_comes_in() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(600.0), px(400.0)));
        let camera = Camera::new((60.0, 5.0), 6.0).bearing(30.0);
        let at = point(px(120.0), px(300.0));
        let place = Projection::new(camera, bounds).unworld(at);
        let closer = kept_under(Projection::new(Camera { zoom: 7.3, ..camera }, bounds), at, place);
        let there = Projection::new(closer, bounds).world(place);
        assert!((there.x - at.x).abs() < px(0.05) && (there.y - at.y).abs() < px(0.05));
    }
}

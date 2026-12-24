//! What a map keeps between frames: where it looks, what is chosen on it, and the moves under way.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Bounds, Context, EventEmitter, FocusHandle, Pixels, Point, SharedString, Window, point, px};

use crate::basemap::{Basemap, Land};
use crate::camera::{Ease, Flight, MAX_ZOOM};
use crate::coverage::readable;
use crate::geodesy::normalize_bearing;
use crate::tiles::Tiles;
use crate::{Camera, MapBounds, Position, Projection};

/// The room a fit leaves around what it frames.
pub(crate) const FIT_PAD: f32 = 24.0;
/// The deepest a fit goes by itself, so one point is not shown at street level.
const FIT_ZOOM: f64 = 14.0;
const WORLD: MapBounds = [-170.0, -56.0, 180.0, 75.0];

#[derive(Clone, Debug, PartialEq)]
pub enum MapEvent {
    /// The view changed: by the reader's own hand, or by a flight or a fit.
    Moved {
        by_hand: bool,
    },
    /// Something on the map was pressed, or nothing was.
    Selected(Option<SharedString>),
    Basemap(SharedString),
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
#[derive(Clone, Debug)]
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
    /// A tool follows it.
    Taken {
        at: Point<Pixels>,
        dragged: bool,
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

/// A map's own state, held by the app: `cx.new(|_| MapState::at((60.4, 5.3), 7.0))`.
pub struct MapState {
    epoch: Option<Instant>,
    start: Option<Camera>,
    camera: Camera,
    bounds: Bounds<Pixels>,
    /// What the app asked the map to frame, and what its parts cover.
    asked: Option<MapBounds>,
    data: Option<MapBounds>,
    /// Whether the reader, or a flight, has moved it from what it frames by itself.
    moved: bool,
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
    pub(crate) tiles: Tiles,
    pub(crate) land: Rc<Land>,
}

impl EventEmitter<MapEvent> for MapState {}

impl Default for MapState {
    fn default() -> Self {
        Self::new()
    }
}

impl MapState {
    /// A map that frames what its layers cover, or the world, until the reader moves it.
    pub fn new() -> Self {
        Self {
            epoch: None,
            start: None,
            camera: Camera::new((20.0, 0.0), 0.0),
            bounds: Bounds::default(),
            asked: None,
            data: None,
            moved: false,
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
            tiles: Tiles::default(),
            land: Rc::default(),
        }
    }

    /// A map that starts at a place.
    pub fn at(center: Position, zoom: f64) -> Self {
        Self::looking(Camera::new(center, zoom))
    }

    /// A map that starts at a view; one with a number that is none starts as [`MapState::new`] does.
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

    /// Starts with this selected.
    pub fn selecting(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Starts on this basemap, by its id.
    pub fn on_basemap(mut self, id: impl Into<SharedString>) -> Self {
        self.basemap = Some(id.into());
        self
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// The view as it was last drawn; none before it has had room.
    pub fn projection(&self) -> Option<Projection> {
        (self.bounds.size.width > px(0.0) && self.bounds.size.height > px(0.0))
            .then(|| Projection::new(self.camera, self.bounds))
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

    /// The id of the basemap chosen on the map, once one is.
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

    /// Whether the map covers the window.
    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn set_full(&mut self, full: bool, cx: &mut Context<Self>) {
        self.full = full;
        cx.notify();
    }

    /// Seconds on the map's own clock.
    pub(crate) fn now(&mut self, cx: &App) -> f64 {
        let now = cx.background_executor().now();
        now.duration_since(*self.epoch.get_or_insert(now)).as_secs_f64()
    }

    /// Goes to a place over 900 ms, and stays; to `zoom` when given.
    pub fn fly_to(&mut self, center: Position, zoom: Option<f64>, cx: &mut Context<Self>) {
        let to = Camera {
            center,
            zoom: zoom.unwrap_or(self.bound_for().zoom),
            ..self.bound_for()
        };
        self.fly(to, 0.9, Ease::InOut, cx);
    }

    /// Goes to where `bounds` fill the map, and stays; no deeper than `most`.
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

    /// Goes back to what it frames by itself, and keeps that framed from then on.
    pub fn fit(&mut self, cx: &mut Context<Self>) {
        let home = self.home();
        self.fly(home, 0.4, Ease::InOut, cx);
        self.moved = false;
    }

    /// Frames this from now on, in place of what its layers cover.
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
            Some((at, place)) => kept_under(flight.to, self.bounds, at, place),
            None => flight.to,
        }
    }

    /// Comes in, or backs out below zero, about the middle.
    pub fn zoom_by(&mut self, steps: f64, cx: &mut Context<Self>) {
        self.by_hand(cx);
        let from = self.bound_for();
        let to = Camera {
            zoom: (from.zoom + steps).clamp(0.0, MAX_ZOOM),
            ..from
        };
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
        match (self.asked.or(self.data), self.start) {
            (Some(bounds), _) => Camera::framing(bounds, self.bounds.size, FIT_PAD, FIT_ZOOM),
            (None, Some(start)) => start,
            (None, None) => Camera::framing(WORLD, self.bounds.size, 0.0, FIT_ZOOM),
        }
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
        if !self.moved && (resized || first_data) {
            self.flight = None;
            self.camera = self.home();
        }
        if let Some(flight) = self.flight {
            let (camera, landed) = flight.at(now, still);
            self.camera = camera;
            if let Some((at, place)) = self.around {
                self.camera = kept_under(camera, bounds, at, place);
            }
            if landed {
                self.flight = None;
                self.around = None;
            }
        }
        if let Some(glide) = self.glide {
            let (gone, stopped) = glide.at(now);
            self.camera = shifted(glide.from, bounds, gone);
            if stopped || still {
                self.glide = None;
            }
        }
        self.camera = self.camera.held(bounds.size);
        if self.camera != before {
            cx.emit(MapEvent::Moved { by_hand: false });
        }
        self.flight.is_some() || self.glide.is_some()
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
        let bounds = self.bounds;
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
                self.camera = shifted(*from, bounds, to - *at).held(bounds.size);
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
        let map = Projection::new(self.camera, self.bounds);
        let place = map.unworld(at);
        let to = Camera {
            zoom: (self.bound_for().zoom + steps).clamp(0.0, MAX_ZOOM),
            ..self.camera
        };
        self.fly(to, seconds, Ease::Out, cx);
        self.around = Some((at, place));
    }

    /// Moves the view by a part of itself, as the arrow keys do.
    pub(crate) fn nudge(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.by_hand(cx);
        let from = self.bound_for();
        let to = shifted(from, self.bounds, by);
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
    pub(crate) fn ask(&mut self, basemap: &Basemap, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(source), Some(map)) = (basemap.source(), self.projection()) {
            let there = Projection::new(self.bound_for().held(self.bounds.size), self.bounds);
            let mut tiles = std::mem::take(&mut self.tiles);
            tiles.ask(&basemap.id, source, &there, window, cx, |state| &mut state.tiles);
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

/// The view after the map is pulled `by` across the screen.
fn shifted(camera: Camera, bounds: Bounds<Pixels>, by: Point<Pixels>) -> Camera {
    let map = Projection::new(camera, bounds);
    Camera {
        center: map.position(bounds.center() - by),
        ..camera
    }
}

/// The view moved so that `place` lies under `at`.
fn kept_under(camera: Camera, bounds: Bounds<Pixels>, at: Point<Pixels>, place: (f64, f64)) -> Camera {
    let there = Projection::new(camera, bounds).world(place);
    shifted(camera, bounds, at - there)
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
        let closer = kept_under(Camera { zoom: 7.3, ..camera }, bounds, at, place);
        let there = Projection::new(closer, bounds).world(place);
        assert!((there.x - at.x).abs() < px(0.05) && (there.y - at.y).abs() < px(0.05));
    }
}

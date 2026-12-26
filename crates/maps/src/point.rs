//! Points on the map, as `PointLayer` of sokkel-ui.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::numbers::compact;
use sokkel_gpui::{Paint, TextRole, TextSpec, Tokens, mix_oklab};

use crate::control::Heard;
use crate::geodesy::{bounds_of, joined_bounds};
use crate::layer::Grab;
use crate::paint::{Tag, circle, disc, glow};
use crate::scale::no_data_point;
use crate::track::{Cluster, gather};
use crate::zone::small;
use crate::{
    ColorScale, Drawn, MapBounds, MapColor, MapFeature, MapFrame, MapHit, MapPart, MapPress, MapStop, Position,
    PressPhase, Projection, TrackCluster, TrackMark,
};

/// Sets the size of points from the `size` of their features. The radius uses the square root, so
/// that the area of a point grows with the value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointSize {
    /// The values for the smallest and the largest point.
    pub domain: (f64, f64),
    /// The radii of the smallest and the largest point.
    pub range: (f32, f32),
}

impl PointSize {
    pub fn new(least: f64, most: f64) -> Self {
        Self {
            domain: (least, most),
            range: (3.0, 14.0),
        }
    }

    fn radius(&self, size: Option<f64>) -> f32 {
        let root = |at: f64| at.max(0.0).sqrt();
        let (low, high) = (root(self.domain.0), root(self.domain.1));
        if !low.is_finite() || !high.is_finite() || low == high {
            return self.range.1;
        }
        let size = size.filter(|size| size.is_finite()).unwrap_or(0.0);
        let share = ((root(size) - low) / (high - low)).clamp(0.0, 1.0) as f32;
        self.range.0 + (self.range.1 - self.range.0) * share
    }
}

/// How far a point answers the pointer past its edge.
const REACH: f32 = 4.0;
/// The room a name keeps clear on each side, across and down.
const NAME_ROOM: (f32, f32) = (8.0, 2.5);

/// How far an arrow key moves a point, and with Shift, on the screen.
const NUDGE: (f32, f32) = (4.0, 24.0);

/// The new position of a moved point.
#[derive(Clone, Debug, PartialEq)]
pub struct PointMoved {
    pub id: SharedString,
    pub at: Position,
}

/// The points moved by hand, kept for as long as the layer is given the same ones, and the one held.
#[derive(Default)]
struct Moves {
    of: Rc<[MapFeature]>,
    at: HashMap<SharedString, Position>,
    held: Option<HeldPoint>,
}

/// A point under the hand.
struct HeldPoint {
    id: SharedString,
    from: Position,
    /// Where it was taken, from its middle.
    off: Point<Pixels>,
}

impl Moves {
    /// Follows a press on the point `id`, which stood at `from`; where it was let go of.
    fn follow(&mut self, press: &MapPress, id: &SharedString, from: Position, map: &Projection) -> Option<PointMoved> {
        if press.phase == PressPhase::Start {
            let (id, off) = (id.clone(), map.at(from) - press.at);
            self.held = Some(HeldPoint { id, from, off });
            return None;
        }
        let held = self.held.as_ref()?;
        if press.dragged {
            let at = map.position(press.at + held.off);
            self.at.insert(held.id.clone(), at);
        }
        if press.phase != PressPhase::End {
            return None;
        }
        let held = self.held.take()?;
        let at = *self.at.get(&held.id)?;
        (press.dragged && at != held.from).then_some(PointMoved { id: held.id, at })
    }

    /// Puts the held point back; false where none is.
    fn put_back(&mut self) -> bool {
        let held = self.held.take();
        if let Some(HeldPoint { id, from, .. }) = &held {
            self.at.insert(id.clone(), *from);
        }
        held.is_some()
    }
}

type Movable = Rc<dyn Fn(&MapFeature) -> bool>;

/// Points on the map, in one color or in the colors of their values in a scale. Each has a ring in
/// the card color, so that points near each other stay separate. The largest are drawn first. A
/// press on a point selects it.
#[derive(Clone)]
pub struct PointLayer {
    points: Rc<[MapFeature]>,
    scale: Option<ColorScale>,
    color: MapColor,
    radius: f32,
    size: Option<PointSize>,
    shape: TrackMark,
    cluster: Option<TrackCluster>,
    glow: bool,
    labels: bool,
    opacity: f32,
    visible: bool,
    interactive: bool,
    highlighted: HashSet<SharedString>,
    movable: Option<Movable>,
    moved: Option<Heard<PointMoved>>,
}

impl PointLayer {
    pub fn new(points: impl Into<Rc<[MapFeature]>>) -> Self {
        Self {
            points: points.into(),
            scale: None,
            color: "chart-2".into(),
            radius: 5.0,
            size: None,
            shape: TrackMark::Circle,
            cluster: None,
            glow: false,
            labels: false,
            opacity: 1.0,
            visible: true,
            interactive: true,
            highlighted: HashSet::new(),
            movable: None,
            moved: None,
        }
    }

    /// The color scale for the value of each point.
    pub fn scale(mut self, scale: ColorScale) -> Self {
        self.scale = Some(scale);
        self
    }

    /// The color of the points without a scale.
    pub fn color(mut self, color: impl Into<MapColor>) -> Self {
        self.color = color.into();
        self
    }

    /// The radius of the points without a size.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn size(mut self, size: PointSize) -> Self {
        self.size = Some(size);
        self
    }

    /// Draws the points as squares or diamonds that look as large as the circles.
    pub fn shape(mut self, shape: TrackMark) -> Self {
        self.shape = shape;
        self
    }

    /// Combines points near each other into counts. A press on a count zooms in.
    pub fn cluster(mut self, cluster: impl Into<Option<TrackCluster>>) -> Self {
        self.cluster = cluster.into();
        self
    }

    /// Draws each point as a light, for a dark background.
    pub fn glow(mut self, glow: bool) -> Self {
        self.glow = glow;
        self
    }

    /// Shows the name of each point beside it when there is room. The names of the selected point
    /// and of the point below the pointer always show.
    pub fn labels(mut self, labels: bool) -> Self {
        self.labels = labels;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Whether the points react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// The points with the middle emphasis, between the selected point and the others, such as the
    /// points of a chosen area.
    pub fn highlighted(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.highlighted = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Lets the user move every point, unless the points are combined into counts.
    ///
    /// The user moves a point with the pointer, and Escape puts it back. The arrow keys move the
    /// selected point, and with Shift they move it farther. A point stays in its new position until
    /// the layer gets other points.
    pub fn draggable(mut self, draggable: bool) -> Self {
        self.movable = draggable.then(|| Rc::new(|_: &MapFeature| true) as Movable);
        self
    }

    /// [`Self::draggable`] for the points for which the function returns true.
    pub fn draggable_where(mut self, movable: impl Fn(&MapFeature) -> bool + 'static) -> Self {
        self.movable = Some(Rc::new(movable));
        self
    }

    /// Called with a moved point and its new position, when the user releases it.
    pub fn on_position_change(mut self, moved: impl Fn(&PointMoved, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    fn moves(&self, one: &MapFeature) -> bool {
        self.interactive
            && self.cluster.is_none()
            && one.points.len() == 1
            && self.movable.as_ref().is_some_and(|movable| movable(one))
    }

    fn radius_of(&self, one: &MapFeature) -> f32 {
        self.size.map_or(self.radius, |size| size.radius(one.size))
    }

    fn fill(&self, one: &MapFeature, t: &Tokens) -> Hsla {
        match &self.scale {
            Some(scale) => scale
                .color_of(&one.value)
                .map_or_else(|| no_data_point(t), |color| color.resolve(t)),
            None => self.color.resolve(t),
        }
    }
}

/// A point on the screen.
struct Laid {
    /// Whether it is under the hand.
    up: bool,
    nth: usize,
    from: Position,
    at: Point<Pixels>,
    radius: f32,
    fill: Hsla,
    ring: (f32, Hsla),
    /// How strong its light is, when it is one.
    light: f32,
}

/// The radius of a count.
fn count_radius(count: usize) -> f32 {
    match count {
        0..10 => 11.0,
        10..50 => 14.0,
        50..150 => 17.0,
        _ => 21.0,
    }
}

impl MapPart for PointLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let map = frame.map;
        let moves = self.movable.is_some().then(|| {
            let moves = window.use_keyed_state("moves", cx, |_, _| Moves::default());
            moves.update(cx, |moves, _| {
                if !Rc::ptr_eq(&moves.of, &self.points) && moves.of != self.points {
                    moves.at.clear();
                }
                moves.of = self.points.clone();
            });
            moves
        });
        let (put, lifted) = moves.as_ref().map_or_else(Default::default, |moves| {
            let moves = moves.read(cx);
            (moves.at.clone(), moves.held.as_ref().map(|held| held.id.clone()))
        });
        let place = |one: &MapFeature| put.get(&one.id).or(one.points.first()).copied();
        let selected = |one: &MapFeature| frame.is_selected(&one.id, one.group.as_ref());
        let hovered = |one: &MapFeature| self.interactive && frame.is_hovered(&one.id);
        let nudged = self.points.iter().find(|one| selected(one) && self.moves(one));
        let nudged = nudged.and_then(|one| Some((one.id.clone(), place(one)?)));
        let mut laid: Vec<Laid> = Vec::new();
        for (nth, one) in self.points.iter().enumerate() {
            let (chosen, over, lit) = (selected(one), hovered(one), self.highlighted.contains(&one.id));
            let grown = if chosen {
                2.5
            } else if over {
                1.5
            } else {
                0.0
            };
            let up = lifted.as_ref() == Some(&one.id);
            let grown = if up { grown + 2.0 } else { grown };
            let plain = self.scale.is_none() || self.glow;
            let mark = if chosen { "map-selection" } else { "map-highlight" };
            let fill = if plain && (chosen || lit) {
                t.color(mark)
            } else {
                self.fill(one, &t)
            };
            let ring = match (plain, chosen, lit) {
                (true, true, _) => (2.0, t.color("card")),
                (false, true, _) => (2.5, t.color(mark)),
                (false, _, true) => (2.0, t.color(mark)),
                _ => (1.25, t.color("card")),
            };
            let points = put.get(&one.id).map_or(one.points.as_slice(), std::slice::from_ref);
            for &from in points.iter().filter(|at| map.sees(**at)) {
                laid.push(Laid {
                    up,
                    nth,
                    from,
                    at: map.at(from),
                    radius: self.radius_of(one) + grown,
                    fill,
                    ring,
                    light: if chosen {
                        0.75
                    } else if over {
                        0.65
                    } else {
                        0.42
                    },
                });
            }
        }
        // the largest first, so a small one over it can be seen and pressed
        let weight = |one: &Laid| self.points[one.nth].size.unwrap_or(f64::MIN);
        laid.sort_by(|a, b| weight(b).total_cmp(&weight(a)));

        let clusters: Vec<Cluster> = match self.cluster {
            Some(cluster) if map.camera.zoom <= cluster.max_zoom => {
                gather(&laid.iter().map(|one| one.at).collect::<Vec<_>>(), cluster.radius)
            }
            _ => Vec::new(),
        };
        let gathered: HashSet<usize> = clusters.iter().flat_map(|one| one.members.iter().copied()).collect();
        let counts: Vec<(SharedString, Point<Pixels>, f32, Option<MapBounds>, String)> = clusters
            .iter()
            .map(|cluster| {
                let first = &self.points[laid[cluster.members[0]].nth].id;
                (
                    format!("cluster-{first}").into(),
                    cluster.center,
                    count_radius(cluster.members.len()),
                    bounds_of(cluster.members.iter().map(|&i| laid[i].from)),
                    compact(cluster.members.len() as f64, cx),
                )
            })
            .collect();
        let mut nth = 0;
        laid.retain(|_| {
            nth += 1;
            !gathered.contains(&(nth - 1))
        });
        let near = map.bounds.dilate(px(60.0));
        laid.retain(|one| near.contains(&one.at));

        let mut tags: Vec<(Tag, Bounds<Pixels>)> = Vec::new();
        for (_, center, _, _, count) in &counts {
            let look = Paint {
                ink: Some(t.color("card")),
                ..Paint::default()
            };
            let tag = Tag::new(count.clone(), small(&t), look, &t, window);
            let place = tag.centered(*center);
            tags.push((tag, place));
        }
        if self.labels {
            let must = |one: &MapFeature| selected(one) || hovered(one);
            let mut named: Vec<(&MapFeature, Point<Pixels>, bool, bool)> = laid
                .iter()
                .map(|one| (&self.points[one.nth], one.at))
                .map(|(one, at)| (one, at, must(one), selected(one)))
                .collect();
            named.sort_by_key(|(_, _, must, _)| !must);
            let mut places = Vec::new();
            for (one, at, must, chosen) in named {
                let Some(name) = one.label.clone().filter(|name| !name.is_empty()) else {
                    continue;
                };
                let look = Paint {
                    ground: Some(t.color_at("card", if must { 1.0 } else { 0.8 })),
                    ink: Some(t.color("foreground")),
                    ring: chosen.then(|| (t.color("map-selection"), px(1.0))),
                    ..Paint::default()
                };
                let role = if must { small(&t) } else { t.role(TextRole::TwoXs) };
                let spec = TextSpec {
                    line_height: (role.size * 1.25).round(),
                    ..role
                };
                let tag = Tag::new(name, spec, look, &t, window);
                let size = tag.size();
                let beside = self.radius_of(one).round() + 5.0;
                places.push((Bounds::new(at + point(px(beside), -size.height / 2.0), size), tag, must));
            }
            for (place, tag, must) in places {
                let ends_on_earth = map.on_earth(place.top_right()) && map.on_earth(place.bottom_right());
                let room = place.dilate(px(NAME_ROOM.1));
                let room = Bounds::from_corners(
                    room.origin - point(px(NAME_ROOM.0 - NAME_ROOM.1), px(0.0)),
                    room.bottom_right() + point(px(NAME_ROOM.0 - NAME_ROOM.1), px(0.0)),
                );
                if (must || ends_on_earth) && frame.take(room, must) {
                    tags.push((tag, place));
                }
            }
        }

        let follow = |one: &MapFeature, from: Position| -> Option<Grab> {
            let moves = moves.as_ref().filter(|_| self.moves(one))?.clone();
            let (id, tell) = (one.id.clone(), self.moved.clone());
            Some(Rc::new(move |press, window, cx| {
                let moved = moves.update(cx, |moves, cx| {
                    cx.notify();
                    moves.follow(press, &id, from, &map)
                });
                if let (Some(moved), Some(tell)) = (moved, &tell) {
                    tell(&moved, window, cx);
                }
            }))
        };
        let hits: Vec<_> = laid
            .iter()
            .map(|one| {
                let of = &self.points[one.nth];
                let follow = follow(of, one.from);
                (of.id.clone(), of.group.clone(), follow, one.at, one.radius)
            })
            .collect();
        let keys = moves.clone().map(|moves| {
            let tell = self.moved.clone();
            move |key: &str, window: &mut Window, cx: &mut App| {
                if key == "escape" {
                    return moves.update(cx, |moves, cx| {
                        cx.notify();
                        moves.put_back()
                    });
                }
                let held = window.modifiers();
                let (Some((id, from)), false) = (&nudged, held.control || held.platform || held.alt) else {
                    return false;
                };
                let step = px(if held.shift { NUDGE.1 } else { NUDGE.0 });
                let by = match key {
                    "left" => point(-step, px(0.0)),
                    "right" => point(step, px(0.0)),
                    "up" => point(px(0.0), -step),
                    "down" => point(px(0.0), step),
                    _ => return false,
                };
                let (id, at) = (id.clone(), map.position(map.at(*from) + by));
                moves.update(cx, |moves, cx| {
                    moves.at.insert(id.clone(), at);
                    cx.notify();
                });
                if let Some(tell) = &tell {
                    tell(&PointMoved { id, at }, window, cx);
                }
                true
            }
        });
        let stops: Vec<_> = laid
            .iter()
            .map(|one| (&self.points[one.nth], one.at))
            .map(|(one, at)| MapStop {
                id: one.id.clone(),
                name: one.label.clone().unwrap_or_else(|| one.id.clone()),
                at,
            })
            .chain(counts.iter().map(|(id, at, .., count)| MapStop {
                id: id.clone(),
                name: count.clone().into(),
                at: *at,
            }))
            .collect();
        let bubbles: Vec<_> = counts.iter().map(|(_, at, radius, ..)| (*at, *radius)).collect();
        let (interactive, opacity, lit, shape) = (self.interactive, self.opacity, self.glow, self.shape);
        let deepest = self.cluster.map_or(0.0, |cluster| cluster.max_zoom + 1.0);
        let state = frame.state.clone();
        let drawn = Drawn::new()
            .ink(move |brush| {
                for one in laid.iter().filter(|_| lit) {
                    glow(one.at, one.radius * 3.4, one.fill.opacity(one.light * opacity), brush);
                }
                for one in &laid {
                    if lit {
                        let core = mix_oklab(one.fill, t.color("globe-star"), 0.45);
                        disc(one.at, one.radius, core.opacity(0.95 * opacity), brush);
                        continue;
                    }
                    if one.up {
                        // the darker ink of the scheme, a little below what is held up
                        let ink = t.color(if t.dark { "background" } else { "foreground" });
                        let under = one.at + point(px(0.0), px(5.0));
                        glow(under, one.radius + 3.0, ink.opacity(0.5 * opacity), brush);
                    }
                    let (width, ring) = one.ring;
                    if shape == TrackMark::Circle {
                        disc(one.at, one.radius, one.fill.opacity(0.95 * opacity), brush);
                        circle(one.at, one.radius + width / 2.0, width, ring.opacity(opacity), brush);
                    } else {
                        shape.paint(one.at, one.radius + width, ring.opacity(opacity), brush);
                        shape.paint(one.at, one.radius, one.fill.opacity(opacity), brush);
                    }
                }
                let ground = mix_oklab(t.color("foreground"), t.color("card"), 0.78);
                for (at, radius) in bubbles {
                    disc(at, radius + 2.0, t.color_at("card", opacity), brush);
                    disc(at, radius, ground.opacity(opacity), brush);
                }
            })
            .over(move |window, cx| {
                for (tag, place) in tags {
                    tag.paint(place, 1.0, window, cx);
                }
            });
        if !interactive {
            return drawn;
        }
        let drawn = match keys {
            Some(keys) => drawn.keys(keys),
            None => drawn,
        };
        drawn.stops(stops).hit(move |at| {
            let away = |from: Point<Pixels>| (from - at).magnitude() as f32;
            let count = counts
                .iter()
                .find(|(_, center, radius, ..)| away(*center) <= radius + 2.0);
            if let Some((id, _, _, Some(bounds), _)) = count {
                let (state, bounds) = (state.clone(), *bounds);
                return Some(MapHit::new(id.clone()).act(move |_, cx| {
                    state.update(cx, |state, cx| state.frame(bounds, 48.0, deepest, cx));
                }));
            }
            // the one drawn on top, then the nearest whose edge is within reach
            let inside = hits.iter().rev().find(|(.., place, radius)| away(*place) <= *radius);
            let near = || {
                let past = |(.., place, radius): &&(_, _, _, Point<Pixels>, f32)| away(*place) - radius;
                let near = hits.iter().filter(|one| past(one) <= REACH);
                near.min_by(|a, b| past(a).total_cmp(&past(b)))
            };
            let (id, group, follow, ..) = inside.or_else(near)?;
            Some(MapHit {
                grab: follow.clone(),
                ..MapHit::new(id.clone()).group(group.clone())
            })
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        let points = self.points.iter().flat_map(|one| &one.points);
        joined_bounds(points.map(|(lat, lon)| [*lon, *lat, *lon, *lat]))
    }

    fn unreadable(&self) -> usize {
        self.points.iter().filter(|one| one.points.is_empty()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_points_area_grows_with_its_size() {
        let size = PointSize::new(0.0, 100.0);
        assert_eq!(size.radius(Some(0.0)), 3.0);
        assert_eq!(size.radius(Some(25.0)), 8.5);
        assert_eq!([size.radius(Some(400.0)), size.radius(None)], [14.0, 3.0]);
        assert_eq!(PointSize::new(5.0, 5.0).radius(Some(5.0)), 14.0);
        assert_eq!(size.radius(Some(f64::NAN)), 3.0);
    }
}

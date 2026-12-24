//! Places on the map, as sokkel-ui's `PointLayer` draws them.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::numbers::compact_number;
use sokkel_gpui::{Paint, TextRole, TextSpec, Tokens, mix_oklab};

use crate::geodesy::{bounds_of, joined_bounds};
use crate::paint::{Tag, circle, disc, glow};
use crate::scale::no_data_point;
use crate::track::{Cluster, gather};
use crate::zone::small;
use crate::{
    ColorScale, Drawn, MapBounds, MapColor, MapFeature, MapFrame, MapHit, MapPart, MapStop, Position, TrackCluster,
    TrackMark,
};

/// Sizes points by what their features' `size` says: its square root, so a point's area grows with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointSize {
    /// The sizes the least and the largest point stand for.
    pub domain: (f64, f64),
    /// The radii those two are drawn at.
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

/// Points on the map, in one color or their values' under a scale, ringed in the card so neighbors
/// stay apart; the largest are drawn first. A press on one selects it.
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
        }
    }

    /// The color of each point's value.
    pub fn scale(mut self, scale: ColorScale) -> Self {
        self.scale = Some(scale);
        self
    }

    /// The points' color without a scale.
    pub fn color(mut self, color: impl Into<MapColor>) -> Self {
        self.color = color.into();
        self
    }

    /// The radius without a size.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn size(mut self, size: PointSize) -> Self {
        self.size = Some(size);
        self
    }

    /// Drawn as squares or diamonds, as large to the eye as the circles.
    pub fn shape(mut self, shape: TrackMark) -> Self {
        self.shape = shape;
        self
    }

    /// Gathers nearby points into counts, which a press comes in on.
    pub fn cluster(mut self, cluster: impl Into<Option<TrackCluster>>) -> Self {
        self.cluster = cluster.into();
        self
    }

    /// Draws each as a light, for a dark ground.
    pub fn glow(mut self, glow: bool) -> Self {
        self.glow = glow;
        self
    }

    /// Writes each point's name beside it where it has room; the selected one's always, and the one's
    /// under the pointer.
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

    /// Whether points answer the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// The points to draw between the selected one and the rest, such as those of a chosen area.
    pub fn highlighted(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.highlighted = ids.into_iter().map(Into::into).collect();
        self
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
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, _: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let map = frame.map;
        let selected = |one: &MapFeature| frame.is_selected(&one.id, one.group.as_ref());
        let hovered = |one: &MapFeature| self.interactive && frame.is_hovered(&one.id);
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
            for &from in one.points.iter().filter(|at| map.sees(**at)) {
                laid.push(Laid {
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
                    compact_number(cluster.members.len() as f64),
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
                if must || ends_on_earth {
                    if frame.take(room, must) {
                        tags.push((tag, place));
                    }
                }
            }
        }

        let hits: Vec<_> = laid
            .iter()
            .map(|one| {
                let of = &self.points[one.nth];
                (of.id.clone(), of.group.clone(), one.at, one.radius)
            })
            .collect();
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
                let past = |(.., place, radius): &&(_, _, Point<Pixels>, f32)| away(*place) - radius;
                let near = hits.iter().filter(|one| past(one) <= REACH);
                near.min_by(|a, b| past(a).total_cmp(&past(b)))
            };
            let (id, group, ..) = inside.or_else(near)?;
            Some(MapHit::new(id.clone()).group(group.clone()))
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

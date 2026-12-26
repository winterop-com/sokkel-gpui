//! Areas on a map (sokkel-design `parts/zone-layer`).

use std::rc::Rc;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, point, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{TextRole, TextSpec, Tokens};

use crate::geodesy::{joined_bounds, shape_bounds, unbroken, wrap_longitude};
use crate::paint::{Sketch, Stroke, Tag, closed, distance_to, holds, lines, shape};
use crate::tone::ToneColors;
use crate::{Drawn, LabelRank, MapBounds, MapFrame, MapHit, MapPart, MapStop, MapTone, Position};

/// The look of the inside of a zone: a light tint of its tone, diagonal lines in its tone, or
/// nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneFill {
    #[default]
    Solid,
    Hatched,
    None,
}

/// The look of the edge of a zone: a line, or a dashed line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneEdge {
    #[default]
    Solid,
    Dashed,
}

/// One area on the map: restricted water, a patrol box, an exercise area.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// The id of the zone. It is unique among the zones of the layer, and the selection of the map
    /// uses it.
    pub id: SharedString,
    /// The polygons. Each is its outline and then its holes, as latitude and longitude.
    pub polygons: Vec<Vec<Vec<Position>>>,
    pub tone: MapTone,
    /// The look of the inside and the edge of the zone, in place of that of the layer.
    pub fill: Option<ZoneFill>,
    pub edge: Option<ZoneEdge>,
    /// The text at the middle of the zone.
    pub label: Option<SharedString>,
    /// The id of the thing that the zone is a part of. All things with the same id are selected
    /// together.
    pub group: Option<SharedString>,
}

impl Zone {
    /// A zone inside one outline of positions (latitude, longitude), which can be closed or open.
    pub fn new(id: impl Into<SharedString>, outline: impl IntoIterator<Item = Position>) -> Self {
        Self::polygons(id, vec![vec![outline.into_iter().collect()]])
    }

    /// A zone of polygons. Each is its outline and then its holes, as in a GeoJSON multipolygon.
    pub fn polygons(id: impl Into<SharedString>, polygons: Vec<Vec<Vec<Position>>>) -> Self {
        Self {
            id: id.into(),
            polygons,
            tone: MapTone::Plain,
            fill: None,
            edge: None,
            label: None,
            group: None,
        }
    }

    /// A zone from a GeoJSON polygon or multipolygon geometry. As in GeoJSON, the longitude is
    /// first in its positions. It is `None` for any other geometry.
    pub fn from_geojson(id: impl Into<SharedString>, geometry: &serde_json::Value) -> Option<Self> {
        let ring = |value: &serde_json::Value| -> Option<Vec<Position>> {
            value
                .as_array()?
                .iter()
                .map(|p| Some((p.get(1)?.as_f64()?, p.get(0)?.as_f64()?)))
                .collect()
        };
        let polygon =
            |value: &serde_json::Value| -> Option<Vec<Vec<Position>>> { value.as_array()?.iter().map(ring).collect() };
        let coordinates = &geometry["coordinates"];
        let polygons = match geometry["type"].as_str()? {
            "Polygon" => vec![polygon(coordinates)?],
            "MultiPolygon" => coordinates.as_array()?.iter().map(polygon).collect::<Option<_>>()?,
            _ => return None,
        };
        Some(Self::polygons(id, polygons))
    }

    pub fn tone(mut self, tone: MapTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn fill(mut self, fill: ZoneFill) -> Self {
        self.fill = Some(fill);
        self
    }

    pub fn edge(mut self, edge: ZoneEdge) -> Self {
        self.edge = Some(edge);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Its polygons as it can draw them: each ring of at least three positions it can read, open, its
    /// longitudes running on past 180. A polygon whose outline cannot be read is left out, and a hole
    /// that cannot is filled.
    fn readable(&self) -> Vec<Vec<Vec<Position>>> {
        let ring = |ring: &Vec<Position>, near: Option<f64>| -> Option<Vec<Position>> {
            let mut read: Vec<Position> = ring
                .iter()
                .copied()
                .filter(|(lat, lon)| lon.is_finite() && lat.is_finite() && lat.abs() <= 90.0)
                .collect();
            if read.len() > 1 && read.first() == read.last() {
                read.pop();
            }
            unbroken(&mut read, near);
            (read.len() >= 3).then_some(read)
        };
        self.polygons
            .iter()
            .filter_map(|rings| {
                let outline = ring(rings.first()?, None)?;
                let near = Some(outline[0].1);
                let holes = rings[1..].iter().filter_map(|hole| ring(hole, near));
                Some(std::iter::once(outline.clone()).chain(holes).collect())
            })
            .collect()
    }

    /// The position of the label: the middle of the area inside the outline, or of the largest
    /// part.
    pub fn center(&self) -> Option<Position> {
        self.readable()
            .iter()
            .map(|rings| centroid(&rings[0]))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, (lat, lon))| (lat, if lon.abs() <= 180.0 { lon } else { wrap_longitude(lon) }))
    }
}

/// A ring's area in square degrees and its centroid, by the shoelace formula; the mean of its
/// positions when it has no area.
pub(crate) fn centroid(ring: &[Position]) -> (f64, Position) {
    let n = ring.len();
    let (mut twice, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (ring[i], ring[(i + 1) % n]);
        let cross = x0 * y1 - x1 * y0;
        twice += cross;
        x += (x0 + x1) * cross;
        y += (y0 + y1) * cross;
    }
    if twice.abs() < 1e-12 {
        let (sx, sy) = ring
            .iter()
            .fold((0.0, 0.0), |(sx, sy), (lon, lat)| (sx + lon, sy + lat));
        return (0.0, (sx / n as f64, sy / n as f64));
    }
    ((twice / 2.0).abs(), (x / (3.0 * twice), y / (3.0 * twice)))
}

/// Areas on the map, each in its tone. The inside is a light tint, diagonal lines or nothing, and
/// the edge is solid or dashed. The label is at the middle, unless it would cover another label. A
/// press inside a zone selects it.
#[derive(Clone, Debug)]
pub struct ZoneLayer {
    zones: Rc<[Zone]>,
    fill: ZoneFill,
    edge: ZoneEdge,
    labels: bool,
    colors: ToneColors,
    opacity: f32,
    visible: bool,
    interactive: bool,
    glow: bool,
}

/// How much of its tone a zone's wash carries at rest, under the pointer and selected; and its lines.
const SOLID: [f32; 3] = [0.18, 0.24, 0.3];
const HATCHED: [f32; 3] = [0.7, 0.95, 1.0];

impl ZoneLayer {
    pub fn new(zones: impl IntoIterator<Item = Zone>) -> Self {
        Self {
            zones: zones.into_iter().collect(),
            fill: ZoneFill::Solid,
            edge: ZoneEdge::Solid,
            labels: true,
            colors: ToneColors::default(),
            opacity: 1.0,
            visible: true,
            interactive: true,
            glow: false,
        }
    }

    /// The look of the inside of each zone, unless the zone sets it.
    pub fn fill(mut self, fill: ZoneFill) -> Self {
        self.fill = fill;
        self
    }

    /// The look of the edge of each zone, unless the zone sets it.
    pub fn edge(mut self, edge: ZoneEdge) -> Self {
        self.edge = edge;
        self
    }

    pub fn labels(mut self, labels: bool) -> Self {
        self.labels = labels;
        self
    }

    /// Draws `tone` in `color` in place of its own color.
    pub fn color(mut self, tone: MapTone, color: Hsla) -> Self {
        self.colors.set(tone, color);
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

    /// Whether the zones react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Whether each zone has a soft line in its tone directly outside its edge.
    pub fn glow(mut self, glow: bool) -> Self {
        self.glow = glow;
        self
    }
}

/// A zone's rings on the screen, the outline first, one polygon after another, and its edges.
struct Laid {
    polygons: Vec<Vec<Ring>>,
    edges: Vec<Ring>,
    /// Whether its middle shows.
    shows: bool,
    middle: Point<Pixels>,
}

type Ring = Vec<Point<Pixels>>;

impl MapPart for ZoneLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, _: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let view = frame.map.bounds;
        let laid: Vec<(Zone, Laid)> = self
            .zones
            .iter()
            .filter_map(|zone| {
                let near = zone.center()?;
                let readable = zone.readable();
                let polygons: Vec<Vec<Ring>> = readable
                    .iter()
                    .map(|rings| rings.iter().map(|ring| frame.map.ring(ring, near.1)).collect())
                    .filter(|rings: &Vec<Ring>| !rings[0].is_empty())
                    .collect();
                if polygons.is_empty() {
                    return None;
                }
                let edges = readable.into_iter().flatten().flat_map(|mut ring| {
                    ring.extend(ring.first().copied());
                    frame.map.line(&ring, near.1)
                });
                let laid = Laid {
                    polygons,
                    edges: edges.collect(),
                    middle: frame.map.at_near(near, near.1),
                    shows: frame.map.sees(near),
                };
                Some((zone.clone(), laid))
            })
            .collect();

        let mut paths: Vec<(Sketch, Hsla)> = Vec::new();
        let mut add = |path: Option<Sketch>, color: Hsla| paths.extend(path.map(|path| (path, color)));
        let state = |zone: &Zone| {
            if frame.is_selected(&zone.id, zone.group.as_ref()) {
                2
            } else {
                usize::from(self.interactive && frame.is_hovered(&zone.id))
            }
        };
        for (zone, at) in &laid {
            let tone = self.colors.color(&t, zone.tone);
            for rings in &at.polygons {
                match zone.fill.unwrap_or(self.fill) {
                    ZoneFill::Solid => add(
                        shape(rings.iter().map(Vec::as_slice), view),
                        tone.opacity(SOLID[state(zone)] * self.opacity),
                    ),
                    ZoneFill::Hatched => {
                        let hatch = hatch(rings, view);
                        add(
                            lines(hatch.iter().map(Vec::as_slice), Stroke::new(1.0), view),
                            tone.opacity(HATCHED[state(zone)] * self.opacity),
                        );
                    }
                    ZoneFill::None => {}
                }
            }
        }
        if self.glow {
            for (zone, at) in &laid {
                let tone = self.colors.color(&t, zone.tone);
                for rings in &at.polygons {
                    // away from the outline, and into the holes
                    let outside: Vec<Ring> = rings
                        .iter()
                        .enumerate()
                        .map(|(i, ring)| closed(&outset(ring, 5.0, i == 0)))
                        .collect();
                    // faint lines on each other, so it is strongest along its middle
                    for step in 0..9 {
                        let stroke = Stroke::new(18.0 - 2.0 * step as f32);
                        add(
                            lines(outside.iter().map(Vec::as_slice), stroke, view),
                            tone.opacity(0.066 * self.opacity),
                        );
                    }
                }
            }
        }
        for (zone, at) in &laid {
            let state = state(zone);
            let color = if state == 2 {
                t.color("map-selection")
            } else {
                self.colors.color(&t, zone.tone)
            };
            let edge = |stroke| lines(at.edges.iter().map(Vec::as_slice), stroke, view);
            if state == 2 {
                add(edge(Stroke::new(5.0).round()), t.color("card").opacity(self.opacity));
            }
            let dashed = zone.edge.unwrap_or(self.edge) == ZoneEdge::Dashed;
            let stroke = Stroke::new([1.5, 2.0, 2.5][state]);
            let stroke = if dashed {
                stroke.dash([3.0, 2.0])
            } else {
                stroke.round()
            };
            add(edge(stroke), color.opacity(self.opacity));
        }

        let mut tags: Vec<(Tag, Bounds<Pixels>)> = Vec::new();
        if self.labels {
            let chosen = |zone: &Zone| frame.is_selected(&zone.id, zone.group.as_ref());
            let mut named: Vec<(SharedString, Point<Pixels>, bool)> = laid
                .iter()
                .filter(|(_, at)| at.shows)
                .filter_map(|(zone, at)| Some((zone.label.clone()?, at.middle, chosen(zone))))
                .filter(|(label, middle, _)| !label.is_empty() && view.contains(middle))
                .collect();
            named.sort_by_key(|(.., chosen)| !chosen);
            for (label, middle, chosen) in named {
                let look = t.paint(if chosen {
                    "zone-layer.base.selected.label"
                } else {
                    "zone-layer.base.rest.label"
                });
                let tag = Tag::new(label, small(&t), look, &t, window);
                let place = tag.centered(middle);
                if frame.take(place, chosen) {
                    tags.push((tag, place));
                }
            }
        }

        let opacity = self.opacity;
        let drawn = Drawn::new()
            .ink(move |brush| {
                for (path, color) in paths {
                    brush.sketch(path, color);
                }
            })
            .over(move |window, cx| {
                for (tag, place) in tags {
                    tag.paint(place, opacity, window, cx);
                }
            });
        if !self.interactive {
            return drawn;
        }
        let stops: Vec<_> = laid
            .iter()
            .filter(|(_, at)| at.shows)
            .map(|(zone, at)| MapStop {
                id: zone.id.clone(),
                name: zone.label.clone().unwrap_or_else(|| zone.id.clone()),
                at: at.middle,
            })
            .collect();
        drawn.stops(stops).hit(move |at| {
            let over = laid.iter().rev().find(|(_, laid)| {
                laid.polygons
                    .iter()
                    .any(|rings| holds(rings, at) || rings.iter().any(|ring| distance_to(&closed(ring), at) <= 2.0))
            });
            over.map(|(zone, _)| MapHit::new(zone.id.clone()).group(zone.group.clone()))
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        let outlines = self.zones.iter().flat_map(|zone| zone.readable());
        joined_bounds(outlines.filter_map(|rings| shape_bounds(rings.into_iter().next()?)))
    }

    fn rank(&self) -> LabelRank {
        LabelRank::Zone
    }
}

/// The text of a name on the map.
pub(crate) fn small(t: &Tokens) -> TextSpec {
    TextSpec {
        weight: 450.0,
        ..t.role(TextRole::TwoXs)
    }
}

/// Lines 6 apart rising to the right inside some rings. They hang from the outline's first point, so
/// they move with the map.
pub(crate) fn hatch(rings: &[Ring], view: Bounds<Pixels>) -> Vec<Ring> {
    const APART: f32 = 6.0 * std::f32::consts::SQRT_2;
    let Some(anchor) = rings.first().and_then(|ring| ring.first()) else {
        return Vec::new();
    };
    // a line is where x and y sum to the same; along it, x tells how far
    let sum = |at: &Point<Pixels>| (at.x + at.y).as_f32();
    let (low, high) = rings.iter().flatten().fold((f32::MAX, f32::MIN), |(low, high), at| {
        (low.min(sum(at)), high.max(sum(at)))
    });
    let (low, high) = (low.max(sum(&view.origin)), high.min(sum(&view.bottom_right())));
    let from = ((low - sum(anchor)) / APART).ceil() as i64;
    let upto = ((high - sum(anchor)) / APART).floor() as i64;
    let mut all = Vec::new();
    for step in from..=upto {
        let at = sum(anchor) + step as f32 * APART;
        let mut crossings: Vec<f32> = Vec::new();
        for ring in rings {
            for (i, a) in ring.iter().enumerate() {
                let b = &ring[(i + 1) % ring.len()];
                let (from, upto) = (sum(a), sum(b));
                if (from > at) != (upto > at) {
                    crossings.push((a.x + (b.x - a.x) * ((at - from) / (upto - from))).as_f32());
                }
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            all.push(vec![
                point(px(pair[0]), px(at - pair[0])),
                point(px(pair[1]), px(at - pair[1])),
            ]);
        }
    }
    all
}

/// A ring moved `by` off itself, outward or inward, each corner along the mean of its two edges'
/// normals.
fn outset(ring: &[Point<Pixels>], by: f32, grow: bool) -> Ring {
    let n = ring.len();
    let twice: f32 = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a.x.as_f32() * b.y.as_f32() - b.x.as_f32() * a.y.as_f32()
        })
        .sum();
    // on the screen, y down, the left normal of an edge points out of a clockwise ring
    let sign = if (twice > 0.0) == grow { 1.0 } else { -1.0 };
    let unit = |x: f32, y: f32| {
        let length = x.hypot(y).max(1e-6);
        (x / length, y / length)
    };
    let normal = |a: Point<Pixels>, b: Point<Pixels>| {
        let (x, y) = unit((b.x - a.x).as_f32(), (b.y - a.y).as_f32());
        (y * sign, -x * sign)
    };
    (0..n)
        .map(|i| {
            let (before, here, after) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (one, two) = (normal(before, here), normal(here, after));
            let (x, y) = unit(one.0 + two.0, one.1 + two.1);
            here + point(px(x * by), px(y * by))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn a_zones_look_is_kept_by_the_webs_names() {
        let look = (MapTone::Hostile, ZoneFill::Hatched, ZoneEdge::Dashed);
        let kept = serde_json::to_string(&look).expect("written");
        assert_eq!(kept, r#"["hostile","hatched","dashed"]"#);
        assert_eq!(
            serde_json::from_str::<(MapTone, ZoneFill, ZoneEdge)>(&kept).ok(),
            Some(look)
        );
    }

    #[test]
    fn the_label_stands_at_the_largest_parts_middle() {
        let zone = Zone::polygons(
            "z",
            vec![
                vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]],
                vec![vec![
                    (10.0, 10.0),
                    (14.0, 10.0),
                    (14.0, 14.0),
                    (10.0, 14.0),
                    (10.0, 10.0),
                ]],
            ],
        );
        let (lat, lon) = zone.center().expect("a middle");
        assert!((lon - 12.0).abs() < 1e-9 && (lat - 12.0).abs() < 1e-9);
    }

    #[test]
    fn a_ring_it_cannot_read_leaves_its_polygon_out() {
        let zone = Zone::polygons(
            "z",
            vec![
                vec![vec![(0.0, 0.0), (1.0, 0.0)]],
                vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, f64::NAN), (1.0, 1.0)]],
            ],
        );
        assert_eq!(zone.readable().len(), 1);
    }

    #[test]
    fn the_glow_stands_outside_the_edge() {
        let square = vec![at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0), at(0.0, 10.0)];
        let out = outset(&square, 1.0, true);
        assert!(out[0].x < px(0.0) && out[0].y < px(0.0));
        let backwards: Vec<Point<Pixels>> = square.iter().rev().copied().collect();
        let out = outset(&backwards, 1.0, true);
        assert!(
            out.iter()
                .all(|p| p.x < px(0.0) || p.x > px(10.0) || p.y < px(0.0) || p.y > px(10.0))
        );
        let inside = outset(&square, 1.0, false);
        assert!(inside[0].x > px(0.0) && inside[0].y > px(0.0));
    }

    #[test]
    fn a_geojson_polygon_with_a_hole_is_read() {
        let geometry = serde_json::json!({
            "type": "Polygon",
            "coordinates": [[[0, 0], [4, 0], [4, 4], [0, 4], [0, 0]], [[1, 1], [2, 1], [2, 2], [1, 1]]]
        });
        let zone = Zone::from_geojson("z", &geometry).expect("a zone");
        assert_eq!(zone.readable()[0].len(), 2);
        assert!(Zone::from_geojson("p", &serde_json::json!({"type": "Point", "coordinates": [0, 0]})).is_none());
    }

    #[test]
    fn the_hatching_stays_inside_and_out_of_the_hole() {
        let square = |from: f32, upto: f32| vec![at(from, from), at(upto, from), at(upto, upto), at(from, upto)];
        let rings = [square(0.0, 60.0), square(20.0, 40.0)];
        let view = Bounds::from_corners(at(0.0, 0.0), at(100.0, 100.0));
        let lines = hatch(&rings, view);
        assert!(lines.len() > 10);
        assert!(
            lines
                .iter()
                .all(|line| holds(&rings, line[0] + (line[1] - line[0]) * 0.5))
        );
    }
}

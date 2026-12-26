//! The areas that sensors cover (sokkel-design `parts/coverage-layer`). They are cones that fade
//! with distance, range rings with their distances, and a radar beam that turns around each cone.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, px};
use sokkel_gpui::{TextRole, TextSpec, locale};

use crate::geodesy::{arc, joined_bounds, ring_distance_in, shape_bounds};
use crate::layer::id_phase;
use crate::paint::{Sketch, Stroke, Tag, around, closed, lines, over, shape};
use crate::tone::{ToneColors, mix_white};
use crate::{DistanceUnit, Drawn, MapBounds, MapFrame, MapPart, MapTone, Position, destination};

/// The area that a sensor covers. It is a wedge from the position of the sensor, with a bearing, a
/// width and a range.
#[derive(Clone, Debug, PartialEq)]
pub struct SensorCone {
    /// The id of the cone. It is unique among the cones of the layer. The id also sets the start of
    /// the beam in the turn.
    pub id: SharedString,
    pub position: Position,
    /// The range of the sensor, in meters.
    pub range: f64,
    /// The direction of the middle of the wedge, in degrees clockwise from north.
    pub bearing: f64,
    /// The width of the wedge, in degrees. 360 is the full circle.
    pub width: f64,
    pub tone: MapTone,
}

impl SensorCone {
    /// A full disc of `range` meters around a sensor, in the plain tone.
    pub fn new(id: impl Into<SharedString>, position: Position, range: f64) -> Self {
        Self {
            id: id.into(),
            position,
            range,
            bearing: 0.0,
            width: 360.0,
            tone: MapTone::Plain,
        }
    }

    /// Sets a wedge that is `width` degrees wide, with its middle on `bearing`.
    pub fn wedge(mut self, bearing: f64, width: f64) -> Self {
        self.bearing = bearing;
        self.width = width;
        self
    }

    pub fn tone(mut self, tone: MapTone) -> Self {
        self.tone = tone;
        self
    }

    fn width(&self) -> f64 {
        self.width.clamp(0.0, 360.0)
    }

    fn is_disc(&self) -> bool {
        self.width() >= 360.0
    }

    /// The bearing its wedge begins at.
    fn from(&self) -> f64 {
        if self.is_disc() {
            0.0
        } else {
            self.bearing - self.width() / 2.0
        }
    }

    fn readable(&self) -> bool {
        readable(self.position) && reaches(self.range) && self.bearing.is_finite() && self.width() > 0.0
    }

    /// Whether any of its disc is in view.
    fn shows(&self, frame: &MapFrame) -> bool {
        if !frame.map.sees(self.position) {
            return false;
        }
        let rim = arc(self.position, self.range, 0.0, 360.0, 16);
        let rim = rim.into_iter().map(|at| frame.map.at_near(at, self.position.1));
        let disc = rim.map(|at| around(at, 0.0)).reduce(|a, b| a.union(&b));
        // sixteen corners stand a little inside their circle
        disc.is_some_and(|disc| {
            disc.dilate(disc.size.width * 0.02 + px(1.0))
                .intersects(&frame.map.bounds)
        })
    }

    /// The wedge from one bearing to another, out to `meters`.
    fn sector(&self, frame: &MapFrame, from: f64, upto: f64, meters: f64) -> Vec<Point<Pixels>> {
        let steps = ((upto - from) / 5.0).ceil().max(1.0) as usize;
        let rim = arc(self.position, meters, from, upto, steps);
        let mut points = rim;
        if upto - from < 360.0 {
            points.push(self.position);
        }
        frame.map.ring(&points, self.position.1)
    }
}

/// Circles at given distances around a position, each with its distance as text.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeRings {
    pub id: SharedString,
    pub position: Position,
    /// The distances, in meters.
    pub distances: Vec<f64>,
    pub tone: MapTone,
    /// The bearing on each ring at which its distance shows, in degrees clockwise from north.
    pub label_bearing: f64,
}

impl RangeRings {
    /// Rings in the plain tone, with the distances at north.
    pub fn new(id: impl Into<SharedString>, position: Position, distances: impl IntoIterator<Item = f64>) -> Self {
        Self {
            id: id.into(),
            position,
            distances: distances.into_iter().collect(),
            tone: MapTone::Plain,
            label_bearing: 0.0,
        }
    }

    pub fn tone(mut self, tone: MapTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn label_bearing(mut self, bearing: f64) -> Self {
        self.label_bearing = bearing;
        self
    }
}

fn reaches(meters: f64) -> bool {
    meters.is_finite() && meters > 0.0
}

impl RangeRings {
    /// The distances that can be drawn.
    fn reaches(&self) -> impl Iterator<Item = f64> {
        let known = readable(self.position);
        self.distances
            .iter()
            .copied()
            .filter(move |meters| known && reaches(*meters))
    }
}

pub(crate) fn readable((lat, lon): Position) -> bool {
    lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0
}

/// A radar beam that turns around each cone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverageSweep {
    /// The time of one turn.
    pub period: Duration,
    /// The width of the glow behind the edge of the beam, in degrees. The glow fades along this
    /// width.
    pub trail: f64,
}

impl Default for CoverageSweep {
    fn default() -> Self {
        Self {
            period: Duration::from_secs(4),
            trail: 90.0,
        }
    }
}

/// How much of its tone a cone's nearest band carries, and how fast the bands after it fade.
const CONE_FILL: f32 = 0.28;
const CONE_FADE: f32 = 1.6;
/// How many degrees the beam's bright leading edge spans.
const BEAM_EDGE: f64 = 1.2;
/// Where the beam holds when motion is off, as a share of its turn.
const STILL_PHASE: f64 = 0.3;
/// How finely the beam's glow is cut, in degrees and in rings.
const BEAM_STEP: f64 = 3.0;
const BEAM_RINGS: usize = 4;

/// The areas that sensors cover, below the tracks. Each cone is a wedge with a faint edge that
/// fades until its range. The layer also has range rings, and with a sweep a beam turns around each
/// cone. It does not react to the pointer.
#[derive(Clone, Debug)]
pub struct CoverageLayer {
    cones: Rc<[SensorCone]>,
    rings: Rc<[RangeRings]>,
    bands: usize,
    unit: DistanceUnit,
    labels: bool,
    colors: ToneColors,
    opacity: f32,
    visible: bool,
    sweep: Option<CoverageSweep>,
}

impl CoverageLayer {
    pub fn new(cones: impl IntoIterator<Item = SensorCone>) -> Self {
        Self {
            cones: cones.into_iter().collect(),
            rings: Rc::default(),
            bands: 6,
            unit: DistanceUnit::Km,
            labels: true,
            colors: ToneColors::default(),
            opacity: 1.0,
            visible: true,
            sweep: None,
        }
    }

    pub fn rings(mut self, rings: impl IntoIterator<Item = RangeRings>) -> Self {
        self.rings = rings.into_iter().collect();
        self
    }

    /// The number of bands over which a cone fades.
    pub fn bands(mut self, bands: usize) -> Self {
        self.bands = bands.max(1);
        self
    }

    /// The unit of the distances on the rings.
    pub fn unit(mut self, unit: DistanceUnit) -> Self {
        self.unit = unit;
        self
    }

    /// Whether each ring shows its distance.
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

    pub fn sweep(mut self, sweep: impl Into<Option<CoverageSweep>>) -> Self {
        self.sweep = sweep.into();
        self
    }

    /// Each ring's distance, and where it is written.
    fn ring_labels(&self, locale: &str) -> Vec<(String, Position)> {
        let rings = self.rings.iter().filter(|rings| rings.label_bearing.is_finite());
        rings
            .flat_map(|rings| {
                rings.reaches().map(|meters| {
                    (
                        ring_distance_in(meters, self.unit, locale),
                        destination(rings.position, rings.label_bearing, meters),
                    )
                })
            })
            .collect()
    }

    /// The beam over a cone: sectors on each other, all from its leading edge, so that they come to
    /// a glow fading behind it and toward the range.
    fn beam(&self, frame: &MapFrame, cone: &SensorCone, sweep: CoverageSweep, phase: f64) -> Vec<(Sketch, Hsla)> {
        let view = frame.map.bounds;
        let trail = if sweep.trail.is_finite() {
            sweep.trail.max(1.0)
        } else {
            360.0
        };
        let width = cone.width();
        let turn = if cone.is_disc() { 360.0 } else { width + trail };
        let reached = (phase + id_phase(&cone.id)).fract() * turn;
        // a sector's beam runs out past its side; a disc's comes round
        let (first, last) = if cone.is_disc() {
            (reached - trail, reached)
        } else {
            ((reached - trail).max(0.0), reached.min(width))
        };
        if last <= first {
            return Vec::new();
        }
        let color = self.colors.color(&frame.t, cone.tone);
        // nobody sees a sector thinner than a point at its rim
        let rim = cone.range / frame.map.meters_per_pixel().max(1e-9);
        let finest = (1.0 / rim.max(1e-9)).to_degrees();
        let steps = ((last - first) / BEAM_STEP.max(finest)).ceil() as usize;
        let lit = |angle: usize, ring: usize| {
            if angle == 0 || ring == 0 {
                return 0.0;
            }
            let at = first + (last - first) * (angle as f64 - 0.5) / steps as f64;
            let glow = (1.0 - (reached - at) / trail).clamp(0.0, 1.0).powf(1.6);
            let out = 1.0 - (ring as f64 - 0.5) / BEAM_RINGS as f64;
            (0.6 * glow * (1.0 - 0.45 * out)) as f32 * self.opacity
        };
        let mut paths = Vec::new();
        for angle in 1..=steps {
            let from = first + (last - first) * (angle - 1) as f64 / steps as f64;
            for ring in 1..=BEAM_RINGS {
                // what is there already is every wider sector's and every longer one's together
                let clear = |angle, ring| 1.0 - lit(angle, ring);
                let left =
                    clear(angle, ring) * clear(angle - 1, ring - 1) / (clear(angle - 1, ring) * clear(angle, ring - 1));
                let meters = cone.range * (BEAM_RINGS + 1 - ring) as f64 / BEAM_RINGS as f64;
                let sector = cone.sector(frame, cone.from() + from, cone.from() + last, meters);
                if let Some(path) = shape([sector.as_slice()], view) {
                    paths.push((path, color.opacity((1.0 - left).clamp(0.0, 1.0))));
                }
            }
        }
        if reached <= last {
            let sector = cone.sector(
                frame,
                cone.from() + (last - BEAM_EDGE).max(first),
                cone.from() + last,
                cone.range,
            );
            let bright = mix_white(color, if frame.t.dark { 0.5 } else { 0.0 });
            paths.extend(shape([sector.as_slice()], view).map(|path| (path, bright.opacity(0.6 * self.opacity))));
        }
        paths
    }
}

impl MapPart for CoverageLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let view = frame.map.bounds;
        let cones = self.cones.iter().filter(|cone| cone.readable());
        let cones: Vec<&SensorCone> = cones.filter(|cone| cone.shows(frame)).collect();
        let mut paths: Vec<(Sketch, Hsla)> = Vec::new();
        for cone in &cones {
            let color = self.colors.color(&t, cone.tone);
            let (from, upto) = (cone.from(), cone.from() + cone.width());
            // wedges on each other, the longest first, each adding what its band has more of
            let fill = |band: usize| {
                let near = 1.0 - band as f32 / self.bands as f32;
                CONE_FILL * near.powf(CONE_FADE) * self.opacity
            };
            for band in (0..self.bands).rev() {
                let under = if band + 1 < self.bands { fill(band + 1) } else { 0.0 };
                let meters = cone.range * (band + 1) as f64 / self.bands as f64;
                let wedge = cone.sector(frame, from, upto, meters);
                let path = shape([wedge.as_slice()], view);
                paths.extend(path.map(|path| (path, color.opacity(over(under, fill(band))))));
            }
        }
        for cone in &cones {
            let color = self.colors.color(&t, cone.tone);
            let edge = closed(&cone.sector(frame, cone.from(), cone.from() + cone.width(), cone.range));
            let path = lines([edge.as_slice()], Stroke::new(1.0), view);
            paths.extend(path.map(|path| (path, color.opacity(0.55 * self.opacity))));
        }
        for rings in self.rings.iter() {
            let color = self.colors.color(&t, rings.tone);
            let circles: Vec<Vec<Point<Pixels>>> = rings
                .reaches()
                .flat_map(|meters| {
                    let circle = arc(rings.position, meters, 0.0, 360.0, 120);
                    frame.map.line(&circle, rings.position.1)
                })
                .collect();
            let stroke = Stroke::new(1.0).dash([2.0, 2.0]);
            let path = lines(circles.iter().map(Vec::as_slice), stroke, view);
            paths.extend(path.map(|path| (path, color.opacity(0.7 * self.opacity))));
        }
        if let Some(sweep) = self.sweep {
            let turn = sweep.period.as_secs_f64().max(0.001);
            let phase = if frame.still {
                STILL_PHASE
            } else {
                frame.keep_moving();
                frame.now.rem_euclid(turn) / turn
            };
            for cone in &cones {
                paths.extend(self.beam(frame, cone, sweep, phase));
            }
        }
        let mut tags: Vec<(Tag, Bounds<Pixels>)> = Vec::new();
        if self.labels {
            let look = t.paint("coverage-layer.base.rest.distance");
            let role = t.role(TextRole::TwoXs);
            // set tight, so the ring shows close by on either side
            let spec = TextSpec {
                line_height: (role.size * 1.25).round(),
                ..role
            };
            for (words, at) in self.ring_labels(locale(cx)) {
                let shows = frame.map.sees(at);
                let at = frame.map.at(at);
                if shows && view.contains(&at) {
                    let tag = Tag::new(words, spec, look, &t, window);
                    let place = tag.centered(at);
                    tags.push((tag, place));
                }
            }
        }
        let opacity = self.opacity;
        Drawn::new()
            .ink(move |brush| {
                for (path, color) in paths {
                    brush.sketch(path, color);
                }
            })
            .over(move |window, cx| {
                for (tag, place) in tags {
                    tag.paint(place, opacity, window, cx);
                }
            })
    }

    fn bounds(&self) -> Option<MapBounds> {
        let cones = self.cones.iter().filter(|cone| cone.readable());
        let cones = cones.map(|cone| (cone.position, cone.range));
        let rings = self.rings.iter();
        let rings = rings.filter_map(|rings| Some((rings.position, rings.reaches().reduce(f64::max)?)));
        let discs = cones.chain(rings);
        joined_bounds(discs.filter_map(|(at, meters)| shape_bounds(arc(at, meters, 0.0, 360.0, 8))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_ring_is_written_at_its_bearing() {
        let harbor = (60.4, 5.27);
        let rings = RangeRings::new("harbor", harbor, [20_000.0, 40_000.0, 0.0]).label_bearing(90.0);
        let labels = CoverageLayer::new([]).rings([rings]).ring_labels("en-US");
        assert_eq!(labels.len(), 2);
        assert_eq!((labels[0].0.as_str(), labels[1].0.as_str()), ("20 km", "40 km"));
        let (lat, lon) = labels[0].1;
        assert!((lat - 60.4).abs() < 0.01 && lon > 5.27);
        let nautical =
            CoverageLayer::new([])
                .unit(DistanceUnit::Nmi)
                .rings([RangeRings::new("harbor", harbor, [4_630.0])]);
        assert_eq!(nautical.ring_labels("en-US")[0].0, "2.5 NM");
    }

    #[test]
    fn a_cone_is_a_wedge_or_a_disc() {
        let cone = SensorCone::new("radar", (60.0, 5.0), 90_000.0).wedge(270.0, 140.0);
        assert_eq!((cone.width(), cone.from()), (140.0, 200.0));
        assert!(SensorCone::new("radar", (60.0, 5.0), 1.0).wedge(0.0, 400.0).is_disc());
        assert!(!SensorCone::new("far", (91.0, 5.0), 1.0).readable());
        assert!(!SensorCone::new("none", (60.0, 5.0), 0.0).readable());
    }

    #[test]
    fn a_number_that_is_none_leaves_its_cone_or_ring_out() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!SensorCone::new("range", (60.0, 5.0), bad).readable());
            assert!(!SensorCone::new("bearing", (60.0, 5.0), 1.0).wedge(bad, 30.0).readable());
            let rings = RangeRings::new("rings", (60.0, 5.0), [bad, 2000.0]);
            assert_eq!(rings.reaches().collect::<Vec<_>>(), [2000.0]);
            let layer = CoverageLayer::new([]).rings([rings.label_bearing(bad)]);
            assert!(layer.ring_labels("en-US").is_empty());
        }
        assert!(
            !SensorCone::new("width", (60.0, 5.0), 1.0)
                .wedge(0.0, f64::NAN)
                .readable()
        );
    }
}

//! Lines between two positions (sokkel-design `parts/link-layer`). They are straight on the map or
//! along the great circle, and can have measures at the middle, arcs and a flow of light.

use std::rc::Rc;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::{TextRole, locale, phrase};

use crate::coverage::readable;
use crate::geodesy::{joined_bounds, run_on, shape_bounds};
use crate::layer::id_phase;
use crate::paint::{Sketch, Stroke, Tag, distance_to, fading, lengths, lines};
use crate::tone::{ToneColors, mix_white};
use crate::{
    DistanceUnit, Drawn, LabelRank, MapBounds, MapFrame, MapHit, MapPart, MapStop, MapTone, Position, bearing,
    distance, format_bearing, format_distance_in, great_circle, rhumb_bearing, rhumb_distance, rhumb_middle,
};

/// The path of a link: straight on the map (the rhumb line), or along the great circle, the
/// shortest path on the earth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkPath {
    Straight,
    #[default]
    GreatCircle,
}

/// One line between two positions, such as from a track to its objective, or from a home to a
/// remote host. Its path, dash and measure are those of the layer, unless the link sets them.
#[derive(Clone, Debug, PartialEq)]
pub struct MapLink {
    /// The id of the link. It is unique among the links of the layer, and the selection of the map
    /// uses it.
    pub id: SharedString,
    /// The start of the link, `(lat, lon)`.
    pub from: Position,
    /// The end of the link, `(lat, lon)`.
    pub to: Position,
    pub tone: MapTone,
    pub path: Option<LinkPath>,
    pub dashed: Option<bool>,
    pub measure: Option<bool>,
    /// The activity of the link, from 0 to 1, for the flow. The default is half.
    pub rate: f32,
    /// The id of the thing that the link is a part of. All things with the same id are selected
    /// together.
    pub group: Option<SharedString>,
}

impl MapLink {
    /// A plain link from `from` to `to`, each `(lat, lon)`.
    pub fn new(id: impl Into<SharedString>, from: Position, to: Position) -> Self {
        Self {
            id: id.into(),
            from,
            to,
            tone: MapTone::Plain,
            path: None,
            dashed: None,
            measure: None,
            rate: 0.5,
            group: None,
        }
    }

    pub fn tone(mut self, tone: MapTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn path(mut self, path: LinkPath) -> Self {
        self.path = Some(path);
        self
    }

    pub fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = Some(dashed);
        self
    }

    /// Whether the distance and bearing show at the middle of the link.
    pub fn measure(mut self, measure: bool) -> Self {
        self.measure = Some(measure);
        self
    }

    pub fn rate(mut self, rate: f32) -> Self {
        self.rate = rate.clamp(0.0, 1.0);
        self
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }
}

/// How far apart the positions of a great-circle link are drawn at most, in meters, and the most a
/// link is drawn with.
const STEP: f64 = 50_000.0;
const MOST_STEPS: usize = 64;
/// The height of an arc at its middle, as a share of the length of the link on the map.
pub const ARC_HEIGHT: f64 = 0.2;
/// The fewest steps an arc is drawn in.
const ARC_STEPS: usize = 32;
/// How much wider than its line a link's flow is.
const FLOW_WIDTH: f32 = 3.0;
/// How much of itself a line keeps under a flow, unless under the pointer or selected.
const FLOW_LINE: f32 = 0.3;
/// The moment the flow holds at when motion is off, in seconds.
const STILL_TIME: f64 = 1.2;
/// How far from a link the pointer still finds it.
const TOLERANCE: f32 = 4.0;
/// How far the chip's foot stands above the link's middle.
const CHIP_LIFT: f32 = 8.0;

/// What a link measures, in meters and degrees, and where its middle is: along the great circle,
/// or along the straight line on the map.
pub(crate) fn link_measure(from: Position, to: Position, path: LinkPath) -> (f64, f64, Position) {
    match path {
        LinkPath::Straight => (
            rhumb_distance(from, to),
            rhumb_bearing(from, to),
            rhumb_middle(from, to),
        ),
        LinkPath::GreatCircle => (distance(from, to), bearing(from, to), great_circle(from, to, 2)[1]),
    }
}

/// The positions a link is drawn through: its two ends when straight, or enough of its great
/// circle that it curves smoothly.
fn link_line(from: Position, to: Position, path: LinkPath) -> Vec<Position> {
    if path == LinkPath::Straight {
        return vec![from, to];
    }
    let steps = ((distance(from, to) / STEP).ceil() as usize).clamp(1, MOST_STEPS);
    if steps == 1 {
        vec![from, to]
    } else {
        great_circle(from, to, steps)
    }
}

/// How far north a latitude stands on a Mercator map, in degrees of longitude, and back.
fn stretched(lat: f64) -> f64 {
    (std::f64::consts::FRAC_PI_4 + lat.clamp(-85.0, 85.0).to_radians() / 2.0)
        .tan()
        .ln()
        .to_degrees()
}

fn unstretched(y: f64) -> f64 {
    (2.0 * y.to_radians().exp().atan() - std::f64::consts::FRAC_PI_2)
        .to_degrees()
        .clamp(-85.0, 85.0)
}

/// A line lifted into an arc: each position moved off the line between its ends, on the map, by
/// `height` of that line's length at the middle and less toward the ends (a half sine), to the
/// north side of it, or to its west where it runs due north or south.
fn arc_line(line: &[Position], height: f64) -> Vec<Position> {
    if line.len() < 2 || height == 0.0 {
        return line.to_vec();
    }
    let points: Vec<Position> = line.iter().map(|(lat, lon)| (*lon, stretched(*lat))).collect();
    let ((x0, y0), (x1, y1)) = (points[0], points[points.len() - 1]);
    let chord = (x1 - x0).hypot(y1 - y0);
    if chord == 0.0 {
        return line.to_vec();
    }
    let (mut nx, mut ny) = (-(y1 - y0) / chord, (x1 - x0) / chord);
    if ny < 0.0 || (ny == 0.0 && nx > 0.0) {
        (nx, ny) = (-nx, -ny);
    }
    let mut along = vec![0.0];
    for pair in points.windows(2) {
        along.push(along[along.len() - 1] + (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1));
    }
    let total = match along[along.len() - 1] {
        0.0 => 1.0,
        total => total,
    };
    points
        .iter()
        .zip(&along)
        .map(|((x, y), at)| {
            let lift = height * chord * (std::f64::consts::PI * at / total).sin();
            (unstretched(y + ny * lift), x + nx * lift)
        })
        .collect()
}

/// The positions an arced link is lifted from: enough of its great circle, or of its straight line
/// on the map.
fn arc_base(from: Position, to: Position, path: LinkPath) -> Vec<Position> {
    if path == LinkPath::GreatCircle {
        let steps = ARC_STEPS.max(link_line(from, to, LinkPath::GreatCircle).len() - 1);
        return great_circle(from, to, steps);
    }
    let (y0, y1) = (stretched(from.0), stretched(to.0));
    // the short way round, its longitudes running on past 180 rather than back through 0
    let across = run_on(0.0, to.1 - from.1);
    (0..=ARC_STEPS)
        .map(|index| {
            let f = index as f64 / ARC_STEPS as f64;
            (unstretched(y0 + (y1 - y0) * f), from.1 + across * f)
        })
        .collect()
}

/// Lines between two positions, each in its tone with a casing. A press on a line selects it.
#[derive(Clone, Debug)]
pub struct LinkLayer {
    links: Rc<[MapLink]>,
    path: LinkPath,
    dashed: bool,
    measure: bool,
    unit: DistanceUnit,
    width: f32,
    colors: ToneColors,
    opacity: f32,
    visible: bool,
    interactive: bool,
    arc: f64,
    flow: bool,
}

impl LinkLayer {
    pub fn new(links: impl IntoIterator<Item = MapLink>) -> Self {
        Self {
            links: links.into_iter().collect(),
            path: LinkPath::GreatCircle,
            dashed: false,
            measure: false,
            unit: DistanceUnit::Km,
            width: 1.5,
            colors: ToneColors::default(),
            opacity: 1.0,
            visible: true,
            interactive: true,
            arc: 0.0,
            flow: false,
        }
    }

    /// The path of each link, unless the link sets it.
    pub fn path(mut self, path: LinkPath) -> Self {
        self.path = path;
        self
    }

    /// Whether each link is dashed, unless the link sets it.
    pub fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = dashed;
        self
    }

    /// Whether the distance and bearing show at the middle of each link, unless the link sets it.
    pub fn measure(mut self, measure: bool) -> Self {
        self.measure = measure;
        self
    }

    /// The unit of the distance in a measure.
    pub fn unit(mut self, unit: DistanceUnit) -> Self {
        self.unit = unit;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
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

    /// Whether the links react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Makes each link an arc. The height at its middle is `height` of its length on the map, such
    /// as [`ARC_HEIGHT`].
    pub fn arc(mut self, height: f64) -> Self {
        self.arc = height.max(0.0);
        self
    }

    /// Whether light moves along each link from its start to its end, at its rate.
    pub fn flow(mut self, flow: bool) -> Self {
        self.flow = flow;
        self
    }

    /// The positions a link is drawn through.
    fn line(&self, link: &MapLink) -> Vec<Position> {
        let way = link.path.unwrap_or(self.path);
        if self.arc > 0.0 {
            arc_line(&arc_base(link.from, link.to, way), self.arc)
        } else {
            link_line(link.from, link.to, way)
        }
    }

    /// A link's measure, and where its chip stands.
    fn measured(&self, link: &MapLink, line: &[Position], cx: &App) -> Option<(SharedString, Position)> {
        if !link.measure.unwrap_or(self.measure) {
            return None;
        }
        let (meters, heading, middle) = link_measure(link.from, link.to, link.path.unwrap_or(self.path));
        let words = phrase(
            cx,
            "link.measured",
            &[
                ("distance", format_distance_in(meters, self.unit, locale(cx)).into()),
                ("bearing", format_bearing(heading).into()),
            ],
        );
        let at = if self.arc > 0.0 { line[line.len() / 2] } else { middle };
        Some((words, at))
    }
}

/// A link as it lies on the screen.
struct Laid {
    link: MapLink,
    /// The parts of it that show, one but for a globe that hides its middle.
    lines: Vec<Vec<Point<Pixels>>>,
    selected: bool,
    hovered: bool,
    measure: Option<(SharedString, Point<Pixels>)>,
}

/// Where a link's comets are: each a stretch of the way, its head last, 0 to 1 along the link and
/// past its end while it runs out.
fn comets(rate: f64, time: f64, start: f64) -> impl Iterator<Item = (f32, f32)> {
    let count = 1.0 + (rate * 2.999).floor();
    let head = (time * (0.06 + 0.3 * rate) * count + start).fract();
    (0..=count as usize).map(move |one| {
        let at = (head + one as f64) / count;
        ((at - 0.5 / count) as f32, at as f32)
    })
}

impl MapPart for LinkLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let view = frame.map.bounds;
        let reach = view.dilate(px(self.width + 4.0));
        let laid: Rc<[Laid]> = self
            .links
            .iter()
            .filter(|link| readable(link.from) && readable(link.to))
            .map(|link| {
                let line = self.line(link);
                let near = link.from.1;
                let measure = self
                    .measured(link, &line, cx)
                    .filter(|(_, at)| frame.map.sees(*at))
                    .map(|(words, at)| (words, frame.map.at_near(at, near)));
                Laid {
                    lines: frame.map.line(&line, near),
                    selected: frame.is_selected(&link.id, link.group.as_ref()),
                    hovered: self.interactive && frame.is_hovered(&link.id),
                    measure,
                    link: link.clone(),
                }
            })
            .filter(|laid| {
                let corner = |at: Point<Pixels>| Bounds::from_corners(at, at);
                let around = laid
                    .lines
                    .iter()
                    .flatten()
                    .map(|at| corner(*at))
                    .reduce(|a, b| a.union(&b));
                around.is_some_and(|around| around.dilate(px(1.0)).intersects(&reach))
            })
            .collect();

        let casing = t.paint("link-layer.base.rest.line").edge.unwrap_or(t.color("card"));
        let mut paths: Vec<(Sketch, Hsla)> = Vec::new();
        for one in laid.iter() {
            let back = if self.flow && !one.selected && !one.hovered {
                FLOW_LINE
            } else {
                1.0
            } * self.opacity;
            let ink = if one.selected {
                t.color("map-selection")
            } else {
                self.colors.color(&t, one.link.tone)
            };
            let more = match (one.selected, one.hovered) {
                (true, _) => 1.0,
                (_, true) => 0.75,
                _ => 0.0,
            };
            let thick = self.width + more;
            let stroke = Stroke::new(thick).round();
            let line = || one.lines.iter().map(Vec::as_slice);
            paths
                .extend(lines(line(), Stroke::new(thick + 2.5).round(), view).map(|path| (path, casing.opacity(back))));
            let stroke = if one.link.dashed.unwrap_or(self.dashed) {
                Stroke::new(thick).dash([3.0, 2.0])
            } else {
                stroke
            };
            paths.extend(lines(line(), stroke, view).map(|path| (path, ink.opacity(back))));
        }

        // the selected link's chip first, and always
        let mut measures: Vec<(SharedString, Point<Pixels>, bool)> = laid
            .iter()
            .filter_map(|one| one.measure.clone().map(|(words, at)| (words, at, one.selected)))
            .filter(|(_, at, _)| view.contains(at))
            .collect();
        measures.sort_by_key(|(.., selected)| !selected);
        let mut tags = Vec::new();
        for (words, at, selected) in measures {
            let tag = Tag::new(
                words,
                t.role(TextRole::Badge),
                t.paint("link-layer.base.rest.chip"),
                &t,
                window,
            )
            .pad(6.0, 2.0)
            .radius(t.radius("control"))
            .raised(&t);
            let place = tag.centered(at - point(px(0.0), px(CHIP_LIFT) + tag.size().height / 2.0));
            if frame.take(place, selected) {
                tags.push((tag, place));
            }
        }

        let time = if frame.still { STILL_TIME } else { frame.now };
        if self.flow && !frame.still && !laid.is_empty() {
            frame.keep_moving();
        }
        let (flow, width, opacity, interactive) = (self.flow, self.width, self.opacity, self.interactive);
        let colors = self.colors;
        let hits = laid.clone();
        let drawn = Drawn::new()
            .ink(move |brush| {
                for (path, color) in paths {
                    brush.sketch(path, color);
                }
                let each = laid.iter().filter(|_| flow);
                for (one, line) in each.flat_map(|one| one.lines.iter().map(move |line| (one, line))) {
                    let color = colors.color(&t, one.link.tone);
                    let along = lengths(line);
                    let total = along[along.len() - 1];
                    let rate = if one.link.rate.is_nan() {
                        0.0
                    } else {
                        one.link.rate.clamp(0.0, 1.0)
                    };
                    for (tail, head) in comets(f64::from(rate), time, id_phase(&one.link.id)) {
                        // a wide faint one under a narrow one, so its sides are soft
                        for (wide, part) in [(width + FLOW_WIDTH, 0.35), (width + 1.0, 0.8)] {
                            let lit = |back: f32| {
                                let glow = (1.0 - back) * (1.0 - back);
                                let white = if t.dark { 0.7 * glow.powi(3) } else { 0.0 };
                                mix_white(color, white).opacity(glow * (0.45 + 0.55 * rate) * opacity * part)
                            };
                            fading(line, &along, (tail * total, head * total), (wide, 14), lit, view, brush);
                        }
                    }
                }
            })
            .over(move |window, cx| {
                for (tag, place) in tags {
                    tag.paint(place, opacity, window, cx);
                }
            });
        if !interactive {
            return drawn;
        }
        let stops = hits.iter().filter_map(|one| {
            let id = one.link.id.clone();
            Some(MapStop {
                name: id.clone(),
                id,
                at: one.lines.first().map(|line| line[line.len() / 2])?,
            })
        });
        drawn.stops(stops.collect::<Vec<_>>()).hit(move |at| {
            let near = hits
                .iter()
                .map(|one| {
                    let away = one.lines.iter().map(|line| distance_to(line, at));
                    (one, away.fold(f32::INFINITY, f32::min))
                })
                .filter(|(_, away)| *away <= width / 2.0 + 0.75 + TOLERANCE)
                // the top one, drawn last, when they tie
                .rev()
                .min_by(|a, b| a.1.total_cmp(&b.1));
            near.map(|(one, _)| MapHit::new(one.link.id.clone()).group(one.link.group.clone()))
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        let links = self
            .links
            .iter()
            .filter(|link| readable(link.from) && readable(link.to));
        joined_bounds(links.filter_map(|link| shape_bounds([link.from, (link.to.0, run_on(link.from.1, link.to.1))])))
    }

    fn rank(&self) -> LabelRank {
        LabelRank::Link
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busier_link_carries_more_comets() {
        assert_eq!(comets(0.0, 0.0, 0.0).count(), 2);
        assert_eq!(comets(1.0, 0.0, 0.0).count(), 4);
        // the last one's tail still runs out while the first sets off
        let all: Vec<_> = comets(0.0, 0.0, 0.25).collect();
        assert_eq!(all, [(-0.25, 0.25), (0.75, 1.25)]);
    }

    #[test]
    fn a_link_is_measured_as_it_runs() {
        let (meters, bearing, middle) = link_measure((60.0, 5.0), (62.0, 5.1), LinkPath::GreatCircle);
        assert!((meters - 222_458.0).abs() < 100.0 && (bearing - 1.35).abs() < 0.1);
        assert!((middle.0 - 61.0).abs() < 0.01);
        let (_, bearing, middle) = link_measure((60.0, 5.0), (60.0, 9.0), LinkPath::Straight);
        assert!((bearing - 90.0).abs() < 1e-9 && (middle.1 - 7.0).abs() < 1e-9);
    }

    #[test]
    fn a_great_circle_link_is_drawn_in_steps_and_a_straight_one_by_its_ends() {
        let (from, to) = ((59.91, 10.75), (40.71, -74.0));
        assert_eq!(link_line(from, to, LinkPath::Straight).len(), 2);
        let line = link_line(from, to, LinkPath::GreatCircle);
        assert_eq!(line.len(), MOST_STEPS + 1);
        // the great circle from Europe to North America bows north of the straight line
        assert!(line[MOST_STEPS / 2].0 > rhumb_middle(from, to).0 + 3.0);
    }

    #[test]
    fn an_arc_rises_to_the_north_and_meets_its_ends() {
        let line = arc_line(&arc_base((0.0, 0.0), (0.0, 10.0), LinkPath::Straight), ARC_HEIGHT);
        assert_eq!(line.len(), ARC_STEPS + 1);
        assert!(line[0].0.abs() < 1e-9 && line[ARC_STEPS].0.abs() < 1e-9);
        assert!((line[ARC_STEPS / 2].0 - 2.0).abs() < 0.05);
        // due north, it bows west
        let up = arc_line(&arc_base((0.0, 0.0), (10.0, 0.0), LinkPath::Straight), ARC_HEIGHT);
        assert!(up[ARC_STEPS / 2].1 < 0.0);
    }
}

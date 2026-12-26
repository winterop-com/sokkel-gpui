//! Moving things on a map (sokkel-design `parts/track-layer`): their symbols, trails and names, the
//! light around them, and the counts for many tracks in one place.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Hsla, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::{TextRole, TextSpec, Tokens, TrackAffiliation, TrackKind, numbers::compact};

use crate::coverage::readable;
use crate::geodesy::bounds_of;
use crate::layer::Crowd;
use crate::motion::{Movers, Pace, RIPPLE, Spot};
use crate::paint::{Brush, Stroke, Tag, around, circle, disc, fading, glow, lengths, lines, shape};
use crate::tone::ToneColors;
use crate::zone::small;
use crate::{Drawn, LabelRank, MapBounds, MapColor, MapFrame, MapHit, MapPart, MapStop, Position, TrackMotion};

/// A small shape that marks a track, such as one with a load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackMark {
    Circle,
    Square,
    Diamond,
}

impl TrackMark {
    /// Drawn `radius` round a point; a square and a diamond as large to the eye as the circle.
    pub(crate) fn paint(self, center: Point<Pixels>, radius: f32, color: Hsla, brush: &mut Brush) {
        match self {
            Self::Circle => disc(center, radius, color, brush),
            Self::Square => brush.fill(around(center, radius * 0.9), 0.0, color),
            Self::Diamond => {
                let reach = px(radius * 1.2);
                let corners = [
                    center - point(px(0.0), reach),
                    center + point(reach, px(0.0)),
                    center + point(px(0.0), reach),
                    center - point(reach, px(0.0)),
                ];
                if let Some(diamond) = shape([corners.as_slice()], around(center, radius)) {
                    brush.sketch(diamond, color);
                }
            }
        }
    }
}

/// One moving thing on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The id of the track. It is unique among the tracks of the layer, and the selection of the
    /// map uses it.
    pub id: SharedString,
    /// The current position of the track.
    pub position: Position,
    /// The direction of movement, in degrees from north. Without it, the symbol points north.
    pub heading: Option<f32>,
    /// The speed over the ground, in meters per second. With a heading, the layer moves the track
    /// between reports.
    pub speed: Option<f64>,
    pub affiliation: TrackAffiliation,
    pub kind: TrackKind,
    /// The text beside the symbol.
    pub label: Option<SharedString>,
    /// The previous positions, with the oldest first.
    pub trail: Vec<Position>,
    /// The band of the track, such as an altitude band. The `bands` of the layer can give it a
    /// color.
    pub band: Option<SharedString>,
    /// A small shape at the upper right of the symbol, for information in addition to the kind of
    /// the track.
    pub mark: Option<TrackMark>,
}

impl Track {
    /// A track at `position` (latitude, longitude).
    pub fn new(
        id: impl Into<SharedString>,
        position: Position,
        affiliation: TrackAffiliation,
        kind: TrackKind,
    ) -> Self {
        Self {
            id: id.into(),
            position,
            heading: None,
            speed: None,
            affiliation,
            kind,
            label: None,
            trail: Vec::new(),
            band: None,
            mark: None,
        }
    }

    pub fn heading(mut self, degrees: f32) -> Self {
        self.heading = Some(degrees);
        self
    }

    /// The speed over the ground, in meters per second.
    pub fn speed(mut self, meters_a_second: f64) -> Self {
        self.speed = Some(meters_a_second);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The previous positions, with the oldest first.
    pub fn trail(mut self, trail: impl IntoIterator<Item = Position>) -> Self {
        self.trail = trail.into_iter().collect();
        self
    }

    pub fn band(mut self, band: impl Into<SharedString>) -> Self {
        self.band = Some(band.into());
        self
    }

    pub fn mark(mut self, mark: TrackMark) -> Self {
        self.mark = Some(mark);
        self
    }
}

/// The light effects and the scale of a track layer, in addition to its symbols. Each is on by
/// default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackEffects {
    /// A soft glow below each symbol, in its color.
    pub glow: bool,
    /// A halo around the selected track that slowly grows and shrinks.
    pub halo: bool,
    /// A ring that grows and fades where a track first shows.
    pub ripple: bool,
    /// A slow, strong pulse below each hostile track.
    pub pulse: bool,
    /// Trails that fade along their length. Without it, a trail is an even line.
    pub fade: bool,
    /// Symbols that are slightly smaller at a low zoom and slightly larger at a high zoom.
    pub scale: bool,
}

impl TrackEffects {
    pub const ALL: Self = Self {
        glow: true,
        halo: true,
        ripple: true,
        pulse: true,
        fade: true,
        scale: true,
    };
    pub const NONE: Self = Self {
        glow: false,
        halo: false,
        ripple: false,
        pulse: false,
        fade: false,
        scale: false,
    };
}

impl Default for TrackEffects {
    fn default() -> Self {
        Self::ALL
    }
}

/// How tracks near each other combine into clusters with a count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackCluster {
    /// The distance at which tracks combine, in pixels.
    pub radius: f32,
    /// The maximum zoom with clusters. At a higher zoom, every track is separate.
    pub max_zoom: f64,
}

impl Default for TrackCluster {
    fn default() -> Self {
        Self {
            radius: 40.0,
            max_zoom: 10.0,
        }
    }
}

/// Moving things on a map. Each has a symbol for its kind, turned to its heading, with a ring in
/// the card color and a soft glow below. Its name is beside it, and its trail is behind it.
///
/// A track with a speed and a heading moves between reports, and then goes smoothly to the position
/// of each new report. Any other track moves smoothly to its new position. A press on a track
/// selects it.
#[derive(Clone, Debug)]
pub struct TrackLayer {
    tracks: Rc<[Track]>,
    trails: bool,
    labels: bool,
    size: f32,
    colors: ToneColors,
    bands: Vec<(SharedString, MapColor)>,
    cluster: Option<TrackCluster>,
    motion: Option<TrackMotion>,
    transition: Duration,
    effects: TrackEffects,
    visible: bool,
    interactive: bool,
}

impl TrackLayer {
    /// A layer with the tracks of the current report.
    pub fn new(tracks: impl IntoIterator<Item = Track>) -> Self {
        Self {
            tracks: tracks.into_iter().collect(),
            trails: true,
            labels: true,
            size: 24.0,
            colors: ToneColors::default(),
            bands: Vec::new(),
            cluster: None,
            motion: Some(TrackMotion::default()),
            transition: Duration::from_millis(600),
            effects: TrackEffects::ALL,
            visible: true,
            interactive: true,
        }
    }

    pub fn trails(mut self, trails: bool) -> Self {
        self.trails = trails;
        self
    }

    pub fn labels(mut self, labels: bool) -> Self {
        self.labels = labels;
        self
    }

    /// The width and height of the symbol. When the symbol scales, this is its size at zoom 6.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Draws `affiliation` in `color` in place of its own color.
    pub fn color(mut self, affiliation: TrackAffiliation, color: Hsla) -> Self {
        self.colors.set(affiliation.into(), color);
        self
    }

    /// The colors of the bands, in order. A track whose band has a color here is drawn in that
    /// color. For the first eight bands, this includes the trail. A color with the name of a token
    /// is correct also on a map that is darker than its page.
    pub fn bands(mut self, bands: impl IntoIterator<Item = (impl Into<SharedString>, impl Into<MapColor>)>) -> Self {
        self.bands = bands
            .into_iter()
            .map(|(band, color)| (band.into(), color.into()))
            .collect();
        self
    }

    /// Combines tracks near each other into counts.
    pub fn cluster(mut self, cluster: impl Into<Option<TrackCluster>>) -> Self {
        self.cluster = cluster.into();
        self
    }

    /// How tracks move between reports. With `None`, each track stays where it was reported.
    pub fn motion(mut self, motion: impl Into<Option<TrackMotion>>) -> Self {
        self.motion = motion.into();
        self
    }

    /// The time in which a track without motion between reports goes to its new position.
    pub fn transition(mut self, transition: Duration) -> Self {
        self.transition = transition;
        self
    }

    pub fn effects(mut self, effects: TrackEffects) -> Self {
        self.effects = effects;
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Whether the tracks react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    fn side_color(&self, t: &Tokens, affiliation: TrackAffiliation) -> Hsla {
        self.colors.color(t, affiliation.into())
    }

    /// A track's color among the first `most` bands: its band's when the layer names it, its
    /// affiliation's otherwise.
    fn color_of(&self, t: &Tokens, track: &Track, most: usize) -> Hsla {
        let named = track.band.as_ref();
        let band = named.and_then(|band| self.bands.iter().take(most).find(|(name, _)| name == band));
        band.map_or_else(|| self.side_color(t, track.affiliation), |(_, color)| color.resolve(t))
    }
}

/// A track as it is drawn on one frame.
struct Placed {
    /// Which of the layer's tracks it is.
    nth: usize,
    spot: Spot,
    at: Point<Pixels>,
    /// Where its report put it, once it has gone on from there.
    reported: Option<Point<Pixels>>,
    /// How long ago it appeared, while its ripple spreads.
    new_for: Option<f64>,
    color: Hsla,
    selected: bool,
}

/// How long the halo takes to breathe out and in, and one pulse to swell and fade, in seconds; and
/// the share of a pulse spent rising.
const BREATH: f64 = 3.2;
const PULSE: f64 = 3.6;
const PULSE_RISE: f64 = 0.14;
/// How far the halo in card stands out from a symbol.
const HALO: f32 = 1.25;
/// A mark's radius and how far right and up of the track's point it stands, in times the size.
const MARK: f32 = 0.17;
const MARK_OUT: f32 = 0.4;

/// How much of the size a symbol is drawn at a zoom: 0.72 at 3 and out, 1 at 6, 1.25 at 11 and in.
fn track_scale(zoom: f64) -> f32 {
    const STOPS: [(f64, f32); 3] = [(3.0, 0.72), (6.0, 1.0), (11.0, 1.25)];
    if zoom <= STOPS[0].0 {
        return STOPS[0].1;
    }
    for pair in STOPS.windows(2) {
        let ((from, low), (to, high)) = (pair[0], pair[1]);
        if zoom <= to {
            return low + ((zoom - from) / (to - from)) as f32 * (high - low);
        }
    }
    STOPS[2].1
}

/// The fade's opacity a share of the way along: 0, 0.16 at 0.4, 0.5 at 0.75 and full at the end.
fn fade_at(share: f32) -> f32 {
    const STOPS: [(f32, f32); 4] = [(0.0, 0.0), (0.4, 0.16), (0.75, 0.5), (1.0, 1.0)];
    let share = share.clamp(0.0, 1.0);
    for pair in STOPS.windows(2) {
        let ((from, low), (to, high)) = (pair[0], pair[1]);
        if share <= to {
            return low + (share - from) / (to - from) * (high - low);
        }
    }
    1.0
}

/// Tracks gathered into one count.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cluster {
    pub members: Vec<usize>,
    pub center: Point<Pixels>,
}

impl Cluster {
    fn radius(&self) -> f32 {
        match self.members.len() {
            0..10 => 12.0,
            10..50 => 15.0,
            50..150 => 18.0,
            _ => 22.0,
        }
    }
}

fn apart(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    (a - b).magnitude() as f32
}

/// Each place not yet taken gathers every later one within `radius` of it, in the order given; the
/// count stands at their mean.
pub(crate) fn gather(places: &[Point<Pixels>], radius: f32) -> Vec<Cluster> {
    let cell = |at: Point<Pixels>| {
        let along = |side: Pixels| (side.as_f32() / radius.max(1.0)).floor() as i64;
        (along(at.x), along(at.y))
    };
    let mut cells: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, at) in places.iter().enumerate() {
        cells.entry(cell(*at)).or_default().push(i);
    }
    let mut taken = vec![false; places.len()];
    let mut clusters = Vec::new();
    for i in 0..places.len() {
        if taken[i] {
            continue;
        }
        let (x, y) = cell(places[i]);
        let near = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
        let mut members: Vec<usize> = near
            .filter_map(|cell| cells.get(&cell))
            .flatten()
            .copied()
            .filter(|&j| j >= i && !taken[j] && apart(places[j], places[i]) <= radius)
            .collect();
        members.sort_unstable();
        if members.len() < 2 {
            continue;
        }
        for &j in &members {
            taken[j] = true;
        }
        let sum = members.iter().fold(Point::default(), |sum, &j| sum + places[j]);
        clusters.push(Cluster {
            center: sum * (1.0 / members.len() as f32),
            members,
        });
    }
    clusters
}

/// How far a pulse has swelled and how strong it is, at a share of its time.
fn pulse_at(beat: f64) -> (f32, f32) {
    let swell = 1.0 - (1.0 - beat).powi(3);
    let strength = if beat < PULSE_RISE {
        beat / PULSE_RISE
    } else {
        ((1.0 - beat) / (1.0 - PULSE_RISE)).powi(2)
    };
    (swell as f32, strength as f32)
}

/// The names as they were last shaped, those of selected tracks apart.
#[derive(Default)]
struct Names {
    t: Option<Rc<Tokens>>,
    tags: HashMap<(SharedString, bool), Tag>,
}

impl TrackLayer {
    fn track(&self, one: &Placed) -> &Track {
        &self.tracks[one.nth]
    }

    /// Each track where it is drawn on this frame, in the order given.
    fn place(&self, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> (Vec<Placed>, f64) {
        let movers = window.use_keyed_state("movers", cx, |_, _| Movers::default());
        let motion = self.motion.unwrap_or_default();
        let still = frame.still;
        let pace = Pace {
            moving: self.motion.is_some() && !still,
            coast: motion.coast,
            blend: if still { 0.0 } else { motion.blend },
            transition: if still { 0.0 } else { self.transition.as_secs_f64() },
        };
        let ripples = self.effects.ripple && !still;
        let now = frame.now;
        let busy = movers.update(cx, |movers, _| movers.report(&self.tracks, now, pace, ripples));
        if busy && self.visible {
            frame.keep_moving();
        }
        let movers = movers.read(cx);
        let mut seen = HashSet::new();
        let placed = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| seen.insert(&track.id))
            .filter_map(|(nth, track)| {
                let mover = movers.get(&track.id)?;
                let spot = mover.spot;
                let from = mover.reported();
                // the far side of a globe hides it
                let at = frame
                    .map
                    .sees((spot.lat, spot.lon))
                    .then(|| frame.map.at((spot.lat, spot.lon)))?;
                Some(Placed {
                    nth,
                    spot,
                    at,
                    reported: spot.past.then(|| frame.map.at_near((from.1, from.0), spot.lon)),
                    new_for: mover.ripples.then_some(now - mover.born),
                    color: self.color_of(&frame.t, track, usize::MAX),
                    selected: frame.is_selected(&track.id, None),
                })
            })
            .collect();
        (placed, now - movers.started.unwrap_or(now))
    }
}

impl MapPart for TrackLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let (placed, since) = self.place(frame, window, cx);
        if !self.visible || placed.is_empty() {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let (map, still) = (frame.map, frame.still);
        let view = map.bounds;
        let zoom = map.camera.zoom;
        let effects = self.effects;
        let side = self.size * if effects.scale { track_scale(zoom) } else { 1.0 };

        let places: Vec<_> = placed.iter().map(|one| one.at).collect();
        let clusters = match self.cluster {
            Some(cluster) if zoom <= cluster.max_zoom => gather(&places, cluster.radius),
            _ => Vec::new(),
        };
        let gathered: HashSet<usize> = clusters.iter().flat_map(|one| one.members.iter().copied()).collect();
        let near = view.dilate(px(side * 3.0));
        let alone: Vec<usize> = (0..placed.len())
            .filter(|i| !gathered.contains(i) && near.contains(&places[*i]))
            .collect();

        let lit = effects.halo && placed.iter().any(|one| one.selected)
            || effects.pulse
                && alone
                    .iter()
                    .any(|&i| self.track(&placed[i]).affiliation == TrackAffiliation::Hostile);
        if lit && !still {
            frame.keep_moving();
        }

        let mut tags: Vec<(Tag, Bounds<Pixels>)> = Vec::new();
        for cluster in &clusters {
            let look = sokkel_gpui::Paint {
                ground: None,
                ..t.paint("track-layer.base.rest.cluster")
            };
            let count = compact(cluster.members.len() as f64, cx);
            let tag = Tag::new(count, small(&t), look, &t, window);
            let place = tag.centered(cluster.center);
            tags.push((tag, place));
        }
        if self.labels {
            let beside = (side * 0.75).round() + 4.0;
            let mut symbols = Crowd::default();
            for &i in &alone {
                symbols.add(around(places[i], side / 2.0));
            }
            let names = window.use_keyed_state("names", cx, |_, _| Names::default());
            let mut shaped = names.update(cx, |names, _| {
                let same = names.t.as_ref().is_some_and(|of| Rc::ptr_eq(of, &t));
                names.t = Some(t.clone());
                let tags = std::mem::take(&mut names.tags);
                if same { tags } else { HashMap::new() }
            });
            let mut kept: HashMap<(SharedString, bool), Tag> = HashMap::new();
            let mut named: Vec<usize> = alone.clone();
            named.sort_by_key(|&i| !placed[i].selected);
            for i in named {
                let one = &placed[i];
                let Some(label) = self.track(one).label.clone().filter(|label| !label.is_empty()) else {
                    continue;
                };
                let key = (label, one.selected);
                let known = kept.remove(&key).or_else(|| shaped.remove(&key));
                let tag = known.unwrap_or_else(|| {
                    let (look, spec) = if one.selected {
                        ("track-layer.base.selected.label", small(&t))
                    } else {
                        ("track-layer.base.rest.label", t.role(TextRole::TwoXs))
                    };
                    let spec = TextSpec {
                        line_height: 16.0,
                        ..spec
                    };
                    Tag::new(key.0.clone(), spec, t.paint(look), &t, window)
                });
                let size = tag.size();
                let place = Bounds::new(one.at + point(px(beside), -size.height / 2.0), size);
                // its own symbol never reaches where it stands
                let clear = one.selected || !symbols.touches(&place);
                if clear && frame.take(place, one.selected) {
                    tags.push((tag.clone(), place));
                }
                kept.insert(key, tag);
            }
            names.update(cx, |names, _| names.tags = kept);
        }

        let hovered = self
            .interactive
            .then(|| {
                alone
                    .iter()
                    .copied()
                    .find(|&i| frame.is_hovered(&self.track(&placed[i]).id))
            })
            .flatten();
        let drawn = Drawn::new().over(move |window, cx| {
            for (tag, place) in tags {
                tag.paint(place, 1.0, window, cx);
            }
        });
        let drawn = if self.interactive {
            let tracks = alone.iter().map(|&i| {
                let track = self.track(&placed[i]);
                MapStop {
                    id: track.id.clone(),
                    name: track.label.clone().unwrap_or_else(|| track.id.clone()),
                    at: placed[i].at,
                }
            });
            let counts = clusters.iter().map(|cluster| MapStop {
                id: self.cluster_id(&placed, cluster),
                name: cluster.members.len().to_string().into(),
                at: cluster.center,
            });
            let stops: Vec<_> = tracks.chain(counts).collect();
            drawn
                .stops(stops)
                .hit(self.hit(&placed, &alone, &clusters, side, frame))
        } else {
            drawn
        };

        drawn.ink(move |brush| {
            // the light is fainter the more tracks share the map
            let crowd = (300.0 / placed.len() as f32).sqrt().clamp(0.4, 1.0);
            let opacity = |key: &str| t.paint(key).opacity.unwrap_or(1.0);
            if self.trails {
                for one in &placed {
                    self.paint_trail(one, &map, &t, brush);
                }
            }
            let hostile = self.side_color(&t, TrackAffiliation::Hostile);
            if effects.pulse && !still {
                let (swell, strength) = pulse_at((since % PULSE) / PULSE);
                let color = hostile.opacity(opacity("track-layer.base.rest.pulse") * crowd * strength);
                for one in alone.iter().map(|&i| &placed[i]) {
                    if self.track(one).affiliation == TrackAffiliation::Hostile {
                        glow(one.at, side * (0.8 + 1.3 * swell), color, brush);
                    }
                }
            }
            if effects.glow {
                let light = opacity("track-layer.base.rest.glow") * crowd;
                for one in alone.iter().map(|&i| &placed[i]) {
                    glow(one.at, side * 1.1, one.color.opacity(light), brush);
                }
            }
            for one in alone.iter().map(|&i| &placed[i]) {
                if let Some(age) = one.new_for {
                    let spread = 1.0 - (1.0 - (age / RIPPLE).clamp(0.0, 1.0)).powi(2) as f32;
                    let radius = side * (0.45 + 1.9 * spread);
                    let left = 1.0 - spread;
                    disc(one.at, radius, one.color.opacity(0.18 * left * left), brush);
                    circle(one.at, radius, 1.5, one.color.opacity(0.9 * left), brush);
                }
            }
            for &i in &alone {
                let one = &placed[i];
                if one.selected {
                    let halo = t.paint("track-layer.base.selected.halo");
                    if let (true, Some(color)) = (effects.halo, halo.ground) {
                        let breath = if still {
                            0.0
                        } else {
                            (0.5 - 0.5 * (std::f64::consts::TAU * since / BREATH).cos()) as f32
                        };
                        // it loses six tenths of its light as it grows
                        let light = halo.opacity.unwrap_or(1.0) * (1.0 - 0.6 * breath);
                        glow(one.at, side * (1.05 + 0.75 * breath), color.opacity(light), brush);
                    }
                }
                let ring = t.paint(match (one.selected, hovered == Some(i)) {
                    (true, _) => "track-layer.base.selected.ring",
                    (_, true) => "track-layer.base.hover.ring",
                    _ => continue,
                });
                if let Some(ground) = ring.ground {
                    disc(one.at, side * 0.75, ground, brush);
                }
                if let Some(edge) = ring.edge {
                    circle(one.at, side * 0.75, if one.selected { 2.0 } else { 1.25 }, edge, brush);
                }
            }
            let card = t.color("card");
            for one in alone.iter().map(|&i| &placed[i]) {
                let track = self.track(one);
                let heading = track.heading.map_or(0.0, |_| one.spot.heading - map.camera.bearing) as f32;
                brush.glyph(track.kind, one.at, side, heading, (HALO, card), one.color);
                if let Some(mark) = track.mark {
                    let at = one.at + point(px(side * MARK_OUT), px(-side * MARK_OUT));
                    mark.paint(at, side * MARK + HALO, card, brush);
                    mark.paint(at, side * MARK, one.color, brush);
                }
            }
            let look = t.paint("track-layer.base.rest.cluster");
            for cluster in &clusters {
                let danger = cluster
                    .members
                    .iter()
                    .any(|&i| self.track(&placed[i]).affiliation == TrackAffiliation::Hostile);
                let (width, edge) = if danger {
                    (3.0, hostile)
                } else {
                    (2.0, look.edge.unwrap_or(card))
                };
                disc(cluster.center, cluster.radius() + width, edge, brush);
                disc(
                    cluster.center,
                    cluster.radius(),
                    look.ground.unwrap_or(t.color("foreground")),
                    brush,
                );
            }
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        bounds_of(
            self.tracks
                .iter()
                .map(|track| track.position)
                .filter(|at| readable(*at)),
        )
    }

    fn rank(&self) -> LabelRank {
        LabelRank::Track
    }
}

impl TrackLayer {
    fn paint_trail(&self, one: &Placed, map: &crate::Projection, t: &Tokens, brush: &mut Brush) {
        const WIDTH: f32 = 2.0;
        let near = one.spot.lon;
        let past = self.track(one).trail.iter().filter(|at| readable(**at));
        // what of it has gone behind a globe is left out
        let shown = past.rev().take_while(|at| map.sees(**at));
        let mut past: Vec<Point<Pixels>> = shown.map(|at| map.at_near(*at, near)).collect();
        past.reverse();
        let Some(&newest) = past.last() else {
            return;
        };
        let color = self.color_of(t, self.track(one), 8);
        let mut head = vec![newest];
        head.extend(one.reported);
        head.push(one.at);
        let view = map.bounds;
        if !self.effects.fade {
            let line: Vec<_> = past.iter().chain(&head[1..]).copied().collect();
            if let Some(path) = lines([line.as_slice()], Stroke::new(WIDTH).round(), view) {
                brush.sketch(path, color.opacity(0.6));
            }
            return;
        }
        let light = t.paint("track-layer.base.rest.trail").opacity.unwrap_or(1.0);
        let along = lengths(&past);
        fading(
            &past,
            &along,
            (0.0, along[along.len() - 1]),
            (WIDTH, 16),
            |back| color.opacity(light * fade_at(1.0 - back)),
            view,
            brush,
        );
        if let Some(path) = lines([head.as_slice()], Stroke::new(WIDTH), view) {
            brush.sketch(path, color.opacity(light));
        }
    }

    fn cluster_id(&self, placed: &[Placed], cluster: &Cluster) -> SharedString {
        format!("cluster-{}", self.track(&placed[cluster.members[0]]).id).into()
    }

    /// The nearest track under the pointer, or a count, which a press comes in on until it falls
    /// apart.
    fn hit(
        &self,
        placed: &[Placed],
        alone: &[usize],
        clusters: &[Cluster],
        side: f32,
        frame: &MapFrame,
    ) -> impl Fn(Point<Pixels>) -> Option<MapHit> + 'static {
        let tracks: Vec<_> = alone
            .iter()
            .map(|&i| (self.track(&placed[i]).id.clone(), placed[i].at))
            .collect();
        let counts: Vec<_> = clusters
            .iter()
            .map(|cluster| {
                let spots = cluster.members.iter().map(|&i| placed[i].spot);
                (
                    self.cluster_id(placed, cluster),
                    cluster.center,
                    cluster.radius(),
                    bounds_of(spots.map(|spot| (spot.lat, spot.lon))),
                )
            })
            .collect();
        let deepest = self.cluster.map_or(0.0, |cluster| cluster.max_zoom + 1.0);
        let state = frame.state.clone();
        move |at| {
            let count = counts
                .iter()
                .find(|(_, center, radius, _)| apart(*center, at) <= radius + 2.0);
            if let Some((id, .., Some(bounds))) = count {
                let (state, bounds) = (state.clone(), *bounds);
                return Some(MapHit::new(id.clone()).act(move |_, cx| {
                    state.update(cx, |state, cx| state.frame(bounds, 48.0, deepest, cx));
                }));
            }
            let near = tracks
                .iter()
                .map(|(id, place)| (id, apart(*place, at)))
                .filter(|(_, away)| *away <= side * 0.5 + 4.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            near.map(|(id, _)| MapHit::new(id.clone()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_follows_the_zoom() {
        assert_eq!(track_scale(2.0), 0.72);
        assert_eq!(track_scale(6.0), 1.0);
        assert_eq!(track_scale(14.0), 1.25);
        assert!((track_scale(8.5) - 1.125).abs() < 1e-6);
    }

    #[test]
    fn a_trail_fades_from_nothing() {
        assert_eq!(fade_at(0.0), 0.0);
        assert!((fade_at(0.4) - 0.16).abs() < 1e-6);
        assert_eq!(fade_at(1.0), 1.0);
    }

    #[test]
    fn nearby_tracks_gather() {
        let at = |x: f32| point(px(x), px(0.0));
        let clusters = gather(&[at(0.0), at(10.0), at(200.0)], 40.0);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].members, [0, 1]);
        assert_eq!(clusters[0].center, at(5.0));
    }

    #[test]
    fn a_grid_gathers_what_comparing_all_would() {
        // spread by a step that shares nothing with the radius
        let places: Vec<_> = (0..400_u32)
            .map(|i| {
                let along = |step: u32| px((i * step % 977) as f32 - 400.0);
                point(along(391), along(617))
            })
            .collect();
        let mut taken = [false; 400];
        let mut expected = Vec::new();
        for i in 0..400 {
            let near = |j: &usize| !taken[*j] && apart(places[*j], places[i]) <= 40.0;
            let members: Vec<usize> = (i..400).filter(near).collect();
            if !taken[i] && members.len() > 1 {
                members.iter().for_each(|&j| taken[j] = true);
                expected.push(members);
            }
        }
        let gathered: Vec<_> = gather(&places, 40.0).into_iter().map(|one| one.members).collect();
        assert!(expected.len() > 20);
        assert_eq!(gathered, expected);
    }

    #[test]
    fn a_pulse_rises_fast_and_dies_away() {
        assert_eq!(pulse_at(0.0).1, 0.0);
        assert_eq!(pulse_at(PULSE_RISE).1, 1.0);
        assert!(pulse_at(0.9).1 < 0.05);
    }
}

//! Invented vector tiles for tests and stories, in the OpenMapTiles schema, and an invented town
//! around a harbor from these tiles. They use no network and no data from other people.

use std::f64::consts::PI;

/// How many units a tile is wide.
const EXTENT: f64 = 4096.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Point = 1,
    Line = 2,
    Area = 3,
}

#[derive(Clone, Debug)]
enum Said {
    Text(String),
    Count(u64),
}

/// A feature of a vector tile: its position, in tiles from the top left, and its properties.
#[derive(Clone, Debug)]
pub struct VectorFeature {
    shape: Shape,
    points: Vec<(f64, f64)>,
    tags: Vec<(&'static str, Said)>,
}

impl VectorFeature {
    fn new(shape: Shape, points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        Self {
            shape,
            points: points.into_iter().collect(),
            tags: Vec::new(),
        }
    }

    pub fn point(at: (f64, f64)) -> Self {
        Self::new(Shape::Point, [at])
    }

    pub fn line(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        Self::new(Shape::Line, points)
    }

    /// An area with one ring. Do not repeat the first point at the end.
    pub fn area(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        Self::new(Shape::Area, points)
    }

    pub fn text(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.tags.push((key, Said::Text(value.into())));
        self
    }

    pub fn count(mut self, key: &'static str, value: u64) -> Self {
        self.tags.push((key, Said::Count(value)));
        self
    }
}

/// The bytes of a vector tile with these layers.
pub fn vector_tile<'a>(layers: impl IntoIterator<Item = (&'a str, Vec<VectorFeature>)>) -> Vec<u8> {
    let mut tile = Vec::new();
    for (name, features) in layers {
        let mut layer = Vec::new();
        held(1, name.as_bytes(), &mut layer);
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for one in features {
            let mut tags = Vec::new();
            for (key, value) in &one.tags {
                number(place_of(key.as_bytes().to_vec(), &mut keys), &mut tags);
                let mut said = Vec::new();
                match value {
                    Said::Text(text) => held(1, text.as_bytes(), &mut said),
                    Said::Count(count) => {
                        number(5 << 3, &mut said);
                        number(*count, &mut said);
                    }
                }
                number(place_of(said, &mut values), &mut tags);
            }
            let mut feature = Vec::new();
            held(2, &tags, &mut feature);
            number(3 << 3, &mut feature);
            number(one.shape as u64, &mut feature);
            held(4, &geometry(&one), &mut feature);
            held(2, &feature, &mut layer);
        }
        keys.iter().for_each(|key| held(3, key, &mut layer));
        values.iter().for_each(|value| held(4, value, &mut layer));
        number(5 << 3, &mut layer);
        number(EXTENT as u64, &mut layer);
        number(15 << 3, &mut layer);
        number(2, &mut layer);
        held(3, &layer, &mut tile);
    }
    tile
}

fn place_of(one: Vec<u8>, of: &mut Vec<Vec<u8>>) -> u64 {
    let known = of.iter().position(|other| *other == one);
    known.unwrap_or_else(|| {
        of.push(one);
        of.len() - 1
    }) as u64
}

fn number(mut value: u64, out: &mut Vec<u8>) {
    while value > 127 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn held(field: u64, bytes: &[u8], out: &mut Vec<u8>) {
    number(field << 3 | 2, out);
    number(bytes.len() as u64, out);
    out.extend(bytes);
}

fn geometry(one: &VectorFeature) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pen = (0, 0);
    for (nth, (x, y)) in one.points.iter().enumerate() {
        match nth {
            0 => number(1 << 3 | 1, &mut out),
            1 => number((one.points.len() as u64 - 1) << 3 | 2, &mut out),
            _ => {}
        }
        let at = ((x * EXTENT).round() as i64, (y * EXTENT).round() as i64);
        for step in [at.0 - pen.0, at.1 - pen.1] {
            number((step << 1 ^ step >> 63) as u64, &mut out);
        }
        pen = at;
    }
    if one.shape == Shape::Area {
        number(1 << 3 | 7, &mut out);
    }
    out
}

/// A road of the invented town, in the units of its plan: east and south of its middle.
struct TownRoad {
    class: &'static str,
    name: &'static str,
    tunnel: bool,
    from: (f64, f64),
    upto: (f64, f64),
}

/// The names its streets are given in turn, those along and those across.
const ALONG: [&str; 7] = [
    "Capstan Street",
    "Chandler Street",
    "Beacon Street",
    "Tiller Street",
    "Herring Street",
    "Anchor Street",
    "Compass Street",
];
const ACROSS: [&str; 7] = [
    "Juniper Lane",
    "Larkspur Lane",
    "Sailmaker Lane",
    "Mooring Lane",
    "Tern Lane",
    "Rigger Lane",
    "Pilot Lane",
];

fn roads() -> Vec<TownRoad> {
    let road = |class, name, from, upto| TownRoad {
        class,
        name,
        tunnel: false,
        from,
        upto,
    };
    let mut roads = Vec::new();
    for nth in -14i32..=14 {
        let on = f64::from(nth) / 5.0;
        let main = nth % 5 == 0;
        let class = if main { "secondary" } else { "minor" };
        let named = |of: [&'static str; 7], grand: [&'static str; 5]| match main {
            true => grand[(nth / 5 + 2) as usize],
            false => of[(nth + 14) as usize % 7],
        };
        let along = [
            "North Dock Road",
            "Mill Road",
            "Harbor Road",
            "Quay Road",
            "Ropewalk Road",
        ];
        let across = [
            "West Avenue",
            "Customs Avenue",
            "Market Avenue",
            "Station Avenue",
            "East Avenue",
        ];
        // the bay lies west of the streets
        roads.push(road(class, named(ALONG, along), (-0.1, on), (2.9, on)));
        let east = 1.4 + on / 2.0;
        roads.push(road(class, named(ACROSS, across), (east, -2.8), (east, 2.8)));
    }
    roads.push(road("primary", "Lighthouse Road", (-4.0, -2.2), (0.2, -0.6)));
    roads.push(road("path", "Heron Walk", (0.6, -1.3), (1.9, -0.4)));
    let ring = "Tidevann Ring";
    roads.push(road("motorway", ring, (3.1, -8.0), (3.1, -0.6)));
    roads.push(TownRoad {
        tunnel: true,
        ..road("motorway", ring, (3.1, -0.6), (3.1, 0.7))
    });
    roads.push(road("motorway", ring, (3.1, 0.7), (3.1, 8.0)));
    roads
}

/// A line of the plan, bent a little so nothing is quite straight.
fn bent(from: (f64, f64), upto: (f64, f64)) -> impl Iterator<Item = (f64, f64)> {
    (0..=24).map(move |nth| {
        let share = f64::from(nth) / 24.0;
        let (a, b) = (from.0 + (upto.0 - from.0) * share, from.1 + (upto.1 - from.1) * share);
        (a + (b * 0.9).sin() * 0.12, b + (a * 0.7).sin() * 0.16)
    })
}

/// How many of the plan's units the world is wide: five are two tiles at depth 14.
const WORLD: f64 = 40_960.0;

/// A part of a street in the invented town, in the form that an app uses. It has the class as in
/// OpenMapTiles, the name, whether it is in a tunnel, and its two ends, with the latitude first.
pub type TownStreet = (&'static str, &'static str, bool, [(f64, f64); 2]);

/// The streets of the invented town around `center`, in the parts between their corners.
pub fn town_streets(center: (f64, f64)) -> Vec<TownStreet> {
    let middle = square(center);
    let place = move |(east, south): (f64, f64)| {
        let (x, y) = (middle.0 + east / WORLD, middle.1 + south / WORLD);
        ((PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees(), x * 360.0 - 180.0)
    };
    let mut streets = Vec::new();
    for road in roads() {
        let line: Vec<_> = bent(road.from, road.upto).map(place).collect();
        let pieces = line.windows(2);
        streets.extend(pieces.map(|pair| (road.class, road.name, road.tunnel, [pair[0], pair[1]])));
    }
    streets
}

/// Where a position is on the world's square, 0 to 1 from its top left.
fn square((lat, lon): (f64, f64)) -> (f64, f64) {
    ((lon + 180.0) / 360.0, (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0)
}

/// The vector tile of the invented town of Harbor at a depth. The town is around `center`, with the
/// latitude first. The tile contains:
///
/// - a bay, a river and parks
/// - streets in a grid that bends, a ring road, and a motorway with a tunnel
/// - a border
/// - the names of the parts of the town and of its streets
pub fn town_tile(center: (f64, f64), z: u8, x: u32, y: u32) -> Vec<u8> {
    let middle = square(center);
    let across = f64::from(1u32 << z);
    let at = |(east, south): (f64, f64)| {
        let place = |middle: f64, by: f64, nth: u32| (middle + by / WORLD) * across - f64::from(nth);
        (place(middle.0, east, x), place(middle.1, south, y))
    };
    let road = |from: (f64, f64), upto: (f64, f64)| VectorFeature::line(bent(from, upto).map(at));
    let blob = |(a, b): (f64, f64), wide: f64, tall: f64| {
        VectorFeature::area((0..40).map(|nth| {
            let turn = f64::from(nth) / 40.0 * 2.0 * PI;
            let out = 1.0 + 0.13 * (turn * 3.0).sin() + 0.06 * (turn * 7.0).cos();
            at((a + turn.cos() * wide * out, b + turn.sin() * tall * out))
        }))
    };
    let water = vec![blob((-3.4, 1.4), 3.0, 1.7).text("class", "ocean")];
    let river = (0..60).map(|nth| f64::from(nth) / 6.0 - 1.0);
    let river = VectorFeature::line(river.map(|a| at((a, 0.9 - a * 0.25 + (a * 1.7).sin() * 0.22))));
    let green = vec![
        blob((1.2, -0.9), 0.34, 0.26)
            .text("class", "grass")
            .text("subclass", "park"),
        blob((-0.9, -1.3), 0.5, 0.3)
            .text("class", "grass")
            .text("subclass", "park"),
        blob((3.6, -2.4), 1.5, 1.0)
            .text("class", "wood")
            .text("subclass", "forest"),
        blob((2.9, 2.8), 1.1, 0.8)
            .text("class", "wood")
            .text("subclass", "forest"),
    ];
    let roads = roads();
    let road_of = |one: &TownRoad| {
        let line = road(one.from, one.upto).text("class", one.class);
        if one.tunnel {
            line.text("brunnel", "tunnel")
        } else {
            line
        }
    };
    let named = roads.iter().filter(|one| !one.name.is_empty());
    let named = named.map(|one| road(one.from, one.upto).text("class", one.class).text("name", one.name));
    let (roads, named) = (roads.iter().map(road_of).collect(), named.collect());
    let border = road((6.0, -9.0), (5.4, 9.0)).count("admin_level", 4);
    let name = |to: (f64, f64), class: &str, rank: u64, name: &str| {
        let place = VectorFeature::point(at(to)).text("class", class).text("name", name);
        place.count("rank", rank)
    };
    let mut names = vec![
        name((0.9, 0.0), "city", 3, "Harbor"),
        name((4.4, 1.1), "town", 8, "Juniper"),
        name((-2.2, -2.3), "village", 11, "Larkspur"),
        name((0.35, 0.72), "suburb", 13, "Old Quay"),
        name((2.1, -1.4), "suburb", 14, "Mill Hill"),
        name((1.9, 1.5), "neighbourhood", 15, "Ropewalk"),
        name((0.3, -1.6), "neighbourhood", 16, "Lantern Row"),
    ];
    // a point is in the one tile it lies in
    names.retain(|one| {
        [one.points[0].0, one.points[0].1]
            .iter()
            .all(|at| (0.0..1.0).contains(at))
    });
    let near = |features: Vec<VectorFeature>| -> Vec<VectorFeature> {
        let shows = |one: &VectorFeature| {
            let side = |of: fn(&(f64, f64)) -> f64| {
                let all = || one.points.iter().map(of);
                all().fold(f64::MAX, f64::min) < 1.1 && all().fold(f64::MIN, f64::max) > -0.1
            };
            side(|at| at.0) && side(|at| at.1)
        };
        features.into_iter().filter(shows).collect()
    };
    vector_tile([
        ("water", near(water)),
        ("waterway", near(vec![river.text("class", "river")])),
        ("landcover", near(green)),
        ("transportation", near(roads)),
        ("transportation_name", near(named)),
        ("boundary", near(vec![border])),
        ("place", names),
    ])
}

//! The overhead pictures the imagery collector brings in, drawn as SVG from a scene and a seed, so
//! the same capture draws the same picture every time. Each scene places what it shows (vessels at a
//! quay, aircraft on an apron) from the seed, and gives the finder's boxes around them.

use serde::{Deserialize, Serialize};

use crate::model::Mark;

/// What a site is pictured as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scene {
    Quay,
    Apron,
    Hall,
}

impl Scene {
    /// What is counted in it: the finder's label, and the word for several.
    pub fn counts(self) -> (&'static str, &'static str) {
        match self {
            Self::Quay => ("vessel", "vessels"),
            Self::Apron => ("aircraft", "aircraft"),
            Self::Hall => ("vehicle", "vehicles"),
        }
    }
}

/// The same seed gives the same numbers, from 0 up to 1 (xorshift).
struct Seeded(u32);

impl Seeded {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn draw(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / 4_294_967_296.0
    }

    /// A whole number from 0 up to `below`.
    fn below(&mut self, below: f64) -> usize {
        (self.draw() * below) as usize
    }
}

pub const WIDTH: f64 = 960.0;
pub const HEIGHT: f64 = 600.0;

/// Something the finder finds, drawn.
struct Thing {
    /// Left, top, width and height.
    at: [f64; 4],
    label: &'static str,
    confidence: f64,
    body: String,
}

/// A vessel seen from above: a hull pointed at one end, along the quay.
fn vessel([x, y, w, h]: [f64; 4], hull: &str) -> String {
    let bow = x + w;
    let shoulder = bow - h * 0.8;
    let hull = format!(
        r##"<path d="M{x},{y} L{shoulder},{y} L{bow},{} L{shoulder},{} L{x},{} Z" fill="{hull}" stroke="#1b2a33" stroke-width="2"/>"##,
        y + h / 2.0,
        y + h,
        y + h,
    );
    let bridge = format!(
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#e8ecef"/>"##,
        x + w * 0.08,
        y + h * 0.22,
        w * 0.18,
        h * 0.56,
    );
    let deck = format!(
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#2e4a5a" opacity="0.6"/>"##,
        x + w * 0.34,
        y + h * 0.3,
        w * 0.36,
        h * 0.4,
    );
    [hull, bridge, deck].concat()
}

/// An aircraft seen from above: a body, wings and a tail.
fn aircraft(x: f64, y: f64, span: f64) -> String {
    let cx = x + span / 2.0;
    let body = format!(
        r##"<rect x="{}" y="{y}" width="{}" height="{span}" rx="{}" fill="#f1f3f4" stroke="#56636b" stroke-width="2"/>"##,
        cx - span * 0.06,
        span * 0.12,
        span * 0.06,
    );
    let (back, front) = (y + span * 0.48, y + span * 0.34);
    let wings = format!(
        r##"<path d="M{x},{back} L{},{back} L{},{front} L{},{front} Z" fill="#dfe3e6" stroke="#56636b" stroke-width="2"/>"##,
        x + span,
        cx + span * 0.06,
        cx - span * 0.06,
    );
    let tail = y + span * 0.95;
    let tail = format!(
        r##"<path d="M{},{tail} L{},{tail} L{cx},{} Z" fill="#dfe3e6" stroke="#56636b" stroke-width="2"/>"##,
        cx - span * 0.22,
        cx + span * 0.22,
        y + span * 0.82,
    );
    [body, wings, tail].concat()
}

/// A quay on the water: sheds along the shore, and the vessels alongside it or anchored off it.
fn quay(random: &mut Seeded) -> (String, Vec<Thing>) {
    let shore = 230.0;
    let mut ground = format!(
        r##"<rect width="{WIDTH}" height="{HEIGHT}" fill="#2f5d73"/><rect width="{WIDTH}" height="{shore}" fill="#8d8a80"/><rect y="{}" width="{WIDTH}" height="14" fill="#5d5a52"/>"##,
        shore - 14.0,
    );
    for index in 0..5 {
        let x = 40.0 + f64::from(index) * 180.0 + random.draw() * 30.0;
        let y = 40.0 + random.draw() * 30.0;
        let (w, h) = (120.0 + random.draw() * 30.0, 110.0 + random.draw() * 30.0);
        ground += &format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#a7a196" stroke="#6e685f" stroke-width="2"/>"##
        );
    }
    for index in 0..9 {
        let (x, y) = (40.0 + f64::from(index) * 100.0, shore - 40.0);
        ground += &format!(r##"<rect x="{x}" y="{y}" width="14" height="14" fill="#c9a227"/>"##);
    }
    let mut things = Vec::new();
    for index in 0..2 + random.below(2.0) {
        let (w, h) = (230.0 + random.draw() * 90.0, 54.0 + random.draw() * 16.0);
        let x = 30.0 + index as f64 * 310.0 + random.draw() * 40.0;
        let at = [x, shore + 6.0, w, h];
        things.push(Thing {
            at,
            label: "vessel",
            confidence: 0.82 + random.draw() * 0.16,
            body: vessel(at, "#7a2e2e"),
        });
    }
    for index in 0..random.below(3.0) {
        let (w, h) = (150.0 + random.draw() * 60.0, 38.0 + random.draw() * 10.0);
        let x = 80.0 + random.draw() * (WIDTH - 320.0);
        let y = 380.0 + index as f64 * 90.0 + random.draw() * 30.0;
        let at = [x, y, w, h];
        things.push(Thing {
            at,
            label: "vessel",
            confidence: 0.55 + random.draw() * 0.3,
            body: vessel(at, "#334d2e"),
        });
    }
    (ground, things)
}

/// An apron beside a runway: hangars at the top, aircraft parked in their stands.
fn apron(random: &mut Seeded) -> (String, Vec<Thing>) {
    let mut ground = format!(
        r##"<rect width="{WIDTH}" height="{HEIGHT}" fill="#6f7a5c"/><rect y="120" width="{WIDTH}" height="330" fill="#9a9c98"/><rect y="480" width="{WIDTH}" height="80" fill="#4b4e50"/>"##
    );
    for index in 0..12 {
        let x = 20 + index * 80;
        ground += &format!(r##"<rect x="{x}" y="516" width="44" height="6" fill="#e8e6df"/>"##);
    }
    for index in 0..3 {
        let x = 60 + index * 300;
        ground += &format!(
            r##"<rect x="{x}" y="20" width="220" height="90" fill="#b8b5ad" stroke="#77736b" stroke-width="2"/>"##
        );
    }
    for index in 0..6 {
        let x = 40 + index * 150;
        ground += &format!(r##"<rect x="{x}" y="140" width="4" height="290" fill="#e2c044"/>"##);
    }
    let things = (0..2 + random.below(3.0)).map(|index| {
        let span = 110.0 + random.draw() * 30.0;
        let x = 60.0 + index as f64 * 190.0 + random.draw() * 20.0;
        let y = 160.0 + random.draw() * 120.0;
        Thing {
            at: [x, y, span, span],
            label: "aircraft",
            confidence: 0.78 + random.draw() * 0.2,
            body: aircraft(x, y, span),
        }
    });
    let things = things.collect();
    (ground, things)
}

/// A hall of servers seen from above: roofs with their cooling units, a yard and a fence.
fn hall(random: &mut Seeded) -> (String, Vec<Thing>) {
    let ground = format!(
        r##"<rect width="{WIDTH}" height="{HEIGHT}" fill="#7d8a6a"/><rect x="40" y="40" width="{}" height="{}" fill="none" stroke="#3d4436" stroke-width="4" stroke-dasharray="12 8"/><rect x="80" y="430" width="800" height="110" fill="#8f8e88"/>"##,
        WIDTH - 80.0,
        HEIGHT - 80.0,
    );
    let mut things = Vec::new();
    for index in 0..2 + random.below(2.0) {
        let (x, y, w, h) = (90 + index * 270, 90, 230, 300);
        let mut body = format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#e6e4de" stroke="#6b6962" stroke-width="2"/>"##
        );
        for unit in 0..8 {
            let (x, y) = (x + 20 + unit % 4 * 50, y + 30 + unit / 4 * 120);
            body += &format!(r##"<rect x="{x}" y="{y}" width="36" height="80" fill="#cfd3d6" stroke="#80868b"/>"##);
        }
        things.push(Thing {
            at: [x as f64, y as f64, f64::from(w), f64::from(h)],
            label: "building",
            confidence: 0.9 + random.draw() * 0.09,
            body,
        });
    }
    for _ in 0..random.below(3.0) {
        let (x, y) = (120.0 + random.draw() * 600.0, 455.0);
        things.push(Thing {
            at: [x, y, 90.0, 40.0],
            label: "vehicle",
            confidence: 0.5 + random.draw() * 0.35,
            body: format!(
                r##"<rect x="{x}" y="{y}" width="90" height="40" fill="#d8d2c4" stroke="#4d4a43" stroke-width="2"/>"##
            ),
        });
    }
    (ground, things)
}

/// The picture of `scene` drawn from `seed` as SVG, and the finder's box around each thing in it.
pub fn picture(scene: Scene, seed: u32) -> (String, Vec<Mark>) {
    let random = &mut Seeded::new(seed);
    let (ground, things) = match scene {
        Scene::Quay => quay(random),
        Scene::Apron => apron(random),
        Scene::Hall => hall(random),
    };
    let bodies: String = things.iter().map(|thing| thing.body.as_str()).collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}" width="{WIDTH}" height="{HEIGHT}">{ground}{bodies}</svg>"#
    );
    let marks = things.iter().enumerate().map(|(index, thing)| {
        let [x, y, w, h] = thing.at;
        Mark {
            id: format!("m{}", index + 1).into(),
            x: ((x - 6.0) / WIDTH).max(0.0),
            y: ((y - 6.0) / HEIGHT).max(0.0),
            w: ((w + 12.0) / WIDTH).min(1.0),
            h: ((h + 12.0) / HEIGHT).min(1.0),
            label: Some(thing.label.into()),
            confidence: Some((thing.confidence * 100.0).round() / 100.0),
        }
    });
    (svg, marks.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::sha256;

    /// Against the pictures the web draws from the same seeds.
    #[test]
    fn a_seed_draws_the_webs_own_picture() {
        let drawn = |scene, seed| {
            let (svg, marks) = picture(scene, seed);
            (svg.len(), sha256(svg.as_bytes())[..16].to_owned(), marks.len())
        };
        assert_eq!(drawn(Scene::Quay, 1_794_978_000), (3021, "6611804b54a5d329".into(), 3));
        assert_eq!(drawn(Scene::Apron, 7), (2756, "55b73ace582ef8a6".into(), 2));
        assert_eq!(drawn(Scene::Hall, 42), (1975, "d9b56d302993301e".into(), 4));
    }

    #[test]
    fn the_finder_boxes_what_is_there() {
        let marks = picture(Scene::Hall, 42).1;
        let labels: Vec<_> = marks.iter().filter_map(|mark| mark.label.clone()).collect();
        assert_eq!(labels, ["building", "building", "vehicle", "vehicle"]);
        assert_eq!(
            (marks[0].x, marks[0].y, marks[0].w, marks[0].h),
            (0.0875, 0.14, 0.2520833333333333, 0.52)
        );
        assert_eq!(marks[3].confidence, Some(0.7));
    }
}

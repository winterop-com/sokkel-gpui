//! The more detailed coasts, as packed by scripts/world.py. Each polygon is read only when it is
//! drawn.

use crate::MapBounds;
use crate::camera::mercator;

/// One polygon of a file, not read yet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Polygon {
    pub bounds: MapBounds,
    /// Steps in a degree, and where the points count from.
    steps: f64,
    corner: (i64, i64),
    rings: usize,
    points: Reader,
}

#[derive(Clone, Copy, Debug)]
struct Reader(&'static [u8]);

impl Reader {
    fn number(&mut self) -> i64 {
        let (mut value, mut shift) = (0, 0);
        while let [byte, rest @ ..] = self.0 {
            self.0 = rest;
            value |= i64::from(byte & 127) << shift;
            shift += 7;
            if *byte < 128 {
                break;
            }
        }
        value
    }

    fn signed(&mut self) -> i64 {
        let value = self.number();
        if value & 1 == 0 { value / 2 } else { -(value + 1) / 2 }
    }
}

/// The polygons of a file the crate carries.
pub(crate) fn polygons(file: &'static [u8]) -> impl Iterator<Item = Polygon> {
    let mut file = Reader(file);
    let steps = file.number() as f64;
    std::iter::from_fn(move || {
        let length = file.number() as usize;
        let (own, rest) = file.0.split_at_checked(length).filter(|_| length > 0)?;
        file.0 = rest;
        let mut points = Reader(own);
        let (west, south) = (points.signed(), points.signed());
        let (wide, tall) = (points.number(), points.number());
        let rings = points.number() as usize;
        Some(Polygon {
            bounds: [west, south, west + wide, south + tall].map(|side| side as f64 / steps),
            steps,
            corner: (west, south),
            rings,
            points,
        })
    })
}

impl Polygon {
    /// Its rings on the world's square, each with its first point said again at its end.
    pub fn rings(self) -> Vec<Vec<(f64, f64)>> {
        let mut points = self.points;
        let read = |_| {
            let (mut x, mut y) = self.corner;
            let count = points.number() as usize;
            let mut ring = Vec::with_capacity(count + 1);
            for _ in 0..count {
                (x, y) = (x + points.signed(), y + points.signed());
                ring.push(mercator((y as f64 / self.steps, x as f64 / self.steps)));
            }
            ring.extend(ring.first().copied());
            ring
        };
        (0..self.rings).map(read).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_polygon_is_read_from_its_corner_on() {
        // tenths of a degree: a triangle from (-0.1, 0.0) with 200 steps east of it
        let file: &[u8] = &[10, 14, 1, 0, 200, 1, 3, 1, 3, 0, 0, 144, 3, 0, 0, 6];
        let all: Vec<_> = polygons(file.to_vec().leak()).collect();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].bounds, [-0.1, 0.0, 19.9, 0.3]);
        let rings = all[0].rings();
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 4);
        assert_eq!(rings[0][2], mercator((0.3, 19.9)));
        assert_eq!(rings[0][0], rings[0][3]);
    }

    #[test]
    fn the_coasts_the_crate_carries_are_whole() {
        for (file, polygons_in, points) in [
            (&include_bytes!("../assets/world-50m.bin")[..], 1400, 90_000),
            (&include_bytes!("../assets/world-10m.bin")[..], 4000, 500_000),
        ] {
            let mut left = 0;
            let all: Vec<_> = polygons(file).collect();
            for one in &all {
                let rings = one.rings();
                left += rings.iter().map(Vec::len).sum::<usize>();
                let [west, south, east, north] = one.bounds;
                let (from, upto) = (mercator((north, west)), mercator((south, east)));
                assert!(rings[0].iter().all(|&(x, y)| {
                    (from.0..=upto.0).contains(&x) && (from.1 - 1e-12..=upto.1 + 1e-12).contains(&y)
                }));
            }
            assert!(all.len() > polygons_in && left > points, "{} of {left}", all.len());
        }
    }
}

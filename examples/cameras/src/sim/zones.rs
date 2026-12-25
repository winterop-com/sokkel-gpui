//! What the zones see, as the web's `sim/zones.ts` finds it: a thing's foot entering a region, or
//! crossing a line, second by second.

use std::collections::HashMap;

use super::world::{Label, seen_at};
use crate::data::{ZoneKind, ZoneRow};

/// Whether a point is inside a closed shape (even-odd).
pub fn inside([x, y]: [f64; 2], shape: &[[f64; 2]]) -> bool {
    let mut found = false;
    let mut j = shape.len().wrapping_sub(1);
    for (i, &[xi, yi]) in shape.iter().enumerate() {
        let [xj, yj] = shape[j];
        if (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi {
            found = !found;
        }
        j = i;
    }
    found
}

/// Whether the segments a-b and c-d cross.
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// One thing a zone saw: a foot that entered it or crossed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit<'a> {
    pub zone: &'a ZoneRow,
    pub detection: String,
    pub label: Label,
    pub at: f64,
}

/// Every hit on a camera's zones from `from` to `to`, a second apart.
pub fn hits_between<'a>(camera: &str, zones: &'a [ZoneRow], from: f64, to: f64) -> Vec<Hit<'a>> {
    let watched: Vec<&ZoneRow> = zones.iter().filter(|zone| zone.camera == camera).collect();
    if watched.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let feet = |t: f64| -> HashMap<String, [f64; 2]> {
        seen_at(camera, t)
            .into_iter()
            .map(|seen| (seen.id, seen.foot))
            .collect()
    };
    let mut before = feet(from.floor());
    let mut t = from.floor() + 1.0;
    while t <= to {
        let seen = seen_at(camera, t);
        for one in &seen {
            let Some(&was) = before.get(&one.id) else {
                continue;
            };
            for zone in &watched {
                if !zone.labels.contains(&one.label) {
                    continue;
                }
                let hit = match zone.kind {
                    ZoneKind::Region => inside(one.foot, &zone.points) && !inside(was, &zone.points),
                    ZoneKind::Line => zone
                        .points
                        .windows(2)
                        .any(|pair| crosses(was, one.foot, pair[0], pair[1])),
                };
                if hit {
                    hits.push(Hit {
                        zone,
                        detection: one.id.clone(),
                        label: one.label,
                        at: t,
                    });
                }
            }
        }
        before = seen.into_iter().map(|one| (one.id, one.foot)).collect();
        t += 1.0;
    }
    hits
}

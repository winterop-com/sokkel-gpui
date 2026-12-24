//! The simulated world the collectors read: each vessel and aircraft goes round its route at its
//! speed, so where it is follows from the clock alone.

use sha2::{Digest, Sha256};
use sokkel_gpui_tracking::{KNOT, Position, bearing, distance};

use crate::model::Route;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    pub position: Position,
    /// Degrees from true north.
    pub course: f64,
    pub knots: f64,
}

/// How much faster than the clock the world goes, so a vessel's lap takes a quarter of an hour
/// rather than half a day and an aircraft's a few minutes, while the reports still say their true
/// speeds.
fn pace(knots: f64) -> f64 {
    if knots < 60.0 { 30.0 } else { 3.0 }
}

/// Where a moving entity is at `at`, going round its route; none for a route that goes nowhere.
pub fn fix_at(route: &Route, at: i64) -> Option<Fix> {
    let points = &route.points;
    if points.len() < 2 {
        return None;
    }
    let onward = points.iter().cycle().skip(1);
    let legs: Vec<_> = points
        .iter()
        .zip(onward)
        .map(|(from, to)| (*from, *to, distance(*from, *to)))
        .collect();
    let lap: f64 = legs.iter().map(|leg| leg.2).sum();
    let knots = route.knots;
    if lap == 0.0 {
        return None;
    }
    let mut along = (at as f64 / 1000.0 * pace(knots) * knots * KNOT) % lap;
    let leg = legs.iter().find(|(_, _, meters)| {
        let here = along <= *meters;
        if !here {
            along -= meters;
        }
        here
    });
    // rounding may leave a hair past the last leg
    let (from, to, meters) = leg.or(legs.last())?;
    let share = if *meters == 0.0 { 0.0 } else { (along / meters).min(1.0) };
    Some(Fix {
        position: (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share),
        course: bearing(*from, *to).round(),
        knots,
    })
}

/// The SHA-256 of a capture's content, in hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::seeded;
    use sokkel_gpui::Zone;

    const NOW: i64 = 1_794_992_400_000;

    /// Against where the web's own clockwork puts them at that moment.
    #[test]
    fn a_route_is_gone_round_by_the_clock() {
        let world = seeded(NOW, &Zone::utc());
        let fix = |id: &str| {
            let entity = world.entities.iter().find(|entity| entity.id == id).unwrap();
            fix_at(entity.route.as_ref().unwrap(), NOW).unwrap()
        };
        let near = |fix: Fix, lat: f64, lon: f64, course: f64| {
            let off = (fix.position.0 - lat).abs() + (fix.position.1 - lon).abs();
            assert!(off < 1e-9 && fix.course == course, "not where the web puts it");
        };
        near(fix("silver-tern"), 60.91956545591613, 4.472825908062908, 160.0);
        near(fix("kelp-runner"), 61.0659523916964, 4.264476173285772, 322.0);
        near(fix("gwc214"), 55.978737570294044, 21.931833321502847, 48.0);
        near(fix("gwc377"), 55.49211751395248, 20.878128475093945, 233.0);
    }

    #[test]
    fn a_route_that_goes_nowhere_has_no_place() {
        let route = |points: Vec<Position>| Route { points, knots: 9.0 };
        assert_eq!(fix_at(&route(vec![]), NOW), None);
        assert_eq!(fix_at(&route(vec![(60.0, 5.0)]), NOW), None);
        assert_eq!(fix_at(&route(vec![(60.0, 5.0), (60.0, 5.0)]), NOW), None);
    }

    #[test]
    fn a_hash_is_the_standards_own() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

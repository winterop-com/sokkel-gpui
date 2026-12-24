//! Where the captures put the case's vessels and aircraft: the AIS sentences and the flight feed's
//! answers read as a receiver reads them, in the order they were taken.

use sokkel_gpui::{TrackAffiliation, TrackKind};
use sokkel_gpui_maps::Track;
use sokkel_gpui_tracking::{AisDecoder, Position, parse_readsb};

use crate::model::{Capture, Content, Entity, SourceKind};

/// How many positions a trail keeps.
const TRAIL: usize = 40;

/// What the captures of one kind of source hold, the oldest first.
fn texts(captures: &[Capture], kind: SourceKind) -> impl Iterator<Item = (&str, i64)> {
    let mut mine: Vec<_> = captures.iter().filter(|capture| capture.kind == Some(kind)).collect();
    mine.sort_by_key(|capture| capture.at);
    mine.into_iter().filter_map(|capture| match &capture.content {
        Content::Text(text) => Some((text.as_ref(), capture.at)),
        _ => None,
    })
}

fn drawn(entity: &Entity, last: Position, affiliation: TrackAffiliation, kind: TrackKind) -> Track {
    Track::new(entity.id.clone(), last, affiliation, kind).label(entity.name.clone())
}

fn vessels(captures: &[Capture], entities: &[Entity]) -> Vec<Track> {
    let mut decoder = AisDecoder::new().trail(TRAIL);
    for (text, at) in texts(captures, SourceKind::Ais) {
        decoder.push(text, at);
    }
    let placed = decoder.tracks().into_iter().filter_map(|report| {
        let mmsi: u32 = report.id.parse().ok()?;
        let entity = entities.iter().find(|entity| entity.mmsi == Some(mmsi))?;
        let track = drawn(entity, report.position, TrackAffiliation::Unknown, TrackKind::Vessel).trail(report.trail);
        Some(match report.heading {
            Some(heading) => track.heading(heading as f32),
            None => track,
        })
    });
    placed.collect()
}

fn aircraft(captures: &[Capture], entities: &[Entity]) -> Vec<Track> {
    // the latest report of each, and the ones before it as its trail
    let mut seen: Vec<(sokkel_gpui_tracking::Track, Vec<Position>)> = Vec::new();
    for (text, _) in texts(captures, SourceKind::Flights) {
        let Ok(answer) = serde_json::from_str(text) else {
            continue;
        };
        for report in parse_readsb(&answer) {
            match seen.iter_mut().find(|(last, _)| last.id == report.id) {
                Some((last, trail)) => {
                    trail.push(report.position);
                    *last = report;
                }
                None => {
                    let trail = vec![report.position];
                    seen.push((report, trail));
                }
            }
        }
    }
    let placed = seen.into_iter().filter_map(|(report, trail)| {
        let hex = report.id.trim_start_matches('~');
        let is = |entity: &&Entity| entity.hex.as_ref().is_some_and(|own| own.eq_ignore_ascii_case(hex));
        let entity = entities.iter().find(is)?;
        let past = trail.len().saturating_sub(TRAIL);
        let mut track = drawn(entity, report.position, TrackAffiliation::Neutral, TrackKind::Aircraft)
            .trail(trail[past..].iter().copied());
        track.heading = report.heading.map(|heading| heading as f32);
        track.speed = report.speed;
        Some(track)
    });
    placed.collect()
}

/// The vessels, then the aircraft, each at its last report with the way it came.
pub fn placed(captures: &[Capture], entities: &[Entity]) -> Vec<Track> {
    [vessels(captures, entities), aircraft(captures, entities)].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::desk;
    use crate::sim::fix_at;

    #[test]
    fn the_captures_place_what_the_world_has() {
        let desk = desk();
        for (case, source, kind) in [
            ("harbor", "harbor-ais", TrackKind::Vessel),
            ("juniper", "juniper-flights", TrackKind::Aircraft),
        ] {
            let view = desk.view(case).unwrap();
            let last = view.source(source).unwrap().last_run.unwrap();
            assert_eq!(view.placed().len(), 2);
            for track in view.placed() {
                let fix = fix_at(view.entity(&track.id).unwrap().route.as_ref().unwrap(), last).unwrap();
                let off = (track.position.0 - fix.position.0).abs() + (track.position.1 - fix.position.1).abs();
                assert!(
                    off < 1e-4 && track.kind == kind,
                    "{} is not where it was seen",
                    track.id
                );
                assert!(track.trail.len() >= 4);
            }
        }
        assert!(desk.view("larkspur").unwrap().placed().is_empty());
    }
}

//! The picture the views draw: what every source read, at one moment, as the map's layers, the
//! roster's rows and the wall's counts. Every id is `source:id`, so a selection names its source and
//! means the same thing in every window.

use std::cmp::Reverse;
use std::rc::Rc;

use gpui::{App, SharedString};
use serde_json::Value;
use sokkel_gpui::{RosterTrack, TrackAffiliation, TrackKind, numbers};
use sokkel_gpui_maps::{MapBounds, MapFeature, MapLink, MapTone, SensorCone, Zone};
use sokkel_gpui_tracking::{
    AltitudeBand, FOOT, FlowLink, Incident, IncidentKind, IncidentSeverity, KNOT, Position, Satellite, Track,
    footprint, ground_track, satellite_tracks,
};

use crate::sources::Reading;

/// How long an earthquake stays in the picture after it happened, in milliseconds.
const QUAKE_SHOWN: i64 = 24 * 3_600_000;

/// How far a radar of the coast reaches, in meters.
const RADAR: f64 = 55_000.0;

/// What a moving thing is, which says how its motion is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    Vessel,
    Aircraft,
    Satellite,
    Host,
}

impl Mover {
    /// What a source's tracks are.
    fn of(source: &str) -> Self {
        match source {
            "flights" => Self::Aircraft,
            "satellites" => Self::Satellite,
            "machine" => Self::Host,
            _ => Self::Vessel,
        }
    }
}

/// An incident that holds, under the key a selection names it by.
#[derive(Clone, Debug)]
pub struct Held {
    pub key: SharedString,
    pub incident: Incident,
}

/// What a selection names.
#[derive(Clone, Copy, Debug)]
pub enum Picked<'a> {
    Track { track: &'a Track, mover: Mover },
    Incident(&'a Incident),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub vessels: usize,
    pub aircraft: usize,
    pub satellites: usize,
    pub incidents: usize,
    pub hosts: usize,
}

#[derive(Default)]
pub struct Picture {
    // the moving things, by source, as the map draws them
    pub flights: Vec<sokkel_gpui_maps::Track>,
    pub vessels: Vec<sokkel_gpui_maps::Track>,
    pub satellites: Vec<sokkel_gpui_maps::Track>,
    pub hosts: Vec<sokkel_gpui_maps::Track>,
    /// The warned areas.
    pub zones: Vec<Zone>,
    /// Each earthquake as a disc sized by its magnitude.
    pub quakes: Vec<SensorCone>,
    /// What the station and the coast's radars cover.
    pub cover: Vec<SensorCone>,
    pub disasters: Rc<[MapFeature]>,
    /// The machine's connections, from home to each host.
    pub links: Vec<MapLink>,
    /// The selected satellite's path over the ground, behind and ahead.
    pub path: Rc<[MapFeature]>,
    /// Every moving thing as a roster row.
    pub roster: Vec<RosterTrack>,
    /// Every incident that holds, the gravest first.
    pub incidents: Rc<Vec<Held>>,
    pub counts: Counts,
    /// The tracks as they were read, by source.
    read: Vec<(&'static str, Vec<Track>)>,
}

/// The tone each severity is drawn in on the map: the graver, the more it warns.
fn severity_tone(severity: IncidentSeverity) -> MapTone {
    match severity {
        IncidentSeverity::Extreme => MapTone::Hostile,
        IncidentSeverity::Severe => MapTone::Unknown,
        IncidentSeverity::Moderate => MapTone::Pending,
        IncidentSeverity::Minor => MapTone::Neutral,
        IncidentSeverity::Unknown => MapTone::Plain,
    }
}

/// A band by the name its color is found by.
pub fn band_key(band: AltitudeBand) -> &'static str {
    match band {
        AltitudeBand::Ground => "ground",
        AltitudeBand::Low => "low",
        AltitudeBand::Medium => "medium",
        AltitudeBand::High => "high",
    }
}

/// Its name, where it has one: its number says little on a map.
fn label_of(track: &Track) -> Option<SharedString> {
    let callsign = || track.text("callsign").map(|name| name.to_owned().into());
    track.label.clone().or_else(callsign)
}

pub fn name_of(track: &Track) -> SharedString {
    label_of(track).unwrap_or_else(|| track.id.to_uppercase().into())
}

/// A track's motion in a line: its speed, its heading and, in the air or in orbit, its height.
pub fn motion_of(track: &Track, mover: Mover, cx: &App) -> String {
    if mover == Mover::Host {
        let place = track.text("place").or(track.text("address"));
        return place.unwrap_or_default().to_owned();
    }
    let height = match mover {
        Mover::Satellite => track.altitude.map(|height| format!("{} km", (height / 1000.0).round())),
        Mover::Aircraft => Some(match AltitudeBand::of(track) {
            Some(AltitudeBand::Ground) => "Ground".to_owned(),
            _ => {
                let feet = (track.altitude.unwrap_or(0.0) / FOOT).round();
                format!("{} ft", numbers::number(feet, cx))
            }
        }),
        _ => None,
    };
    let speed = match mover {
        // the one along its orbit
        Mover::Satellite => track
            .number("velocity")
            .map(|speed| format!("{} km/s", numbers::to_fixed(speed / 1000.0, 1))),
        _ => track.speed.map(|speed| format!("{} kn", (speed / KNOT).round())),
    };
    let heading = track.heading.map(|heading| format!("{:03}°", heading.round()));
    let parts = [speed, heading, height].into_iter().flatten();
    parts.collect::<Vec<_>>().join(" · ")
}

/// A property's name as a list writes it: `catalogNumber` is `Catalog number`.
fn term_of(name: &str) -> String {
    let mut words = String::new();
    let mut before = ' ';
    for letter in name.chars() {
        match letter {
            '_' => words.push(' '),
            letter => {
                if letter.is_ascii_uppercase() && before.is_ascii_lowercase() {
                    words.push(' ');
                }
                words.extend(letter.to_lowercase());
            }
        }
        before = letter;
    }
    let Some(first) = words.chars().next() else {
        return words;
    };
    first.to_uppercase().chain(words.chars().skip(1)).collect()
}

/// What a feed says of a track beyond where it is: its first few properties, numbers rounded.
pub fn facts_of(track: &Track) -> Vec<(String, String)> {
    let told = |(name, value): &(&String, &Value)| {
        !value.is_null() && **value != "" && *name != "epoch" && *name != "velocity"
    };
    let written = |value: &Value| match value {
        Value::Number(number) => {
            let number = number.as_f64().unwrap_or_default();
            ((number * 100.0).round() / 100.0).to_string()
        }
        Value::String(words) => words.clone(),
        other => other.to_string(),
    };
    let facts = track.properties.iter().filter(told).take(7);
    facts.map(|(name, value)| (term_of(name), written(value))).collect()
}

fn drawn(source: &str, track: &Track) -> sokkel_gpui_maps::Track {
    let kind = match track.kind {
        TrackKind::Vehicle => TrackKind::Other,
        kind => kind,
    };
    let id = format!("{source}:{}", track.id);
    let mut one = sokkel_gpui_maps::Track::new(id, track.position, track.affiliation, kind);
    one.heading = track.heading.map(|heading| heading as f32);
    one.label = label_of(track);
    one.trail.clone_from(&track.trail);
    one
}

fn row(source: &str, track: &Track, state: &'static str, cx: &App) -> RosterTrack {
    let id = format!("{source}:{}", track.id);
    RosterTrack::new(id, name_of(track), track.kind, track.affiliation)
        .code(track.id.clone())
        .heading(track.heading.map(|heading| heading as f32))
        .states([state])
        .detail(motion_of(track, Mover::of(source), cx))
        .updated_at(track.updated_at)
}

/// How far an earthquake's disc reaches, in meters: it nearly doubles with each magnitude, from
/// 50 km at 2.5.
fn quake_reach(magnitude: Option<f64>) -> f64 {
    50_000.0 * 1.9_f64.powf(magnitude.unwrap_or(2.5) - 2.5)
}

fn lines(paths: Vec<Vec<Position>>, part: &str) -> Vec<MapFeature> {
    let paths = paths.into_iter().filter(|path| path.len() > 1).enumerate();
    paths
        .map(|(at, path)| MapFeature::line(format!("{part}-{at}"), path))
        .collect()
}

/// A box round a position, `reach` degrees each way and wider toward the poles.
pub fn box_round((lat, lon): Position, reach: f64) -> MapBounds {
    let wide = reach / lat.to_radians().cos().max(0.3);
    [
        lon - wide,
        (lat - reach).max(-80.0),
        lon + wide,
        (lat + reach).min(84.0),
    ]
}

impl Picture {
    /// The picture of what the sources hold at a moment, with the selected thing's extras drawn.
    pub fn of<'a>(data: impl Fn(&str) -> Option<&'a Reading>, at: i64, selected: Option<&str>, cx: &App) -> Self {
        let tracks = |id| match data(id) {
            Some(Reading::Tracks(tracks)) => tracks.as_slice(),
            _ => &[],
        };
        let incidents = |id| match data(id) {
            Some(Reading::Incidents(incidents)) => incidents.as_slice(),
            _ => &[],
        };
        let catalog: &[Satellite] = match data("satellites") {
            Some(Reading::Satellites(satellites)) => satellites,
            _ => &[],
        };
        let stationed = match data("station") {
            Some(Reading::Station(track)) => Some(track.as_ref()),
            _ => None,
        };
        let (hosts, flows): (&[Track], &[FlowLink]) = match data("machine") {
            Some(Reading::Machine(read)) => (&read.0, &read.1),
            _ => (&[], &[]),
        };

        let aircraft = tracks("flights");
        let (sensors, mut afloat): (Vec<Track>, Vec<Track>) = tracks("vessels")
            .iter()
            .cloned()
            .partition(|track| track.kind == TrackKind::Sensor);
        let vessels = afloat.len();
        let radars = sensors.iter().map(|sensor| {
            SensorCone::new(format!("radar:{}", sensor.id), sensor.position, RADAR).tone(MapTone::Friend)
        });
        let mut cover: Vec<_> = radars.collect();
        afloat.extend(sensors);

        // the station as its position service says it, over where its elements would place it
        let mut in_orbit = satellite_tracks(catalog, at);
        in_orbit.retain(|track| stationed.is_none_or(|station| track.id != station.id));
        for track in &mut in_orbit {
            track.affiliation = TrackAffiliation::Neutral;
        }
        if let Some(station) = stationed {
            in_orbit.push(Track {
                affiliation: TrackAffiliation::Friend,
                label: Some("Station".into()),
                ..station.clone()
            });
        }
        let picked = selected.and_then(|key| key.strip_prefix("satellites:"));
        let first = stationed.map_or_else(|| in_orbit.first().map(|track| &track.id), |station| Some(&station.id));
        let seen = in_orbit
            .iter()
            .filter(|track| Some(&track.id) == first || Some(track.id.as_ref()) == picked);
        cover.extend(seen.filter_map(|track| {
            let range = footprint(track, 0.0)?;
            Some(SensorCone::new(format!("view:{}", track.id), track.position, range).tone(MapTone::Friend))
        }));

        let held = |source: &'static str, lasting: Option<i64>| {
            let holds = move |incident: &&Incident| {
                let over = lasting.filter(|_| incident.until.is_none());
                incident.holds_at(at) && over.is_none_or(|lasting| incident.at + lasting >= at)
            };
            incidents(source).iter().filter(holds).map(move |incident| Held {
                key: format!("{source}:{}", incident.id).into(),
                incident: incident.clone(),
            })
        };
        let mut all: Vec<Held> = held("quakes", Some(QUAKE_SHOWN))
            .chain(held("disasters", None))
            .chain(held("warnings", None))
            .collect();
        all.sort_by_key(|held| Reverse((held.incident.severity, held.incident.at)));

        let zones = all.iter().filter_map(|held| {
            let area = held.incident.area.clone()?;
            let zone = Zone::polygons(held.key.clone(), area).label(held.incident.label.clone());
            Some(zone.tone(severity_tone(held.incident.severity)))
        });
        let from = |source: &'static str| all.iter().filter(move |held| held.key.starts_with(source));
        let quakes = from("quakes:").filter(|held| held.incident.kind == IncidentKind::Earthquake);
        let quakes = quakes.map(|held| {
            let one = &held.incident;
            let cone = SensorCone::new(held.key.clone(), one.position, quake_reach(one.magnitude));
            cone.tone(severity_tone(one.severity))
        });
        let disasters = from("disasters:").map(|held| {
            let point = MapFeature::point(held.key.clone(), held.incident.position);
            point.label(held.incident.label.clone())
        });
        let path = picked.and_then(|id| catalog.iter().find(|one| one.id == id));
        let path = path.map(|one| ground_track(one, at)).map(|track| {
            let mut path = lines(track.past, "past");
            path.extend(lines(track.future, "future"));
            path
        });

        let busiest = flows.iter().map(|link| link.rate.sum()).fold(1.0, f64::max);
        let links = flows.iter().map(|link| {
            MapLink::new(format!("link:{}", link.id), link.from, link.to)
                .tone(MapTone::Friend)
                .rate((link.rate.sum() / busiest) as f32)
        });

        let roster = afloat[..vessels]
            .iter()
            .map(|track| row("vessels", track, "Vessel", cx));
        let roster = roster.chain(aircraft.iter().map(|track| row("flights", track, "Aircraft", cx)));
        let roster = roster.chain(in_orbit.iter().map(|track| row("satellites", track, "Satellite", cx)));
        Self {
            flights: aircraft
                .iter()
                .map(|track| match AltitudeBand::of(track) {
                    Some(band) => drawn("flights", track).band(band_key(band)),
                    None => drawn("flights", track),
                })
                .collect(),
            vessels: afloat.iter().map(|track| drawn("vessels", track)).collect(),
            satellites: in_orbit.iter().map(|track| drawn("satellites", track)).collect(),
            hosts: hosts
                .iter()
                .map(|track| sokkel_gpui_maps::Track {
                    kind: TrackKind::Sensor,
                    ..drawn("machine", track)
                })
                .collect(),
            zones: zones.collect(),
            quakes: quakes.collect(),
            cover,
            disasters: disasters.collect(),
            links: links.collect(),
            path: path.unwrap_or_default().into(),
            roster: roster.collect(),
            counts: Counts {
                vessels,
                aircraft: aircraft.len(),
                satellites: in_orbit.len(),
                incidents: all.len(),
                hosts: hosts.len(),
            },
            incidents: all.into(),
            read: vec![
                ("flights", aircraft.to_vec()),
                ("vessels", afloat),
                ("satellites", in_orbit),
                ("machine", hosts.to_vec()),
            ],
        }
    }

    /// Finds what a selection names.
    pub fn pick(&self, key: &str) -> Option<Picked<'_>> {
        let (source, id) = key.split_once(':')?;
        let read = self.read.iter().find(|(name, _)| *name == source);
        if let Some(track) = read.and_then(|(_, tracks)| tracks.iter().find(|track| track.id == id)) {
            return Some(Picked::Track {
                track,
                mover: Mover::of(source),
            });
        }
        let held = self.incidents.iter().find(|held| held.key == key)?;
        Some(Picked::Incident(&held.incident))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_wider_toward_the_poles_and_stays_on_the_map() {
        assert_eq!(box_round((0.0, 10.0), 12.0), [-2.0, -12.0, 22.0, 12.0]);
        let [west, south, east, north] = box_round((60.0, 0.0), 14.0);
        assert!((west + 28.0).abs() < 1e-9 && (east - 28.0).abs() < 1e-9);
        assert_eq!((south, north), (46.0, 74.0));
        assert_eq!(box_round((80.0, 0.0), 14.0)[3], 84.0);
    }

    #[test]
    fn a_quakes_disc_nearly_doubles_with_each_magnitude() {
        assert_eq!(quake_reach(None), 50_000.0);
        assert!((quake_reach(Some(3.5)) - 95_000.0).abs() < 1e-6);
    }

    #[test]
    fn a_property_is_named_as_a_list_writes_it() {
        assert_eq!(term_of("catalogNumber"), "Catalog number");
        assert_eq!(term_of("rate_in"), "Rate in");
        assert_eq!(term_of("mmsi"), "Mmsi");
    }
}

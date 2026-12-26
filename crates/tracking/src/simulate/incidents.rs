use serde_json::{Value, json};

use super::draw::{round, stirred, whole};
use super::{DAY, HOUR, MINUTE, iso};

/// Where the ground shakes: a place, and how far round it an event may fall, in degrees.
const BELTS: [(&str, f64, f64, f64); 20] = [
    ("the Aleutian Islands", -172.0, 52.0, 6.0),
    ("southern Alaska", -150.0, 61.0, 4.0),
    ("the coast of central Chile", -72.0, -33.0, 5.0),
    ("northern Peru", -78.0, -6.0, 4.0),
    ("the coast of Oaxaca", -97.0, 16.0, 3.0),
    ("the east coast of Honshu", 142.0, 38.0, 4.0),
    ("the Kuril Islands", 152.0, 47.0, 4.0),
    ("the Philippine Sea", 127.0, 9.0, 5.0),
    ("southern Sumatra", 101.0, -4.0, 4.0),
    ("the Banda Sea", 129.0, -6.0, 4.0),
    ("the Kermadec Islands", -178.0, -30.0, 5.0),
    ("the South Island", 171.0, -43.0, 3.0),
    ("the Hindu Kush", 70.5, 36.5, 3.0),
    ("eastern Anatolia", 40.0, 38.5, 3.0),
    ("the Aegean Sea", 25.5, 37.5, 3.0),
    ("central Italy", 13.2, 42.7, 2.0),
    ("southern Iceland", -21.0, 63.9, 1.5),
    ("the Mid-Atlantic Ridge", -33.0, 35.0, 6.0),
    ("the Jan Mayen ridge", -7.0, 71.0, 3.0),
    ("the Norwegian Sea", 5.0, 67.0, 3.0),
];

/// How long one slot of the earthquake catalog is: each holds an event or none.
const QUAKE_SLOT: i64 = 12 * MINUTE;

/// One of a list, by a draw from 0 to 1.
fn one_of<T>(list: &[T], draw: f64) -> &T {
    &list[(draw * list.len() as f64) as usize]
}

/// The earthquake of one slot, with when it happened.
fn quake_of(slot: i64, seed: u32) -> Option<(i64, Value)> {
    let draw = |what: &str| stirred(&format!("quake-{slot}{what}"), seed);
    if draw("") >= 0.42 {
        return None;
    }
    let (name, lon, lat, spread) = *one_of(&BELTS, draw("-belt"));
    // small events are common and great ones rare: the draw is cubed before it is stretched
    let magnitude = round(2.5 + draw("-mag").powi(3) * 4.9, 1);
    let lon = round(lon + (draw("-lon") - 0.5) * 2.0 * spread, 4);
    let lat = round(lat + (draw("-lat") - 0.5) * 2.0 * spread, 4);
    let depth = round(5.0 + draw("-depth").powi(2) * 120.0, 1);
    let time = slot * QUAKE_SLOT + (draw("-time") * QUAKE_SLOT as f64) as i64;
    let place = format!("{} km off {name}", whole(10.0 + draw("-far") * 140.0));
    let alert = match magnitude {
        ..5.5 => None,
        ..6.5 => Some("green"),
        ..7.0 => Some("yellow"),
        _ => Some("orange"),
    };
    let lon = match lon {
        180.0.. => lon - 360.0,
        ..-180.0 => lon + 360.0,
        _ => lon,
    };
    let event = json!({
        "type": "Feature",
        "id": format!("sim{slot}"),
        "properties": {
            "mag": magnitude,
            "place": place,
            "time": time,
            "updated": time + 9 * MINUTE,
            "status": "reviewed",
            "tsunami": u8::from(magnitude >= 6.8 && depth < 60.0),
            "sig": whole(magnitude.powi(2) * 15.4),
            "magType": if magnitude >= 5.5 { "mww" } else { "mb" },
            "type": "earthquake",
            "title": format!("M {magnitude:.1} - {place}"),
            "alert": alert,
        },
        "geometry": { "type": "Point", "coordinates": [lon, lat, depth] },
    });
    Some((time, event))
}

/// The earthquakes of the day before a time, along the seismic belts of the world, newest first.
/// They have the form of a USGS summary feed, for [`parse_usgs_quakes`](crate::parse_usgs_quakes).
pub fn simulate_quakes(at: i64, seed: u32) -> Value {
    let last = at.div_euclid(QUAKE_SLOT);
    let slots = (last - DAY / QUAKE_SLOT..=last).rev();
    let events = slots.filter_map(|slot| quake_of(slot, seed));
    let features = events
        .filter(|(time, _)| *time <= at && *time > at - DAY)
        .map(|(_, event)| event);
    let features = features.collect::<Vec<_>>();
    json!({
        "type": "FeatureCollection",
        "metadata": { "generated": at, "title": "Simulated earthquakes, M2.5+, past day", "status": 200, "count": features.len() },
        "features": features,
    })
}

/// A disaster the simulation repeats: GDACS's type, name, country and its code, place, alert level,
/// measure with its unit and words, and the days it lasts.
type Disaster = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    [f64; 2],
    &'static str,
    f64,
    &'static str,
    &'static str,
    i64,
);

const DISASTERS: [Disaster; 8] = [
    (
        "TC",
        "Tropical cyclone in the Philippine Sea",
        "Philippines",
        "PHL",
        [128.4, 15.2],
        "Red",
        185.0,
        "km/h",
        "Winds of 185 km/h",
        6,
    ),
    (
        "FL",
        "Flood in Bangladesh",
        "Bangladesh",
        "BGD",
        [90.3, 24.1],
        "Orange",
        0.0,
        "",
        "Rivers over their banks",
        9,
    ),
    (
        "VO",
        "Eruption in southern Iceland",
        "Iceland",
        "ISL",
        [-22.2, 63.88],
        "Orange",
        0.0,
        "",
        "Lava and ash",
        12,
    ),
    (
        "WF",
        "Forest fire in Portugal",
        "Portugal",
        "PRT",
        [-7.9, 40.2],
        "Green",
        5400.0,
        "ha",
        "5,400 ha burned",
        5,
    ),
    (
        "DR",
        "Drought in the Horn of Africa",
        "Somalia",
        "SOM",
        [45.3, 5.2],
        "Orange",
        412_000.0,
        "km2",
        "412,000 km2 affected",
        60,
    ),
    (
        "TC",
        "Tropical cyclone in the Coral Sea",
        "Australia",
        "AUS",
        [152.6, -17.4],
        "Orange",
        140.0,
        "km/h",
        "Winds of 140 km/h",
        5,
    ),
    (
        "FL",
        "Flood in northern Italy",
        "Italy",
        "ITA",
        [11.6, 44.6],
        "Green",
        0.0,
        "",
        "Rivers over their banks",
        4,
    ),
    (
        "WF",
        "Forest fire in British Columbia",
        "Canada",
        "CAN",
        [-122.8, 53.4],
        "Orange",
        38_000.0,
        "ha",
        "38,000 ha burned",
        14,
    ),
];

/// How many days the disasters' calendar runs before it repeats, each starting on a day of its own.
const CYCLE: i64 = 16;

/// The active disasters at a time, in the form of a GDACS event list, for
/// [`parse_gdacs`](crate::parse_gdacs). Each lasts for days.
pub fn simulate_disasters(at: i64, seed: u32) -> Value {
    // GDACS writes its dates in UTC without a zone
    let plain = |at: i64| iso(at)[..19].to_owned();
    let events = DISASTERS.iter().enumerate().filter_map(|(index, disaster)| {
        let &(kind, name, country, iso3, coordinates, level, measure, unit, text, days) = disaster;
        let offset = (stirred(&format!("disaster-{index}"), seed) * CYCLE as f64) as i64;
        let hour = (stirred(&format!("disaster-hour-{index}"), seed) * 24.0) as i64;
        let start = offset * DAY + hour * HOUR;
        // the latest start on or before the moment, on the event's day of the calendar
        let cycle = (at - start).div_euclid(CYCLE * DAY);
        let from = cycle * CYCLE * DAY + start;
        let to = from + days * DAY;
        (at <= to).then(|| {
            json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": coordinates },
                "properties": {
                    "eventtype": kind,
                    "eventid": 1_000_000 + index as i64 * 1000 + cycle.rem_euclid(1000),
                    "episodeid": 1 + (at - from) / DAY,
                    "name": name,
                    "description": name,
                    "alertlevel": level,
                    "alertscore": match level { "Red" => 2.5, "Orange" => 1.5, _ => 0.5 },
                    "iscurrent": "true",
                    "country": country,
                    "iso3": iso3,
                    "fromdate": plain(from),
                    "todate": plain(to),
                    "datemodified": plain(from + (at - from) / (6 * HOUR) * 6 * HOUR),
                    "source": "simulated",
                    "severitydata": { "severity": measure, "severitytext": text, "severityunit": unit },
                },
            })
        })
    });
    json!({ "type": "FeatureCollection", "features": events.collect::<Vec<_>>() })
}

/// The areas warned: a name, and west, south, east and north.
const WARNED: [(&str, [f64; 4]); 6] = [
    ("The coast off harbor", [3.6, 60.1, 5.4, 61.0]),
    ("The fjords north of juniper", [5.0, 61.0, 7.4, 62.2]),
    ("The banks west of larkspur", [1.8, 58.6, 4.2, 59.9]),
    ("The mountains inland", [6.6, 59.6, 9.2, 61.2]),
    ("The outer coast to the north", [8.6, 63.4, 12.4, 65.2]),
    ("The southern tip", [6.2, 57.8, 9.0, 58.8]),
];

const WARNINGS: [(&str, &str); 6] = [
    ("gale", "Gale"),
    ("rain", "Heavy rain"),
    ("snow", "Heavy snow"),
    ("ice", "Ice"),
    ("stormSurge", "High water"),
    ("wind", "Strong gusts"),
];

const LEVELS: [(&str, &str, &str); 4] = [
    ("2; yellow; Moderate", "Moderate", "Yellow"),
    ("2; yellow; Moderate", "Moderate", "Yellow"),
    ("3; orange; Severe", "Severe", "Orange"),
    ("4; red; Extreme", "Extreme", "Red"),
];

/// How long one slot of the warnings' calendar is: each area is warned for a slot or not.
const WARNING_SLOT: i64 = 6 * HOUR;

/// The warning that starts in an area's slot, with when it ends.
fn warning_of(area: usize, slot: i64, seed: u32) -> Option<(i64, Value)> {
    let draw = |what: &str| stirred(&format!("warning-{area}-{slot}{what}"), seed);
    if draw("") >= 0.3 {
        return None;
    }
    let (named, [west, south, east, north]) = WARNED[area];
    let (event, name) = *one_of(&WARNINGS, draw("-what"));
    let (level, severity, color) = *one_of(&LEVELS, draw("-level"));
    let from = slot * WARNING_SLOT + (draw("-from") * 3.0) as i64 * HOUR;
    let to = from + (6 + (draw("-hours") * 13.0) as i64) * HOUR;
    let outline = [
        [west, south],
        [east, south],
        [east, north],
        [west, north],
        [west, south],
    ];
    let warning = json!({
        "type": "Feature",
        "geometry": { "type": "Polygon", "coordinates": [outline] },
        "properties": {
            "id": format!("sim.{area}.{slot}"),
            "area": named,
            "awareness_level": level,
            "certainty": "Likely",
            "description": format!("{name} is expected in {}.", named.to_lowercase()),
            "event": event,
            "eventAwarenessName": name,
            "geographicDomain": if area == 3 { "land" } else { "marine" },
            "instruction": "Follow the forecast.",
            "riskMatrixColor": color,
            "severity": severity,
            "status": "Actual",
            "title": format!("{name}, {} level, {named}", color.to_lowercase()),
            "type": "Alert",
        },
        "when": { "interval": [iso(from), iso(to)] },
    });
    Some((to, warning))
}

/// The weather warnings along a coast that were issued before a time, in the form of an answer from
/// MetAlerts, for [`parse_met_alerts`](crate::parse_met_alerts). They are the active warnings and
/// those for the next hours.
pub fn simulate_warnings(at: i64, seed: u32) -> Value {
    let now = at.div_euclid(WARNING_SLOT);
    // a warning lasts at most 20 hours from its slot's start, and is issued a slot ahead
    let all = (now - 4..=now + 1).flat_map(|slot| (0..WARNED.len()).map(move |area| (area, slot)));
    let issued = all.filter_map(|(area, slot)| warning_of(area, slot, seed));
    let features = issued.filter(|(until, _)| *until >= at).map(|(_, warning)| warning);
    json!({
        "type": "FeatureCollection",
        "lang": "en",
        "lastChange": iso(now * WARNING_SLOT),
        "features": features.collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_gdacs, parse_met_alerts, parse_usgs_quakes};

    /// What sokkel-ui draws from the same seed.
    #[test]
    fn the_feeds_are_what_sokkel_ui_draws_from_the_seed() {
        let at = 1_795_206_345_678;
        let quakes = simulate_quakes(at, 7);
        let first = &quakes["features"][0];
        assert_eq!(
            (&first["id"], &first["properties"]["time"]),
            (&json!("sim2493338"), &json!(1_795_203_445_666_i64))
        );
        assert_eq!(first["properties"]["title"], "M 2.6 - 56 km off the Kermadec Islands");
        assert_eq!(first["geometry"]["coordinates"], json!([-173.5481, -32.5121, 122.4]));
        assert_eq!(parse_usgs_quakes(&quakes).len(), 57);

        let disasters = simulate_disasters(at, 7);
        let cyclone = &disasters["features"][0]["properties"];
        assert_eq!(
            (&cyclone["eventid"], &cyclone["episodeid"]),
            (&json!(1_000_298), &json!(6))
        );
        assert_eq!(cyclone["datemodified"], "2026-11-20T20:00:00");
        assert_eq!(parse_gdacs(&disasters).len(), 5);

        let warnings = simulate_warnings(at, 7);
        assert_eq!(
            warnings["features"][0]["properties"]["title"],
            "Gale, yellow level, The coast off harbor"
        );
        let hours = json!(["2026-11-20T19:00:00.000Z", "2026-11-21T02:00:00.000Z"]);
        assert_eq!(warnings["features"][0]["when"]["interval"], hours);
        assert_eq!(parse_met_alerts(&warnings).len(), 4);
    }
}

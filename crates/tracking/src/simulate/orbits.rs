use std::sync::LazyLock;

use serde_json::{Value, json};

use super::draw::{round, whole};
use crate::{Satellite, parse_omm_csv, satellite_position};

/// The time of the simulated elements: midnight UTC on 20 November 2026.
pub const ORBIT_EPOCH: i64 = 1_795_132_800_000;

/// A name, catalog number, designator, revolutions a day and eccentricity, and in degrees the
/// inclination, ascending node, argument of pericenter and mean anomaly.
const ORBITS: [(&str, u32, &str, f64, f64, f64, f64, f64, f64); 12] = [
    ("STATION", 25544, "1998-067A", 15.4958, 0.0004, 51.63, 212.4, 78.1, 14.6),
    (
        "HARBOR 1",
        90001,
        "2024-011A",
        14.8102,
        0.0011,
        97.6,
        31.2,
        120.4,
        201.3,
    ),
    ("HARBOR 2", 90002, "2024-011B", 14.8102, 0.0011, 97.6, 31.2, 120.4, 21.3),
    (
        "JUNIPER 1",
        90003,
        "2025-043A",
        15.0611,
        0.0007,
        53.1,
        118.9,
        44.0,
        300.2,
    ),
    (
        "JUNIPER 2",
        90004,
        "2025-043B",
        15.0611,
        0.0007,
        53.1,
        238.9,
        44.0,
        96.7,
    ),
    (
        "JUNIPER 3",
        90005,
        "2025-043C",
        15.0611,
        0.0007,
        53.1,
        358.9,
        44.0,
        187.5,
    ),
    (
        "LARKSPUR 1",
        90006,
        "2023-077A",
        14.2204,
        0.0013,
        86.4,
        75.5,
        250.3,
        132.8,
    ),
    (
        "LARKSPUR 2",
        90007,
        "2023-077B",
        14.2204,
        0.0013,
        86.4,
        165.5,
        250.3,
        262.8,
    ),
    ("SOUNDER", 90008, "2022-105A", 14.5712, 0.0009, 98.7, 300.1, 199.0, 55.4),
    ("BEACON 4", 90009, "2021-030D", 2.0056, 0.0061, 55.2, 143.7, 12.9, 271.0),
    ("BEACON 7", 90010, "2021-030G", 2.0056, 0.0048, 55.2, 263.7, 301.4, 88.1),
    ("RELAY", 90011, "2020-064A", 1.0027, 0.0002, 0.04, 88.0, 180.0, 142.6),
];

/// The simulated catalog as OMM elements in CSV, for [`parse_omm_csv`]. It is the form in which a
/// catalog publishes them. The station is first, and then a few satellites in low and middle
/// orbits.
pub fn simulate_omm_csv() -> String {
    let mut csv = String::from(
        "OBJECT_NAME,OBJECT_ID,EPOCH,MEAN_MOTION,ECCENTRICITY,INCLINATION,RA_OF_ASC_NODE,ARG_OF_PERICENTER,MEAN_ANOMALY,\
         EPHEMERIS_TYPE,CLASSIFICATION_TYPE,NORAD_CAT_ID,ELEMENT_SET_NO,REV_AT_EPOCH,BSTAR,MEAN_MOTION_DOT,MEAN_MOTION_DDOT",
    );
    for (name, id, designator, motion, eccentricity, inclination, node, pericenter, anomaly) in ORBITS {
        let revolutions = 1000 + id % 9000;
        csv.push_str(&format!(
            "\r\n{name},{designator},2026-11-20T00:00:00.000000,{motion},{eccentricity},{inclination},{node},{pericenter},\
             {anomaly},0,U,{id},999,{revolutions},0.0001,0.00001,0"
        ));
    }
    csv
}

/// The position of the simulated station at a time, in the form of an answer from a position
/// service, for [`parse_station_position`](crate::parse_station_position).
pub fn simulate_station(at: i64) -> Value {
    static STATION: LazyLock<Satellite> = LazyLock::new(|| parse_omm_csv(&simulate_omm_csv()).swap_remove(0));
    let mut answer = json!({ "name": "station", "id": 25544, "units": "kilometers", "timestamp": at.div_euclid(1000) });
    if let Some(here) = satellite_position(&STATION, at) {
        answer["latitude"] = round(here.position.0, 6).into();
        answer["longitude"] = round(here.position.1, 6).into();
        answer["altitude"] = (whole(here.altitude) / 1000.0).into();
        answer["velocity"] = round(here.velocity * 3.6, 2).into();
        answer["visibility"] = "daylight".into();
    }
    answer
}

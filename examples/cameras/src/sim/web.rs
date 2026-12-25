//! The world held against the web's own: `tests/web.json` is what the web example's modules give
//! for these moments and views, its fractions cut to ten places.

use std::sync::LazyLock;

use serde_json::{Value, json};
use sokkel_gpui::Detection;

use super::world::{
    CAMERAS, HOME, Seen, View, clamp_view, count_at, daylight, detections_between, seen_at, to_panorama, to_picture,
};
use super::zones::{hits_between, inside};
use crate::data::{State, seed_cameras, seed_zones};
use crate::facts::facts_of;
use crate::format::{offset, tests::clock};

static WEB: LazyLock<Value> = LazyLock::new(|| {
    let text = include_str!("../../tests/web.json");
    serde_json::from_str(text).expect("JSON")
});

/// When the watch started, and the seconds after it the web was asked at.
const START: f64 = 1_796_047_402.0;
const STEPS: [f64; 11] = [
    0.0, 0.25, 0.5, 1.0, 7.5, 61.0, 333.0, 3600.0, 12345.75, 43200.0, 86399.0,
];

const VIEWS: [View; 4] = [HOME, view(1.0, 0.0, 1.0), view(0.8, 0.4, 2.5), view(0.2, 0.35, 2.0)];

const fn view(x: f64, y: f64, zoom: f64) -> View {
    View { x, y, zoom }
}

fn times() -> impl Iterator<Item = f64> {
    STEPS.iter().map(|step| START + step)
}

/// Whether two values say the same, numbers to within `least`.
fn same(ours: &Value, webs: &Value, least: f64) -> bool {
    match (ours, webs) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            (a - b).abs() <= least
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b, least)),
        // a field the web leaves out is one of ours that is null
        (Value::Object(a), Value::Object(b)) => {
            b.keys().all(|key| a.contains_key(key))
                && a.iter()
                    .all(|(key, value)| same(value, b.get(key).unwrap_or(&Value::Null), least))
        }
        _ => ours == webs,
    }
}

/// Holds a value of each camera against the web's.
fn by_camera(key: &str, least: f64, ours: impl Fn(&str) -> Value) {
    for camera in &CAMERAS {
        let ours = ours(camera.id);
        let webs = &WEB[key][camera.id];
        assert!(same(&ours, webs, least), "{key} of {}: {ours} not {webs}", camera.id);
    }
}

#[test]
fn the_watch_starts_as_the_webs() {
    assert!(same(&json!(seed_cameras(START)), &WEB["cameras"], 0.0));
    assert!(same(&json!(seed_zones()), &WEB["zones"], 0.0));
}

#[test]
fn the_same_things_move_past() {
    let seen = |one: &Seen| {
        json!({
            "id": one.id, "mover": one.mover, "label": one.label, "color": one.color,
            "x": one.x, "y": one.y, "w": one.w, "h": one.h, "foot": one.foot,
        })
    };
    by_camera("seen", 1e-9, |camera| {
        times()
            .map(|t| seen_at(camera, t).iter().map(seen).collect::<Value>())
            .collect()
    });
}

#[test]
fn the_finder_sees_the_same() {
    let found = |one: &Detection| {
        let samples = one
            .samples
            .iter()
            .map(|s| json!([s.t, s.x, s.y, s.w, s.h, s.confidence]));
        json!({
            "id": one.id, "label": one.label, "affiliation": "unknown",
            "samples": samples.collect::<Value>(),
        })
    };
    by_camera("detections", 1e-6, |camera| {
        let seen = detections_between(camera, VIEWS[2], START - 12.0, START + 12.0, 0.25);
        seen.iter().map(found).collect()
    });
    by_camera("counts", 0.0, |camera| {
        let counts = |view: &View| times().map(|t| count_at(camera, *view, t)).collect::<Value>();
        VIEWS.iter().map(counts).collect()
    });
}

#[test]
fn a_view_turns_the_same() {
    let asked = [
        view(-1.0, -1.0, 0.5),
        view(1.9, 0.9, 2.0),
        view(0.3, 0.2, 9.0),
        view(1.2, 0.1, 1.5),
    ];
    let clamped = asked.map(clamp_view);
    assert!(same(&json!(clamped), &WEB["clamped"], 1e-9));
    let pictured = VIEWS.map(|view| [to_picture(view, [1.1, 0.7]), to_panorama(view, [0.25, 0.75])]);
    assert!(same(&json!(pictured), &WEB["pictured"], 1e-9));
    let light: Vec<_> = times().map(daylight).collect();
    assert!(same(&json!(light), &WEB["daylight"], 1e-9));
}

#[test]
fn the_zones_are_hit_the_same() {
    let zones = seed_zones();
    by_camera("hits", 0.0, |camera| {
        let hits = hits_between(camera, &zones, START - 1800.0, START);
        let hits = hits
            .iter()
            .map(|hit| json!([hit.zone.id, hit.detection, hit.label, hit.at]));
        hits.collect()
    });
    let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let found = [
        inside([0.5, 0.5], &square),
        inside([1.5, 0.5], &square),
        inside([0.95, 0.9], &zones[2].points),
    ];
    assert_eq!(json!(found), WEB["inside"]);
}

#[test]
fn a_tile_says_the_same_facts() {
    let rows = seed_cameras(START);
    by_camera("facts", 0.0, |camera| {
        let nth = CAMERAS.iter().position(|spec| spec.id == camera).unwrap_or(0);
        let live = crate::data::CameraRow {
            state: State::Live,
            ..rows[nth].clone()
        };
        let said = |row, t| {
            let facts = facts_of(&CAMERAS[nth], row, t);
            let facts = facts.iter().map(|fact| json!([&*fact.label, &*fact.value]));
            facts.collect::<Value>()
        };
        times().map(|t| json!([said(&rows[nth], t), said(&live, t)])).collect()
    });
}

#[test]
fn a_time_reads_the_same() {
    let clock = clock(START, "en-GB");
    let ours = json!({
        "clock": times().map(|t| clock.time(t)).collect::<Vec<_>>(),
        "stamp": times().map(|t| clock.stamp(t)).collect::<Vec<_>>(),
        "ago": STEPS.map(|step| clock.ago(START - step)),
        "offset": STEPS.map(offset),
    });
    assert_eq!(ours, WEB["format"]);
}

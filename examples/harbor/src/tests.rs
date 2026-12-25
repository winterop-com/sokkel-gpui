//! The watch's picture, its log, its strip and its zones against the web's own, run from the same
//! seeds at the same moments.

use gpui::TestAppContext;
use sokkel_gpui_maps::DistanceUnit;
use sokkel_gpui_tracking::Track;
use sokkel_gpui_tracking::simulate::{COAST_EPOCH, coast_activity, coast_events, simulate_coast};

use crate::app::{BACK, name_of};
use crate::data::{
    Coordinates, Degrees, Judgment, MINUTE, Settings, judged, next_code, seed_tasks, seed_zones, zones_at,
};
use crate::format;
use crate::map::HARBOR;
use crate::pages::log::from_feed;

/// The moments compared: the seed, the time, and what the web's lines there hash to: its tracks'
/// and its log's, with how many there are of each.
const MOMENTS: [(u32, i64, usize, u64, usize, u64); 3] = [
    (1, COAST_EPOCH, 21, 0x9cc4_2bf3_4c50_f718, 214, 0xbe47_3bc0_1dca_ccf6),
    (
        1,
        COAST_EPOCH + 5_712_345,
        21,
        0x579c_df98_78b0_8b7e,
        212,
        0x53f6_7e42_77e4_4a53,
    ),
    (
        7,
        COAST_EPOCH + 200 * MINUTE,
        20,
        0x87c0_f716_d442_b9d0,
        222,
        0xe85e_cfad_f26b_6236,
    ),
];

/// The 64-bit FNV-1a hash of a text.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn written(track: &Track, at: i64) -> String {
    let settings = Settings::default();
    let or_none = |text: Option<String>| text.unwrap_or("-".to_owned());
    let property = |name| {
        let text = track.text(name).map(str::to_owned);
        or_none(text.or_else(|| track.number(name).map(|number| number.to_string())))
    };
    let place = |coordinates, degrees| {
        let settings = Settings {
            coordinates,
            degrees,
            ..settings.clone()
        };
        format::position(track.position, &settings)
    };
    let zones: Vec<_> = zones_at(track.position, &seed_zones())
        .map(|zone| zone.label.to_string())
        .collect();
    let parts = [
        track.id.to_string(),
        name_of(track).to_string(),
        format!("{:?}", track.affiliation).to_lowercase(),
        or_none(format::motion(track)),
        (at - track.updated_at.unwrap_or_default()).to_string(),
        place(Coordinates::LatLon, Degrees::Decimal),
        place(Coordinates::Mgrs, Degrees::Decimal),
        place(Coordinates::LatLon, Degrees::Dms),
        format::bearing_from(HARBOR, track.position, settings.unit),
        or_none(Some(zones.join("+")).filter(|zones| !zones.is_empty())),
        or_none(track.source.as_ref().map(ToString::to_string)),
        property("shipType"),
        property("destination"),
        property("length"),
        property("squawk"),
        property("callsign"),
        property("mmsi"),
        property("icao24"),
    ];
    parts.join(" | ")
}

#[test]
fn the_picture_is_the_webs() {
    for (seed, at, count, expected, ..) in MOMENTS {
        let tracks = simulate_coast(seed, at, &[]).tracks;
        assert_eq!(tracks.len(), count);
        let lines: Vec<_> = tracks.iter().map(|track| written(track, at)).collect();
        assert_eq!(
            hash(&lines.join("\n")),
            expected,
            "seed {seed} at {at}:\n{}",
            lines.join("\n")
        );
    }
}

#[gpui::test]
fn the_log_is_the_webs(cx: &mut TestAppContext) {
    cx.update(|cx| {
        sokkel_gpui::init(cx);
        for (seed, at, _, _, count, expected) in MOMENTS {
            let minute = at.div_euclid(MINUTE) * MINUTE;
            let mut lines: Vec<_> = coast_events(seed, minute - BACK, minute)
                .iter()
                .map(|event| (from_feed(event, cx), format!("{:?}", event.affiliation).to_lowercase()))
                .collect();
            lines.sort_by_key(|(line, _)| std::cmp::Reverse(line.at));
            assert_eq!(lines.len(), count);
            let lines = lines.iter().map(|(line, affiliation)| {
                let (at, said, name) = (format::stamp(line.at), line.said, &line.name);
                format!("{at} | {said} | {name} | {affiliation} | {}", line.detail)
            });
            let lines = lines.collect::<Vec<_>>().join("\n");
            assert_eq!(hash(&lines), expected, "seed {seed} at {at}:\n{lines}");
        }
    });
}

#[test]
fn the_strip_is_the_webs() {
    let at = |seed, end| coast_activity(seed, end - BACK, end, 36);
    let first = [
        21, 21, 23, 24, 22, 22, 21, 22, 24, 22, 23, 23, 23, 21, 22, 21, 22, 24, 23, 21, 20, 21, 21, 21, 21, 22, 20, 21,
        21, 21, 19, 20, 19, 19, 21, 21,
    ];
    let other = [
        21, 22, 23, 22, 22, 21, 20, 22, 22, 21, 22, 21, 21, 19, 19, 20, 19, 20, 19, 20, 23, 24, 22, 23, 22, 22, 23, 23,
        22, 22, 22, 22, 22, 20, 19, 21,
    ];
    assert_eq!(at(1, COAST_EPOCH), first);
    assert_eq!(at(7, COAST_EPOCH + 200 * MINUTE), other);
}

#[test]
fn a_zone_is_as_large_as_on_the_web() {
    let units = [DistanceUnit::Nmi, DistanceUnit::Km, DistanceUnit::Mi];
    let areas = seed_zones();
    let areas: Vec<_> = areas
        .iter()
        .map(|zone| units.map(|unit| format::area(zone.area(), unit)))
        .collect();
    let expected = [
        ["60 NM²", "204 km²", "79 mi²"],
        ["1,163 NM²", "3,987 km²", "1,539 mi²"],
        ["1,593 NM²", "5,463 km²", "2,109 mi²"],
        ["959 NM²", "3,288 km²", "1,269 mi²"],
        ["58 NM²", "200 km²", "77 mi²"],
    ];
    assert_eq!(areas, expected);
}

#[test]
fn a_position_is_read_either_way() {
    let near = |text, (lat, lon): (f64, f64)| {
        let (to_lat, to_lon) = format::read_position(text).expect(text);
        assert!(
            (to_lat - lat).abs() < 1e-9 && (to_lon - lon).abs() < 1e-9,
            "{text}: {to_lat}, {to_lon}"
        );
    };
    near("60.4, 5.27", (60.4, 5.27));
    near("32V KN 87541 01234", (60.391_519_034_100_02, 5.143_849_758_854_913));
    near("32VKN8754101234", (60.391_519_034_100_02, 5.143_849_758_854_913));
    near("32V KN 87 01", (60.393_875_695_312, 5.142_816_796_213_879));
    assert_eq!(format::read_position("harbor"), None);
}

#[test]
fn a_task_takes_the_next_code() {
    assert_eq!(next_code(&seed_tasks()), "TSK-43");
    assert_eq!(next_code(&[]), "TSK-1");
}

#[test]
fn of_two_judgments_at_one_moment_the_later_holds() {
    use sokkel_gpui::TrackAffiliation::{Friend, Hostile};
    let row = |affiliation| Judgment {
        id: format!("{affiliation:?}"),
        track: "257300512".into(),
        affiliation,
        at: COAST_EPOCH,
        by: "ada".into(),
    };
    let picture = simulate_coast(1, COAST_EPOCH, &judged(&[row(Hostile), row(Friend)]));
    let track = picture.tracks.iter().find(|track| track.id == "257300512");
    assert_eq!(track.map(|track| track.affiliation), Some(Hostile));
}

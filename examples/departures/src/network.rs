//! Tidevann's trains: the lines, the stations they call at, a timetable each runs both ways at its
//! own interval, and the notices of trouble on them. A station's departures are worked out from the
//! clock, so the board moves on as time does; a seeded few run late or leave from another track,
//! and a notice under way cancels or replaces the trips that cross its stretch.

use sokkel_gpui::dates::{at_clock, clock_time, on_clock};
use sokkel_gpui::{DepartureStatus, Hue, KindColor, ServiceNoticeKind, Zone};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Between two stations next to each other.
const LEG: i64 = 4 * MINUTE;

pub struct Line {
    pub code: &'static str,
    pub hue: Hue,
    pub name: &'static str,
    /// The stations it calls at, end to end.
    pub stops: &'static [&'static str],
    /// Minutes between two trips each way.
    pub every: i64,
    /// Minutes past midnight the first trip leaves.
    offset: i64,
}

pub const STATIONS: [&str; 10] = [
    "Harbor",
    "North quay",
    "Old town",
    "Juniper",
    "Market",
    "Hillcrest",
    "Larkspur",
    "Mill bridge",
    "Riverside",
    "Airport",
];

pub const LINES: [Line; 5] = [
    Line {
        code: "H1",
        hue: Hue::Kind(KindColor::Blue),
        name: "Harbor – Larkspur",
        stops: &["Harbor", "North quay", "Old town", "Juniper", "Hillcrest", "Larkspur"],
        every: 15,
        offset: 2,
    },
    Line {
        code: "H2",
        hue: Hue::Kind(KindColor::Teal),
        name: "Harbor – Airport",
        stops: &["Harbor", "Juniper", "Airport"],
        every: 30,
        offset: 10,
    },
    Line {
        code: "J4",
        hue: Hue::Kind(KindColor::Green),
        name: "Juniper – Old town",
        stops: &["Juniper", "Market", "Old town"],
        every: 20,
        offset: 6,
    },
    Line {
        code: "R10",
        hue: Hue::Chart(1),
        name: "Larkspur – Riverside",
        stops: &["Larkspur", "Mill bridge", "Riverside"],
        every: 30,
        offset: 0,
    },
    Line {
        code: "X1",
        hue: Hue::Kind(KindColor::Violet),
        name: "Airport express",
        stops: &["Harbor", "Airport"],
        every: 20,
        offset: 12,
    },
];

/// A station as an address writes it: `north-quay`.
pub fn station_id(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

pub fn station_of(id: &str) -> Option<&'static str> {
    STATIONS.into_iter().find(|name| station_id(name) == id)
}

pub fn line_of(code: &str) -> Option<&'static Line> {
    LINES.iter().find(|line| line.code == code)
}

/// The start of the minute `now` is in: what a board counts from, so it holds still for a minute.
pub fn minute_of(now: i64) -> i64 {
    now - now.rem_euclid(MINUTE)
}

pub struct Notice {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: ServiceNoticeKind,
    pub from: i64,
    pub to: Option<i64>,
    pub updated: i64,
    pub body: &'static str,
    pub lines: &'static [&'static str],
    pub stations: &'static [&'static str],
    /// The stretch it closes, end to end on its lines.
    stretch: Option<(&'static str, &'static str)>,
    /// What a trip across the stretch becomes.
    becomes: DepartureStatus,
    /// Only from one hour to another each day, such as night work.
    hours: Option<(i64, i64)>,
}

impl Notice {
    /// Whether it is under way at `at`, whatever its hours.
    pub fn ongoing(&self, at: i64) -> bool {
        self.from <= at && self.to.is_none_or(|to| at <= to)
    }

    /// Whether it holds at `at`: within its days, and its hours where it has them.
    pub fn holds(&self, at: i64, zone: &Zone) -> bool {
        self.ongoing(at)
            && self.hours.is_none_or(|(start, end)| {
                let hour = on_clock(at, zone).1 / 60;
                if start > end {
                    hour >= start || hour < end
                } else {
                    (start..end).contains(&hour)
                }
            })
    }

    /// Whether it is trouble now, rather than work told of ahead.
    pub fn troubles(&self, at: i64, zone: &Zone) -> bool {
        self.kind != ServiceNoticeKind::Planned && self.holds(at, zone)
    }
}

fn midnight(now: i64, zone: &Zone) -> i64 {
    at_clock(zone.day_at(now), 0, zone)
}

/// The notices on the lines, set against today.
pub fn notices(now: i64, zone: &Zone) -> [Notice; 4] {
    let today = midnight(now, zone);
    [
        Notice {
            id: "signal-juniper",
            title: "Juniper – Airport",
            kind: ServiceNoticeKind::Incident,
            from: now - 25 * MINUTE,
            to: None,
            updated: now - 12 * MINUTE,
            body: "A signal fault stops trains between juniper and the airport. Express trains from harbor still run.",
            lines: &["H2"],
            stations: &["Juniper", "Airport"],
            stretch: Some(("Juniper", "Airport")),
            becomes: DepartureStatus::Cancelled,
            hours: None,
        },
        Notice {
            id: "bridge-work",
            title: "Larkspur – Riverside",
            kind: ServiceNoticeKind::Work,
            from: today - 5 * DAY + 23 * HOUR,
            to: Some(today + 13 * DAY + 5 * HOUR),
            updated: today - 6 * DAY + 9 * HOUR,
            body: "Work on the mill bridge at night: from 21:00 to 05:00 buses run in place of the trains.",
            lines: &["R10"],
            stations: &["Larkspur", "Mill bridge", "Riverside"],
            stretch: Some(("Larkspur", "Riverside")),
            becomes: DepartureStatus::Replaced,
            hours: Some((21, 5)),
        },
        Notice {
            id: "track-renewal",
            title: "Harbor – Juniper",
            kind: ServiceNoticeKind::Planned,
            from: today + 6 * DAY + 30 * MINUTE,
            to: Some(today + 8 * DAY + 5 * HOUR),
            updated: today - 2 * DAY + 14 * HOUR,
            body: "The line between harbor and juniper is closed while the tracks are renewed. Buses run in its place.",
            lines: &["H1", "H2"],
            stations: &["Harbor", "North quay", "Old town", "Juniper"],
            stretch: Some(("Harbor", "Juniper")),
            becomes: DepartureStatus::Replaced,
            hours: None,
        },
        Notice {
            id: "harbor-platforms",
            title: "Harbor station",
            kind: ServiceNoticeKind::Planned,
            from: today + 14 * DAY + 10 * HOUR,
            to: Some(today + 14 * DAY + 16 * HOUR),
            updated: today - DAY + 8 * HOUR,
            body: "Trains do not stop at harbor while its platforms are rebuilt.",
            lines: &["H1", "H2", "X1"],
            stations: &["Harbor"],
            stretch: None,
            becomes: DepartureStatus::Cancelled,
            hours: None,
        },
    ]
}

/// One trip as it leaves a station.
#[derive(Clone, Debug)]
pub struct Trip {
    pub line: &'static str,
    pub at: i64,
    /// When it leaves after all, where it runs late.
    pub expected: Option<i64>,
    pub destination: &'static str,
    /// The next stations it calls at on the way, three at most.
    pub via: Vec<&'static str>,
    pub track: u32,
    pub status: DepartureStatus,
    pub note: Option<String>,
}

/// A small steady hash, so a trip runs late, or not, the same way every time it is drawn.
fn hash(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |value, byte| {
        (value ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

/// Whether a trip from stop `at` to stop `end` crosses a stretch, in either direction.
fn crosses(stops: &[&str], at: usize, end: usize, stretch: (&str, &str)) -> bool {
    let place = |name| stops.iter().position(|stop| *stop == name);
    let (Some(a), Some(b)) = (place(stretch.0), place(stretch.1)) else {
        return false;
    };
    at < a.max(b) && end > a.min(b)
}

/// A station's next `count` departures from `now` on, by the timetable and the notices.
pub fn departures(station: &str, now: i64, count: usize, zone: &Zone) -> Vec<Trip> {
    let notices = notices(now, zone);
    let today = midnight(now, zone);
    let mut found = Vec::new();
    for line in &LINES {
        for forward in [true, false] {
            let mut stops = line.stops.to_vec();
            if !forward {
                stops.reverse();
            }
            let end = stops.len() - 1;
            let Some(index) = stops.iter().position(|stop| *stop == station).filter(|at| *at < end) else {
                continue;
            };
            let way = if forward { "f" } else { "b" };
            let later = if forward { 0 } else { line.every / 2 };
            // a trip leaves its first station every `every` minutes, and is here `index` legs later
            let first = today + (line.offset + later) * MINUTE + index as i64 * LEG;
            let step = line.every * MINUTE;
            let since = now - MINUTE - first;
            let next = since.div_euclid(step) + i64::from(since.rem_euclid(step) > 0);
            let own_track = hash(&format!("{}{station}{way}", line.code)) % 6 + 1;
            let closed = |at: i64| {
                notices.iter().find_map(|notice| {
                    let stretch = notice.stretch?;
                    let shut = notice.lines.contains(&line.code)
                        && notice.holds(at, zone)
                        && crosses(&stops, index, end, stretch);
                    shut.then_some((notice.becomes, stretch))
                })
            };
            for nth in (next..).take(count) {
                let at = first + nth * step;
                let seed = hash(&format!("{}-{way}-{nth}", line.code));
                let mut trip = Trip {
                    line: line.code,
                    at,
                    expected: None,
                    destination: stops[end],
                    via: stops[index + 1..end].iter().copied().take(3).collect(),
                    track: own_track,
                    status: DepartureStatus::default(),
                    note: None,
                };
                if let Some((becomes, (from, to))) = closed(at) {
                    trip.status = becomes;
                    trip.note = Some(match becomes {
                        DepartureStatus::Cancelled => format!("Cancelled between {from} and {to}"),
                        _ => "A bus runs in its place from the station square".into(),
                    });
                } else if seed.is_multiple_of(10) {
                    trip.status = DepartureStatus::Delayed;
                    trip.expected = Some(at + i64::from(3 + seed % 7) * MINUTE);
                } else if seed.is_multiple_of(23) {
                    trip.status = DepartureStatus::Changed;
                    trip.track = own_track % 6 + 1;
                    trip.note = Some(format!("Leaves from track {}", trip.track));
                }
                found.push(trip);
            }
        }
    }
    found.sort_by_key(|trip| trip.at);
    found.truncate(count);
    found
}

/// A notice's time as a station writes it: `30.11 14:02`.
pub fn stamp(at: i64, zone: &Zone) -> String {
    let (_, month, day) = zone.day_at(at).ymd();
    format!("{day:02}.{month:02} {}", clock_time(at, zone))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-18 09:00 UTC.
    const NOW: i64 = 1_794_992_400_000;

    /// Every station's board, sixteen long, and the notices, as one line each.
    fn told(now: i64, zone: &Zone) -> String {
        let mut lines = Vec::new();
        for station in STATIONS {
            for trip in departures(station, now, 16, zone) {
                let status = match trip.status {
                    DepartureStatus::Delayed => "delayed",
                    DepartureStatus::Cancelled => "cancelled",
                    DepartureStatus::Replaced => "replaced",
                    DepartureStatus::Changed => "changed",
                    _ => "",
                };
                lines.push(format!(
                    "{station}|{}|{}|{}|{}|{}|{}|{status}|{}",
                    clock_time(trip.at, zone),
                    trip.expected.map_or(String::new(), |at| clock_time(at, zone)),
                    trip.line,
                    trip.destination,
                    trip.via.join("/"),
                    trip.track,
                    trip.note.unwrap_or_default(),
                ));
            }
        }
        for notice in notices(now, zone) {
            lines.push(format!(
                "{}|{}|{}|{}|{}",
                notice.id,
                stamp(notice.from, zone),
                notice.to.map_or(String::new(), |to| stamp(to, zone)),
                stamp(notice.updated, zone),
                notice.holds(now, zone),
            ));
        }
        lines.join("\n")
    }

    #[test]
    fn the_boards_are_the_webs() {
        // `hash` of what the web's own `sim/network.ts` gives, run under bun in either zone
        let seen = [
            (1_794_992_400_000, 0x41ec_36bf, 0x306c_1a5b), // the morning
            (1_795_037_400_000, 0x52c2_9c95, 0x4cb4_ed18), // the bridge is worked on
            (1_795_046_340_000, 0xd838_550e, 0xd948_b00b), // the day turns
            (1_795_597_200_000, 0x5280_58a5, 0x7145_dbbd), // the tracks are renewed
            (1_796_209_200_000, 0x09d2_a430, 0xf601_1ef7), // harbor is rebuilt
            (1_806_228_000_000, 0x0bdc_0f24, 0x1f87_79cb), // the clock springs forward
        ];
        let oslo = Zone::named("Europe/Oslo").expect("a zone the machine knows");
        for (now, utc, in_oslo) in seen {
            assert_eq!(hash(&told(now, &Zone::utc())), utc, "{now} in UTC");
            assert_eq!(hash(&told(now, &oslo)), in_oslo, "{now} in Oslo");
        }
    }

    #[test]
    fn a_board_tells_each_trouble() {
        let utc = Zone::utc();
        let board = departures("Harbor", NOW, 16, &utc);
        let first = &board[0];
        assert_eq!((first.line, clock_time(first.at, &utc).as_str()), ("H1", "09:02"));
        assert_eq!(first.via, ["North quay", "Old town", "Juniper"]);
        let of = |status| board.iter().find(|trip| trip.status == status).unwrap();
        let shut = of(DepartureStatus::Cancelled).note.as_deref();
        assert_eq!(shut, Some("Cancelled between Juniper and Airport"));
        let late = of(DepartureStatus::Delayed);
        assert_eq!((late.line, late.expected), ("X1", Some(late.at + 4 * MINUTE)));
        let moved = of(DepartureStatus::Changed).note.as_deref();
        assert_eq!(moved, Some("Leaves from track 4"));
        // the bridge is worked on at night only
        let replaced = |hour: i64| {
            let board = departures("Mill bridge", NOW + hour * HOUR, 8, &utc);
            let shut = board.iter().filter(|trip| trip.status == DepartureStatus::Replaced);
            shut.count()
        };
        assert_eq!((replaced(0), replaced(13)), (0, 8));
    }

    #[test]
    fn trouble_counts_while_it_holds() {
        let utc = Zone::utc();
        let count = |at| {
            notices(at, &utc)
                .iter()
                .filter(|notice| notice.troubles(at, &utc))
                .count()
        };
        assert_eq!((count(NOW), count(NOW + 13 * HOUR)), (1, 2));
        let ongoing = notices(NOW, &utc).iter().filter(|notice| notice.ongoing(NOW)).count();
        assert_eq!(ongoing, 2, "the work at night is under way by day too");
    }

    #[test]
    fn a_station_is_known_by_its_address() {
        assert_eq!(station_of("north-quay"), Some("North quay"));
        assert_eq!(station_of("nowhere"), None);
        assert!(STATIONS.iter().all(|name| station_of(&station_id(name)) == Some(*name)));
    }
}

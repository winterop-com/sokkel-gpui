//! What the watch keeps: its tasks, its zones, the affiliations set by hand and the log of what was
//! done, and its settings. The contacts themselves come from the simulated feed.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{TaskState, TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{DistanceUnit, MapTone, Position, ZoneEdge, ZoneFill, arc};
use sokkel_gpui_tracking::simulate::{COAST_EPOCH, CoastJudgment};
use tidevann_shared::backend::Row;

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;

/// Who is on watch at this machine.
pub const ME: &str = "ada";

/// What a task asks: look closer, keep with it, or say what it is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Investigate,
    Follow,
    Report,
}

impl TaskKind {
    pub const ALL: [Self; 3] = [Self::Investigate, Self::Follow, Self::Report];

    pub fn label(self) -> &'static str {
        match self {
            Self::Investigate => "Investigate",
            Self::Follow => "Follow",
            Self::Report => "Report",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Investigate => "Close in and make out what it is.",
            Self::Follow => "Keep with it and keep it in sight.",
            Self::Report => "Say what it does, at each change.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    pub const ALL: [Self; 3] = [Self::Low, Self::Normal, Self::High];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
        }
    }
}

/// One end of a task, kept with its name so the task reads the same once the track is gone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub track: SharedString,
    pub name: SharedString,
    pub kind: TrackKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub code: SharedString,
    pub kind: TaskKind,
    pub state: TaskState,
    /// The unit that does it.
    pub from: End,
    /// What it is done to.
    pub to: End,
    pub priority: Priority,
    pub by: SharedString,
    pub note: SharedString,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
}

impl Task {
    /// Whether it still runs or waits.
    pub fn is_open(&self) -> bool {
        !matches!(self.state, TaskState::Done | TaskState::Failed)
    }

    /// Whether a track does it or is what it is done to.
    pub fn is_about(&self, track: &str) -> bool {
        self.from.track == track || self.to.track == track
    }
}

/// The next free task code after those there are.
pub fn next_code(rows: &[Task]) -> SharedString {
    let number = |task: &Task| task.code.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().ok();
    let top: u32 = rows.iter().filter_map(number).max().unwrap_or(0);
    format!("TSK-{}", top + 1).into()
}

pub fn seed_tasks() -> Vec<Task> {
    use TrackKind::{Aircraft, Sensor, Vessel};
    let end = |track: &'static str, name: &'static str, kind| End {
        track: track.into(),
        name: name.into(),
        kind,
    };
    let ferry = end("257200410", "FERRY JUNIPER", Vessel);
    let cargo = end("257300512", "CARGO LARKSPUR", Vessel);
    let ago = |minutes: i64| COAST_EPOCH - minutes * MINUTE;
    vec![
        Task {
            id: "task-41".into(),
            code: "TSK-41".into(),
            kind: TaskKind::Follow,
            state: TaskState::Executing,
            from: end("257100070", "PATROL 7", Vessel),
            to: cargo.clone(),
            priority: Priority::High,
            by: "ada".into(),
            note: "Bound for larkspur late; keep with it to the fairway.".into(),
            created_at: ago(30),
            started_at: Some(ago(18)),
            ended_at: None,
        },
        Task {
            id: "task-42".into(),
            code: "TSK-42".into(),
            kind: TaskKind::Investigate,
            state: TaskState::Pending,
            from: end("47a1c3", "TDV01", Aircraft),
            to: end("4b8e12", "FLT312", Aircraft),
            priority: Priority::Normal,
            by: "grace".into(),
            note: "Squawk changed twice over juniper.".into(),
            created_at: ago(6),
            started_at: None,
            ended_at: None,
        },
        Task {
            id: "task-39".into(),
            code: "TSK-39".into(),
            kind: TaskKind::Report,
            state: TaskState::Paused,
            from: end("radar-harbor", "Harbor radar", Sensor),
            to: ferry.clone(),
            priority: Priority::Normal,
            by: "linus".into(),
            note: "Report each stop between juniper and harbor.".into(),
            created_at: ago(50),
            started_at: Some(ago(42)),
            ended_at: None,
        },
        Task {
            id: "task-36".into(),
            code: "TSK-36".into(),
            kind: TaskKind::Investigate,
            state: TaskState::Done,
            from: end("257100020", "PILOT 2", Vessel),
            to: ferry,
            priority: Priority::Low,
            by: "margaret".into(),
            note: "".into(),
            created_at: ago(100),
            started_at: Some(ago(95)),
            ended_at: Some(ago(61)),
        },
        Task {
            id: "task-35".into(),
            code: "TSK-35".into(),
            kind: TaskKind::Follow,
            state: TaskState::Failed,
            from: end("257100031", "TUG ADA", Vessel),
            to: cargo,
            priority: Priority::Normal,
            by: "ada".into(),
            note: "Too slow to keep up.".into(),
            created_at: ago(140),
            started_at: Some(ago(130)),
            ended_at: Some(ago(118)),
        },
    ]
}

/// One of the watch's areas, how the maps draw it and whether they show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneRow {
    pub id: String,
    pub label: SharedString,
    pub tone: MapTone,
    pub fill: ZoneFill,
    pub edge: ZoneEdge,
    pub outline: Vec<Position>,
    pub visible: bool,
    pub note: SharedString,
}

impl ZoneRow {
    /// Whether a position lies inside its outline.
    pub fn holds(&self, (lat, lon): Position) -> bool {
        let mut within = false;
        for ((from_lat, from_lon), (to_lat, to_lon)) in self.edges() {
            if (from_lat > lat) != (to_lat > lat)
                && lon < (to_lon - from_lon) * (lat - from_lat) / (to_lat - from_lat) + from_lon
            {
                within = !within;
            }
        }
        within
    }

    /// Its area in square meters, on the sphere.
    pub fn area(&self) -> f64 {
        let strips = self.edges().map(|((from_lat, from_lon), (to_lat, to_lon))| {
            (to_lon - from_lon).to_radians() * (2.0 + from_lat.to_radians().sin() + to_lat.to_radians().sin())
        });
        (strips.sum::<f64>() * sokkel_gpui_maps::EARTH_RADIUS.powi(2) / 2.0).abs()
    }

    fn edges(&self) -> impl Iterator<Item = (Position, Position)> {
        let ends = self.outline.iter().cycle().skip(1);
        self.outline.iter().copied().zip(ends.copied())
    }
}

/// The zones a position lies in.
pub fn zones_at(at: Position, zones: &[ZoneRow]) -> impl Iterator<Item = &ZoneRow> {
    zones.iter().filter(move |zone| zone.holds(at))
}

pub fn seed_zones() -> Vec<ZoneRow> {
    let zone = |id: &str, label: &'static str, tone, fill, edge, outline: &[Position], note: &'static str| ZoneRow {
        id: id.into(),
        label: label.into(),
        tone,
        fill,
        edge,
        outline: outline.to_vec(),
        visible: true,
        note: note.into(),
    };
    vec![
        zone(
            "anchorage",
            "Anchorage",
            MapTone::Neutral,
            ZoneFill::Solid,
            ZoneEdge::Solid,
            &[(60.3, 4.72), (60.29, 4.9), (60.42, 4.95), (60.48, 4.82), (60.4, 4.7)],
            "Where ships wait for a berth at harbor.",
        ),
        zone(
            "closed-area",
            "Closed area",
            MapTone::Hostile,
            ZoneFill::Hatched,
            ZoneEdge::Dashed,
            &[(60.95, 3.7), (61.05, 4.35), (60.7, 4.7), (60.1, 4.45), (60.15, 3.95)],
            "No entry without leave from the watch.",
        ),
        zone(
            "patrol-box",
            "Patrol box",
            MapTone::Friend,
            ZoneFill::None,
            ZoneEdge::Dashed,
            &[(61.25, 4.75), (61.25, 5.6), (62.35, 5.6), (62.35, 4.75)],
            "Patrol 7's waters.",
        ),
        zone(
            "survey-area",
            "Survey area",
            MapTone::Unknown,
            ZoneFill::Hatched,
            ZoneEdge::Solid,
            &[(61.3, 3.1), (61.3, 3.9), (62.0, 3.9), (62.0, 3.1)],
            "Survey 1 flies its lines here.",
        ),
        ZoneRow {
            visible: false,
            ..zone(
                "boarding",
                "Pilot boarding",
                MapTone::Plain,
                ZoneFill::Solid,
                ZoneEdge::Solid,
                &arc((60.1, 4.72), 8000.0, 0.0, 360.0, 48),
                "Where the pilots board inbound ships.",
            )
        },
    ]
}

/// What someone on watch did.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Deed {
    /// Set a track's affiliation, from the one it had.
    Judged {
        was: Option<TrackAffiliation>,
        affiliation: TrackAffiliation,
    },
    /// Set, edited or moved a task, as these words say.
    Task(SharedString),
    /// Showed, hid or edited a zone, as these words say.
    Zone(SharedString),
}

/// A line of the log that someone on watch wrote by what they did.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    /// The simulated moment it was done.
    pub at: i64,
    /// The track it was about, when one, and what that is.
    pub track: Option<(SharedString, TrackKind)>,
    pub name: SharedString,
    pub deed: Deed,
    pub by: SharedString,
}

/// An affiliation someone on watch set on a track, from a moment on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Judgment {
    pub id: String,
    pub track: SharedString,
    pub affiliation: TrackAffiliation,
    pub at: i64,
    pub by: SharedString,
}

/// The judgments as the feed takes them, the oldest first, so of two made at one moment the later
/// holds.
pub fn judged(rows: &[Judgment]) -> Vec<CoastJudgment> {
    let oldest_first = rows.iter().rev().map(|row| CoastJudgment {
        track: row.track.clone(),
        affiliation: row.affiliation,
        at: row.at,
    });
    oldest_first.collect()
}

macro_rules! rows {
    ($($row:ty),*) => {$(
        impl Row for $row {
            fn id(&self) -> &str {
                &self.id
            }
        }
    )*};
}

rows!(Task, ZoneRow, Entry, Judgment);

/// How positions are written: latitude and longitude, or an MGRS grid reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Coordinates {
    LatLon,
    Mgrs,
}

/// How latitude and longitude are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Degrees {
    Decimal,
    Dms,
}

/// The units the watch writes in, what its map draws, and how the simulated feed runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub unit: DistanceUnit,
    pub coordinates: Coordinates,
    pub degrees: Degrees,
    /// How many simulated seconds pass in one: 1, 10, 30 or 60.
    pub speed: u32,
    pub paused: bool,
    /// The same seed brings the same contacts.
    pub seed: u32,
    pub trails: bool,
    pub labels: bool,
    /// Whether the radars' cover and the rings round harbor are drawn.
    pub coverage: bool,
    /// Whether a line joins each running task's unit to its target.
    pub links: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            unit: DistanceUnit::Nmi,
            coordinates: Coordinates::LatLon,
            degrees: Degrees::Decimal,
            speed: 30,
            paused: false,
            seed: 1,
            trails: true,
            labels: true,
            coverage: true,
            links: true,
        }
    }
}

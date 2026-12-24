//! What a case is made of: the public entities it looks at, the sources collectors read them from,
//! the captures those bring in, the links between the entities, the events on its timeline, the
//! analysts' notes and the findings its report states.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{FileKind, Icon, StatusColor, icons};
use sokkel_gpui_tracking::Position;
use tidevann_shared::backend::Row;

use crate::imagery::Scene;

/// The analysts who work the cases.
pub const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];

/// Who works in this window.
pub const ME: &str = "ada";

macro_rules! rows {
    ($($row:ident),*) => {$(
        impl Row for $row {
            fn id(&self) -> &str {
                &self.id
            }
        }
    )*};
}

rows!(Case, Entity, Link, Source, Capture, Event, Note, Finding);

/// What belongs to a case, by its id.
pub trait InCase {
    fn case(&self) -> &SharedString;
}

macro_rules! in_case {
    ($($row:ident),*) => {$(
        impl InCase for $row {
            fn case(&self) -> &SharedString {
                &self.case
            }
        }
    )*};
}

in_case!(Entity, Link, Source, Capture, Event, Note, Finding);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseStatus {
    #[default]
    Open,
    Review,
    Closed,
}

impl CaseStatus {
    pub const ALL: [Self; 3] = [Self::Open, Self::Review, Self::Closed];

    /// Its name in the app's states, as a chip shows it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "case-open",
            Self::Review => "case-review",
            Self::Closed => "case-closed",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Review => "In review",
            Self::Closed => "Closed",
        }
    }

    pub fn color(self) -> StatusColor {
        match self {
            Self::Open => StatusColor::Info,
            Self::Review => StatusColor::Warning,
            Self::Closed => StatusColor::Good,
        }
    }
}

/// Where a case's map starts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub center: Position,
    pub zoom: f64,
}

/// A case: one question about public information, the analysts on it, and how sure they are of the
/// answer so far.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Case {
    pub id: SharedString,
    pub name: SharedString,
    /// The question the case answers.
    pub summary: SharedString,
    pub status: CaseStatus,
    pub lead: SharedString,
    pub analysts: Vec<SharedString>,
    /// From 0 (not rated) to 5.
    pub confidence: usize,
    pub tags: Vec<SharedString>,
    pub region: Region,
    pub opened: i64,
    pub updated: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntityKind {
    Organization,
    Vessel,
    Aircraft,
    Site,
    Domain,
    Document,
    Account,
}

impl EntityKind {
    pub const ALL: [Self; 7] = [
        Self::Organization,
        Self::Vessel,
        Self::Aircraft,
        Self::Site,
        Self::Domain,
        Self::Document,
        Self::Account,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::Organization => "Organization",
            Self::Vessel => "Vessel",
            Self::Aircraft => "Aircraft",
            Self::Site => "Site",
            Self::Domain => "Domain",
            Self::Document => "Document",
            Self::Account => "Account",
        }
    }

    pub fn key(self) -> String {
        self.word().to_lowercase()
    }

    pub fn plural(self) -> String {
        match self {
            Self::Aircraft => self.word().to_owned(),
            _ => format!("{}s", self.word()),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Organization => icons::BUILDING_2,
            Self::Vessel => icons::SHIP,
            Self::Aircraft => icons::PLANE,
            Self::Site => icons::MAP_PIN,
            Self::Domain => icons::GLOBE,
            Self::Document => icons::FILE_TEXT,
            Self::Account => icons::SQUARE_USER,
        }
    }
}

/// How a vessel or an aircraft goes, in the simulation the collectors read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    /// Round these, from the last back to the first.
    pub points: Vec<Position>,
    pub knots: f64,
}

/// A public thing a case looks at: an organization, a vessel, a site, a domain and the like. Never a
/// private person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: SharedString,
    pub case: SharedString,
    pub kind: EntityKind,
    pub name: SharedString,
    pub summary: SharedString,
    pub confidence: usize,
    pub tags: Vec<SharedString>,
    /// What the public record says of it, as terms and values: a registry number, a flag.
    pub facts: Vec<(SharedString, SharedString)>,
    /// Where a site stands.
    pub position: Option<Position>,
    /// A vessel's number, which its AIS reports carry.
    pub mmsi: Option<u32>,
    /// An aircraft's transponder address, which its flight reports carry.
    pub hex: Option<SharedString>,
    pub callsign: Option<SharedString>,
    pub route: Option<Route>,
    /// An aircraft's altitude.
    pub feet: Option<u32>,
    /// How a site is pictured from above.
    pub scene: Option<Scene>,
    pub added: i64,
}

impl Entity {
    pub fn new(
        id: impl Into<SharedString>,
        case: impl Into<SharedString>,
        kind: EntityKind,
        name: impl Into<SharedString>,
        summary: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            case: case.into(),
            kind,
            name: name.into(),
            summary: summary.into(),
            confidence: 3,
            tags: Vec::new(),
            facts: Vec::new(),
            position: None,
            mmsi: None,
            hex: None,
            callsign: None,
            route: None,
            feet: None,
            scene: None,
            added: 0,
        }
    }

    pub fn fact(&self, term: &str) -> Option<&SharedString> {
        self.facts.iter().find(|(one, _)| one == term).map(|(_, value)| value)
    }
}

/// A link between two entities, read from one to the other: "operates", "registered at".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: SharedString,
    pub case: SharedString,
    pub from: SharedString,
    pub to: SharedString,
    pub relation: SharedString,
    pub confidence: usize,
}

impl Link {
    pub fn touches(&self, entity: &str) -> bool {
        self.from == entity || self.to == entity
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Records,
    Ais,
    Flights,
    Registry,
    Web,
    Imagery,
}

impl SourceKind {
    pub const ALL: [Self; 6] = [
        Self::Records,
        Self::Ais,
        Self::Flights,
        Self::Registry,
        Self::Web,
        Self::Imagery,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Records => "records",
            Self::Ais => "ais",
            Self::Flights => "flights",
            Self::Registry => "registry",
            Self::Web => "web",
            Self::Imagery => "imagery",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Records => "Public records",
            Self::Ais => "AIS tracks",
            Self::Flights => "Flight tracks",
            Self::Registry => "Registry extracts",
            Self::Web => "Web captures",
            Self::Imagery => "Imagery",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Records => icons::LANDMARK,
            Self::Ais => icons::RADIO,
            Self::Flights => icons::PLANE,
            Self::Registry => icons::NEWSPAPER,
            Self::Web => icons::GLOBE,
            Self::Imagery => icons::SATELLITE,
        }
    }

    /// The kinds of entity a source of this kind reads about.
    pub fn reads(self) -> &'static [EntityKind] {
        match self {
            Self::Ais => &[EntityKind::Vessel],
            Self::Flights => &[EntityKind::Aircraft],
            Self::Registry => &[EntityKind::Organization],
            Self::Web => &[EntityKind::Domain],
            Self::Imagery => &[EntityKind::Site],
            Self::Records => &EntityKind::ALL,
        }
    }
}

/// A public source a collector reads for a case, about the entities it names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: SharedString,
    pub case: SharedString,
    pub kind: SourceKind,
    pub name: SharedString,
    /// The entities it reads about.
    pub targets: Vec<SharedString>,
    /// Whether its collector runs.
    pub active: bool,
    pub runs: usize,
    pub last_run: Option<i64>,
}

/// A box over a picture, in shares of its size from its top left corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub id: SharedString,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub label: Option<SharedString>,
    /// How sure the finder is, from 0 to 1; none for one drawn by hand.
    pub confidence: Option<f64>,
}

/// What a capture holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Content {
    Text(SharedString),
    /// A scene seen from above, drawn from a seed.
    Scene(Scene, u32),
    /// A picture an analyst added, its file in base64.
    Picture(SharedString),
    /// A file too large to keep, or of a kind that is not shown.
    Nothing,
}

/// A capture in the evidence log: what a collector or an analyst took from a source, when, and its
/// SHA-256.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub id: SharedString,
    pub case: SharedString,
    /// The source it came from; none for a file an analyst added.
    pub source: Option<SharedString>,
    /// None for a file an analyst added.
    pub kind: Option<SourceKind>,
    pub name: SharedString,
    pub content: Content,
    /// What a picture shows, marked over it: by the imagery collector's finder, then named by the
    /// analysts.
    pub marks: Vec<Mark>,
    pub at: i64,
    /// In bytes.
    pub size: u64,
    /// The SHA-256 of the content, in hex.
    pub hash: SharedString,
    /// The collector's name, or the analyst who added it.
    pub by: SharedString,
    pub entities: Vec<SharedString>,
    pub reviewed: bool,
}

impl Capture {
    pub fn file(&self) -> FileKind {
        file_kind(&self.name)
    }

    /// Where it came from, in words.
    pub fn came_from(&self) -> &'static str {
        self.kind.map_or("Added by hand", SourceKind::word)
    }

    pub fn is_picture(&self) -> bool {
        matches!(self.content, Content::Scene(..) | Content::Picture(_))
    }
}

/// What a file is by its name; a receiver's sentences are text, and a web page is code.
pub fn file_kind(name: &str) -> FileKind {
    let name = name.to_lowercase();
    match name.rsplit_once('.') {
        Some((_, "nmea" | "log")) => FileKind::Text,
        Some((_, "html")) => FileKind::Code,
        _ => FileKind::of(&name),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Observed,
    Analysis,
}

impl EventKind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Observed => "Observed",
            Self::Analysis => "Analysis",
        }
    }
}

/// How an event reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Neutral,
    Running,
    Succeeded,
    Failed,
    Waiting,
    Skipped,
}

impl Tone {
    /// The state the timeline marks it as; plain where there is none.
    pub fn status(self) -> Option<&'static str> {
        match self {
            Self::Neutral => None,
            Self::Running => Some("running"),
            Self::Succeeded => Some("succeeded"),
            Self::Failed => Some("failed"),
            Self::Waiting => Some("waiting"),
            Self::Skipped => Some("skipped"),
        }
    }
}

/// Something that happened in a case's world or its work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: SharedString,
    pub case: SharedString,
    pub kind: EventKind,
    pub at: i64,
    pub title: SharedString,
    pub detail: SharedString,
    pub tone: Tone,
    pub entity: Option<SharedString>,
    pub capture: Option<SharedString>,
}

/// An analyst's note in markdown, its `[[links]]` naming entities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: SharedString,
    pub case: SharedString,
    pub title: SharedString,
    pub body: SharedString,
    pub author: SharedString,
    pub updated: i64,
}

/// A finding the report states, how sure the analysts are of it, and the captures it rests on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: SharedString,
    pub case: SharedString,
    pub statement: SharedString,
    pub confidence: usize,
    pub evidence: Vec<SharedString>,
    pub author: SharedString,
    pub at: i64,
}

/// The words of each confidence, from the analysts' scale.
pub const CONFIDENCE: [&str; 6] = [
    "Not rated",
    "Remote",
    "Unlikely",
    "Even chance",
    "Likely",
    "Almost certain",
];

pub fn confidence_word(value: usize) -> &'static str {
    CONFIDENCE[value.min(5)]
}

/// How the workbench behaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Whether the collectors run at all.
    pub collecting: bool,
    /// Seconds between two collector runs; each takes the source longest waiting.
    pub every: u32,
    /// Whether something a collector sees happen is told in the corner.
    pub notify: bool,
    /// Whether the report lists each capture's SHA-256.
    pub hashes: bool,
    /// Whether the report lists the entities and their links.
    pub entities: bool,
    /// Whether the notes' editor folds long lines.
    pub wrap: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            collecting: true,
            every: 30,
            notify: true,
            hashes: true,
            entities: true,
            wrap: true,
        }
    }
}

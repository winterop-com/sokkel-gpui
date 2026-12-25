//! What the watch keeps: each camera's state and view, the zones drawn on them, the alerts they
//! raised and the tags people on watch put on what the finder saw. The pictures, and everything in
//! them, come from the scenes in `sim::world`.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{ChipTone, PicturePoint, PictureZone, StatusColor};
use sokkel_gpui_media::{CameraState, DetectionLook, DetectionOverlay};
use tidevann_shared::backend::Row;

use crate::sim::world::{CAMERAS, HOME, Label, View, to_picture};

/// Who is on watch here.
pub const ME: &str = "ada";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Live,
    Recording,
    Offline,
    Connecting,
    Asleep,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::Recording => "Recording",
            Self::Offline => "Offline",
            Self::Connecting => "Connecting",
            Self::Asleep => "Asleep",
        }
    }

    /// Whether a camera sends a picture.
    pub fn sends(self) -> bool {
        matches!(self, Self::Live | Self::Recording)
    }

    pub fn drawn(self) -> CameraState {
        match self {
            Self::Live => CameraState::Live,
            Self::Recording => CameraState::Recording,
            Self::Offline => CameraState::Offline,
            Self::Connecting => CameraState::Connecting,
            Self::Asleep => CameraState::Asleep,
        }
    }
}

/// A camera as the watch keeps it: its state, where it looks, and since when it records. Moments
/// are scene seconds, which are those since the epoch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraRow {
    pub id: String,
    pub state: State,
    pub view: View,
    /// The preset it stands at, until it is turned by hand.
    pub preset: Option<String>,
    /// Since when it has recorded; none while it does not.
    pub recording_since: Option<f64>,
    /// Since when a battery camera has rested: its last picture is from then.
    pub asleep_since: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneKind {
    Region,
    Line,
}

impl ZoneKind {
    pub fn drawn(self) -> sokkel_gpui::ZoneKind {
        match self {
            Self::Region => sokkel_gpui::ZoneKind::Region,
            Self::Line => sokkel_gpui::ZoneKind::Line,
        }
    }
}

/// How loud a zone is: primary only counts what enters, warning and critical raise an alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Primary,
    Warning,
    Critical,
}

impl Tone {
    pub const ALL: [Self; 3] = [Self::Primary, Self::Warning, Self::Critical];

    pub fn key(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    pub fn chip(self) -> ChipTone {
        match self {
            Self::Primary => ChipTone::Neutral,
            Self::Warning => ChipTone::Warning,
            Self::Critical => ChipTone::Critical,
        }
    }

    pub fn status(self) -> StatusColor {
        match self {
            Self::Primary => StatusColor::Neutral,
            Self::Warning => StatusColor::Warning,
            Self::Critical => StatusColor::Critical,
        }
    }

    fn drawn(self) -> sokkel_gpui::ZoneTone {
        match self {
            Self::Primary => sokkel_gpui::ZoneTone::Primary,
            Self::Warning => sokkel_gpui::ZoneTone::Warning,
            Self::Critical => sokkel_gpui::ZoneTone::Critical,
        }
    }
}

/// A zone on a camera's picture, its corners in the camera's panorama so it stays put as the
/// camera turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneRow {
    pub id: String,
    pub camera: String,
    pub name: String,
    pub kind: ZoneKind,
    pub points: Vec<[f64; 2]>,
    pub tone: Tone,
    /// What it watches for.
    pub labels: Vec<Label>,
}

impl ZoneRow {
    /// The zone as a picture through `view` shows it.
    pub fn shown(&self, view: View) -> PictureZone {
        let points = self.points.iter().map(|point| -> PicturePoint {
            let [x, y] = to_picture(view, *point);
            [x as f32, y as f32]
        });
        PictureZone::new(self.id.clone(), self.name.clone(), self.kind.drawn(), points).tone(self.tone.drawn())
    }
}

/// An alert a zone raised: what entered or crossed it, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertRow {
    pub id: String,
    pub camera: String,
    pub zone: String,
    pub zone_name: String,
    /// Never primary, which raises none.
    pub tone: Tone,
    /// The finder's detection, which the review and the sightings know it by.
    pub detection: String,
    pub label: Label,
    pub at: f64,
    pub read: bool,
    /// Who took it, once someone has.
    pub taken_by: Option<String>,
}

impl AlertRow {
    pub fn title(&self) -> String {
        format!("{} in {}", self.label.words(), self.zone_name)
    }

    pub fn open(&self) -> bool {
        self.taken_by.is_none()
    }
}

/// What people on watch said of something the finder saw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkRow {
    /// The camera and the detection: `harbor-gate/p2-418`.
    pub id: String,
    pub tags: Vec<SharedString>,
}

macro_rules! rows {
    ($($row:ty),*) => {
        $(impl Row for $row {
            fn id(&self) -> &str {
                &self.id
            }
        })*
    };
}
rows!(CameraRow, ZoneRow, AlertRow, MarkRow);

/// How the finder's boxes are drawn and how alerts are told.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub look: Look,
    /// Seconds of each thing's path drawn behind it; none at 0.
    pub trail: u32,
    /// Whether each box's tag says its id.
    pub ids: bool,
    /// Whether the zones are drawn over a camera's picture.
    pub zones: bool,
    /// Whether a new critical alert is told in the corner, beside the bell.
    pub toasts: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            look: Look::Brackets,
            trail: 2,
            ids: false,
            zones: true,
            toasts: true,
        }
    }
}

impl Prefs {
    /// The finder's boxes as these have them drawn.
    pub fn drawn(&self, boxes: DetectionOverlay) -> DetectionOverlay {
        let boxes = boxes.look(self.look.drawn()).trail(f64::from(self.trail));
        if self.ids { boxes.ids() } else { boxes }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Box,
    Brackets,
    Marker,
}

impl Look {
    pub const ALL: [Self; 3] = [Self::Box, Self::Brackets, Self::Marker];

    pub fn key(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Brackets => "brackets",
            Self::Marker => "marker",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Box => "Outline",
            Self::Brackets => "Corners",
            Self::Marker => "Dot",
        }
    }

    fn drawn(self) -> DetectionLook {
        match self {
            Self::Box => DetectionLook::Box,
            Self::Brackets => DetectionLook::Brackets,
            Self::Marker => DetectionLook::Marker,
        }
    }
}

/// The tags offered on a sighting.
pub const TAG_SUGGESTIONS: [&str; 10] = [
    "staff",
    "visitor",
    "delivery",
    "pilot boat",
    "ferry",
    "fishing",
    "after hours",
    "checked",
    "false alarm",
    "follow up",
];

/// The cameras as the watch starts them, opened at `start`.
pub fn seed_cameras(start: f64) -> Vec<CameraRow> {
    let row = |camera: &crate::sim::world::CameraSpec| {
        let state = match (camera.id, camera.battery) {
            ("larkspur-pier", _) => State::Offline,
            (_, true) => State::Asleep,
            _ => State::Recording,
        };
        CameraRow {
            id: camera.id.to_owned(),
            state,
            view: HOME,
            preset: None,
            recording_since: (state == State::Recording).then_some(start - 3.0 * 3600.0),
            asleep_since: camera.battery.then_some(start - 600.0),
        }
    };
    CAMERAS.iter().map(row).collect()
}

/// The watch's own zones, in each camera's panorama: x across 0 to 2, y down 0 to 1.
pub fn seed_zones() -> Vec<ZoneRow> {
    use Label::{Person, Vehicle, Vessel};
    use Tone::{Critical, Primary, Warning};
    use ZoneKind::{Line, Region};
    let zone = |id: &str, camera: &str, name: &str, kind, points: &[[f64; 2]], tone, label| ZoneRow {
        id: id.to_owned(),
        camera: camera.to_owned(),
        name: name.to_owned(),
        kind,
        points: points.to_vec(),
        tone,
        labels: vec![label],
    };
    let quay = [[0.9, 0.8], [1.2, 0.8], [1.2, 0.98], [0.9, 0.98]];
    let mouth = [[1.3, 0.45], [1.3, 0.75]];
    let gate = [[0.9, 0.84], [1.25, 0.84], [1.3, 0.99], [0.85, 0.99]];
    let gate_line = [[1.05, 0.6], [1.05, 0.82]];
    let dock = [[0.3, 0.82], [0.7, 0.82], [0.7, 0.98], [0.3, 0.98]];
    let yard = [[0.7, 0.86], [1.3, 0.86], [1.3, 0.99], [0.7, 0.99]];
    let turnoff = [[0.9, 0.6], [0.9, 0.82]];
    let pier = [[1.2, 0.8], [1.6, 0.8], [1.6, 0.98], [1.2, 0.98]];
    vec![
        zone("quay-edge", "harbor-quay", "Quay edge", Region, &quay, Warning, Person),
        zone(
            "harbor-mouth",
            "harbor-quay",
            "Harbor mouth",
            Line,
            &mouth,
            Warning,
            Vessel,
        ),
        zone("gate", "harbor-gate", "Gate", Region, &gate, Critical, Person),
        zone(
            "gate-line",
            "harbor-gate",
            "Gate line",
            Line,
            &gate_line,
            Primary,
            Vehicle,
        ),
        zone("dock", "juniper-dock", "Dock", Region, &dock, Primary, Person),
        zone("yard", "juniper-yard", "Yard", Region, &yard, Warning, Person),
        zone("turnoff", "larkspur-road", "Turnoff", Line, &turnoff, Primary, Vehicle),
        zone("pier-end", "larkspur-pier", "Pier end", Region, &pier, Critical, Person),
    ]
}

//! The media bin: the sources every project cuts from. A picture is a scene painted at any second,
//! a sound is made sample by sample from the same kind of scene, so a clip plays, scrubs and steps
//! by the frame with no file behind it.

use image::RgbaImage;
use sokkel_gpui::KindColor::{self, Blue, Green, Jade, Pink, Teal, Violet};
use tidevann_shared::clips::{SOUND_RATE, SceneKind, SceneSpec, paint, synthesize};

use crate::model::TrackKind::{self, Audio, Video};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    /// The kind of track its clips go on.
    pub kind: TrackKind,
    pub scene: SceneKind,
    /// Two hues, and the seed of what is drawn at random.
    pub look: (f64, f64, u32),
    /// Its whole length in seconds.
    pub duration: f64,
    /// Where it was recorded.
    pub place: &'static str,
    /// The color its clips wear on the timeline.
    pub color: KindColor,
}

#[allow(clippy::too_many_arguments)]
const fn source(
    id: &'static str,
    name: &'static str,
    kind: TrackKind,
    scene: SceneKind,
    look: (f64, f64, u32),
    duration: f64,
    place: &'static str,
    color: KindColor,
) -> Source {
    Source {
        id,
        name,
        kind,
        scene,
        look,
        duration,
        place,
        color,
    }
}

/// The bin: nine pictures, then four sounds.
pub const SOURCES: [Source; 13] = [
    source(
        "harbor-dawn",
        "Harbor at dawn",
        Video,
        SceneKind::Sea,
        (212.0, 28.0, 11),
        24.0,
        "A harbor town on the northern coast",
        Blue,
    ),
    source(
        "lighthouse",
        "Lighthouse beam",
        Video,
        SceneKind::Lighthouse,
        (225.0, 48.0, 23),
        18.0,
        "A headland on the western coast",
        Violet,
    ),
    source(
        "coast-line",
        "Coast line train",
        Video,
        SceneKind::Train,
        (200.0, 30.0, 37),
        20.0,
        "A valley line inland",
        Teal,
    ),
    source(
        "ridge-snow",
        "Snow on the ridge",
        Video,
        SceneKind::Peaks,
        (215.0, 190.0, 41),
        16.0,
        "A mountain range in the north",
        Jade,
    ),
    source(
        "aurora",
        "Aurora over the fjord",
        Video,
        SceneKind::Aurora,
        (230.0, 140.0, 53),
        22.0,
        "A fjord in the far north",
        Green,
    ),
    source(
        "city-rain",
        "City in the rain",
        Video,
        SceneKind::Rain,
        (220.0, 38.0, 67),
        14.0,
        "A port city",
        Pink,
    ),
    source(
        "tide-chart",
        "Tide chart",
        Video,
        SceneKind::Tide,
        (205.0, 185.0, 71),
        12.0,
        "The harbor office",
        Blue,
    ),
    source(
        "ferry-route",
        "Ferry route",
        Video,
        SceneKind::Islands,
        (196.0, 95.0, 83),
        20.0,
        "An archipelago in the south",
        Teal,
    ),
    source(
        "wind-farm",
        "Wind over the fields",
        Video,
        SceneKind::Fields,
        (205.0, 100.0, 97),
        18.0,
        "Farmland on the plains",
        Jade,
    ),
    source(
        "surf",
        "Surf on the breakwater",
        Audio,
        SceneKind::Sea,
        (0.0, 0.0, 4),
        30.0,
        "A harbor town on the northern coast",
        Teal,
    ),
    source(
        "rails",
        "Wheels on the rails",
        Audio,
        SceneKind::Train,
        (0.0, 0.0, 5),
        24.0,
        "A valley line inland",
        Violet,
    ),
    source(
        "roof-rain",
        "Rain on the roof",
        Audio,
        SceneKind::Rain,
        (0.0, 0.0, 2),
        20.0,
        "A port city",
        Pink,
    ),
    source(
        "high-wind",
        "Wind on the ridge",
        Audio,
        SceneKind::Peaks,
        (0.0, 0.0, 3),
        26.0,
        "A mountain range in the north",
        Green,
    ),
];

pub fn source_of(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|source| source.id == id)
}

/// How many levels a second of sound is drawn with.
pub const LEVELS: usize = 8;

impl Source {
    pub fn spec(&self) -> SceneSpec {
        let (hue, accent, seed) = self.look;
        SceneSpec {
            kind: self.scene,
            hue,
            accent,
            seed,
            title: self.name.to_owned(),
            channel: "Tidevann".to_owned(),
            duration: self.duration,
        }
    }

    /// Its picture at second `t`, without the title card a scene can carry.
    pub fn paint(&self, t: f64, size: (u32, u32)) -> RgbaImage {
        paint(&self.spec(), t.clamp(0.0, self.duration), size, false)
    }

    /// The second the bin shows a picture at.
    pub fn poster(&self) -> f64 {
        self.duration * 0.35
    }

    /// Its two channels, [`SOUND_RATE`] samples a second.
    pub fn sound(&self) -> (Vec<f32>, Vec<f32>) {
        synthesize(&self.spec())
    }

    /// How loud the sound is in each eighth of a second, the loudest 1.
    pub fn levels(&self) -> Vec<f64> {
        let (left, right) = self.sound();
        let step = SOUND_RATE as usize / LEVELS;
        // every sixteenth sample is enough for a bar
        let loud = |part: &[f32]| {
            let part = part.iter().step_by(16).map(|sample| f64::from(*sample).abs());
            part.fold(0.0, f64::max)
        };
        let peaks = left.chunks(step).zip(right.chunks(step));
        let peaks: Vec<f64> = peaks.map(|(left, right)| loud(left).max(loud(right))).collect();
        let loudest = peaks.iter().copied().fold(0.0, f64::max);
        let scale = |peak: f64| if loudest == 0.0 { 0.0 } else { peak / loudest };
        peaks.into_iter().map(scale).collect()
    }
}

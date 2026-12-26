//! The colors of the overlays on a map.

use gpui::Hsla;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Tokens, TrackAffiliation};

/// The owner of an overlay: a side, with the color of a track's affiliation, the app itself, or
/// nobody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MapTone {
    Friend,
    Hostile,
    Neutral,
    Unknown,
    Pending,
    /// A thing of the app itself, such as the area that it serves.
    Primary,
    #[default]
    Plain,
}

impl MapTone {
    /// All tones, in the order of a legend.
    pub const ALL: [Self; 7] = [
        Self::Friend,
        Self::Hostile,
        Self::Neutral,
        Self::Unknown,
        Self::Pending,
        Self::Primary,
        Self::Plain,
    ];

    /// The color token of the tone.
    pub fn token(self) -> &'static str {
        match self {
            Self::Friend => TrackAffiliation::Friend.token(),
            Self::Hostile => TrackAffiliation::Hostile.token(),
            Self::Neutral => TrackAffiliation::Neutral.token(),
            Self::Unknown => TrackAffiliation::Unknown.token(),
            Self::Pending => TrackAffiliation::Pending.token(),
            Self::Primary => "primary",
            Self::Plain => "muted-foreground",
        }
    }
}

impl From<TrackAffiliation> for MapTone {
    fn from(affiliation: TrackAffiliation) -> Self {
        match affiliation {
            TrackAffiliation::Friend => Self::Friend,
            TrackAffiliation::Hostile => Self::Hostile,
            TrackAffiliation::Neutral => Self::Neutral,
            TrackAffiliation::Unknown => Self::Unknown,
            TrackAffiliation::Pending => Self::Pending,
        }
    }
}

/// Colors for some tones in place of their tokens'.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ToneColors(Vec<(MapTone, Hsla)>);

impl ToneColors {
    pub fn set(&mut self, tone: MapTone, color: Hsla) {
        self.0.retain(|(one, _)| *one != tone);
        self.0.push((tone, color));
    }

    pub fn color(&self, t: &Tokens, tone: MapTone) -> Hsla {
        let own = self.0.iter().find(|(one, _)| *one == tone);
        own.map_or_else(|| t.color(tone.token()), |(_, color)| *color)
    }
}

/// A color moved toward white by `share`.
pub(crate) fn mix_white(color: Hsla, share: f32) -> Hsla {
    color.blend(Hsla {
        a: share,
        ..gpui::white()
    })
}

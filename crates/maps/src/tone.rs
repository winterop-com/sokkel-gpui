//! The colors overlays on a map are drawn in.

use gpui::Hsla;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Tokens, TrackAffiliation};

/// Whose an overlay is: a side's, as a track's affiliation is drawn; the app's own; or nobody's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MapTone {
    Friend,
    Hostile,
    Neutral,
    Unknown,
    Pending,
    /// What belongs to the app itself, such as the area it serves.
    Primary,
    #[default]
    Plain,
}

impl MapTone {
    /// Every tone, in the order a legend lists them.
    pub const ALL: [Self; 7] = [
        Self::Friend,
        Self::Hostile,
        Self::Neutral,
        Self::Unknown,
        Self::Pending,
        Self::Primary,
        Self::Plain,
    ];

    /// The color it is drawn in.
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

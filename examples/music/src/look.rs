//! The visualizer's looks the settings and the player's picker offer, and how each is drawn.

use serde::{Deserialize, Serialize};
use sokkel_gpui_media::{SoundEffect, SoundKind, SoundRamp, SoundVisualizer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Spectrum,
    Mirror,
    Area,
    Wave,
    Ring,
}

/// The colors it is drawn in, from quiet to loud.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ramp {
    #[default]
    Theme,
    Heat,
    Cool,
    Lagoon,
    Ink,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    #[default]
    None,
    Glow,
    Trails,
}

pub const LOOKS: [(Look, &str); 5] = [
    (Look::Spectrum, "Bars"),
    (Look::Mirror, "Mirror"),
    (Look::Area, "Area"),
    (Look::Wave, "Wave"),
    (Look::Ring, "Ring"),
];

pub const RAMPS: [(Ramp, &str); 5] = [
    (Ramp::Theme, "Theme"),
    (Ramp::Heat, "Heat"),
    (Ramp::Cool, "Cool"),
    (Ramp::Lagoon, "Lagoon"),
    (Ramp::Ink, "Ink"),
];

pub const EFFECTS: [(Effect, &str); 3] = [
    (Effect::None, "None"),
    (Effect::Glow, "Glow"),
    (Effect::Trails, "Trails"),
];

/// A visualizer in a look, its colors and its effect.
pub fn dressed(look: Look, ramp: Ramp, effect: Effect) -> SoundVisualizer {
    let ramp = match ramp {
        Ramp::Theme => SoundRamp::primary(),
        Ramp::Heat => SoundRamp::heat(),
        Ramp::Cool => SoundRamp::cool(),
        Ramp::Lagoon => SoundRamp::lagoon(),
        Ramp::Ink => SoundRamp::ink(),
    };
    let effect = match effect {
        Effect::None => SoundEffect::None,
        Effect::Glow => SoundEffect::Glow,
        Effect::Trails => SoundEffect::Trails,
    };
    let picture = SoundVisualizer::new().ramp(ramp).effect(effect);
    match look {
        Look::Spectrum => picture,
        Look::Mirror => picture.mirror(),
        Look::Area => picture.kind(SoundKind::Area),
        Look::Wave => picture.kind(SoundKind::Wave),
        Look::Ring => picture.kind(SoundKind::Ring),
    }
}

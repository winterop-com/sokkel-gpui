//! Kicker (sokkel-design `parts/kicker`): the small line over a slide's headline.

use gpui::{App, SharedString, Window, div, prelude::*, px};

use crate::{PaintExt, TextExt, TextRole, Weight, tokens, tracked};

/// What a line laid over a picture or a stage says by its ink.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoOverlayTone {
    #[default]
    Primary,
    Neutral,
    Warning,
    Critical,
}

impl VideoOverlayTone {
    /// The tone's name in the parts' paints.
    pub fn key(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Neutral => "neutral",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

#[derive(IntoElement)]
pub struct Kicker {
    words: SharedString,
    tone: VideoOverlayTone,
    scale: f32,
}

impl Kicker {
    pub fn new(words: impl Into<SharedString>) -> Self {
        Self {
            words: words.into(),
            tone: VideoOverlayTone::default(),
            scale: 1.0,
        }
    }

    pub fn tone(mut self, tone: VideoOverlayTone) -> Self {
        self.tone = tone;
        self
    }

    /// How large the stage it stands on is drawn.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

impl RenderOnce for Kicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let spec = t.role(TextRole::Base);
        div()
            .id("kicker")
            .aria_label(self.words.clone())
            .weight(&t, Weight::Semibold)
            .text_size(px(spec.size * self.scale))
            .line_height(px(spec.line_height * self.scale))
            .paint(t.paint(&format!("kicker.{}.rest.container", self.tone.key())))
            .child(tracked(self.words.to_uppercase(), t.role(TextRole::Eyebrow).tracking))
    }
}

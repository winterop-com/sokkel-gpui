//! Loading bar (sokkel-ui `LoadingBar`): a thin line for a wait. If the progress is known, the line fills up to it. If
//! not, the line slides.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, ElementId, Hsla, Pixels, Role, SharedString, Window, div, prelude::*, px,
    relative,
};

use crate::{eased, tokens, word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingBarTone {
    #[default]
    Primary,
    Muted,
    /// The color of the words around it, for a line inside a row with a tone of its own.
    Current,
}

/// The line, as wide as its container.
#[derive(IntoElement)]
pub struct LoadingBar {
    id: ElementId,
    share: Option<f32>,
    label: Option<SharedString>,
    tone: LoadingBarTone,
    /// Without its track, and this high.
    bare: Option<Pixels>,
}

impl LoadingBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            share: None,
            label: None,
            tone: LoadingBarTone::Primary,
            bare: None,
        }
    }

    /// The progress, from 0 to 1.
    pub fn value(mut self, share: f32) -> Self {
        self.share = Some(if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 });
        self
    }

    /// What the user waits for, for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The line without its track, on the edge of a page or of content.
    pub(super) fn bare(mut self, height: Pixels) -> Self {
        self.bare = Some(height);
        self
    }

    pub fn tone(mut self, tone: LoadingBarTone) -> Self {
        self.tone = tone;
        self
    }
}

/// How wide what slides is, and where it starts and ends, in parts of the bar.
const SLIDING: f32 = 0.4;
const FROM: f32 = -0.1 * SLIDING;
const TO: f32 = 2.6 * SLIDING;

impl RenderOnce for LoadingBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (track, ink): (Hsla, Hsla) = match self.tone {
            LoadingBarTone::Primary => (t.color_at("primary", 0.15), t.color("primary")),
            LoadingBarTone::Muted => (t.color("muted"), t.color("muted-foreground")),
            LoadingBarTone::Current => {
                let ink = window.text_style().color;
                (ink.opacity(0.15), ink)
            }
        };
        let label = self.label.unwrap_or_else(|| word(cx, "loading.label"));
        let fill = div().absolute().top_0().bottom_0().rounded_full().bg(ink);
        let bar = div()
            .id(self.id.clone())
            .role(Role::ProgressIndicator)
            .aria_label(label)
            .relative()
            .flex_none()
            .w_full()
            .h(self.bare.unwrap_or(px(2.0)))
            .overflow_hidden()
            .when(self.bare.is_none(), |bar| bar.bg(track));
        match self.share {
            Some(share) => {
                let shown = eased((self.id, "share"), share, window, cx);
                let percent = f64::from((share * 100.0).round());
                bar.aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
                    .aria_numeric_value(percent)
                    .child(fill.left_0().w(relative(shown)))
            }
            None => {
                let sliding = Animation::new(Duration::from_millis(1400))
                    .repeat_synced()
                    .with_max_fps(crate::parts::MOTION_FPS)
                    .with_easing(gpui::ease_in_out);
                bar.child(
                    fill.w(relative(SLIDING))
                        .with_animation((self.id, "slide"), sliding, |fill, share| {
                            fill.left(relative(FROM + (TO - FROM) * share))
                        }),
                )
            }
        }
    }
}

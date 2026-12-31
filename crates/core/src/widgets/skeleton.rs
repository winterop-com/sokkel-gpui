//! Skeleton (sokkel-ui's primitive `skeleton`): the shape of a text or a picture that is not here yet.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{Animation, AnimationExt as _, App, DefiniteLength, ElementId, Pixels, Window, div, prelude::*};

use crate::tokens;

/// One bar or block that fades in and out. It does not move with reduced motion. For the rows of a list, use
/// [`crate::ListSkeleton`]. A table draws its own rows while it loads.
#[derive(IntoElement)]
pub struct Skeleton {
    id: ElementId,
    width: Option<DefiniteLength>,
    height: Option<Pixels>,
    radius: Option<Pixels>,
}

impl Skeleton {
    /// A bar of one line of text, as wide as its container.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            width: None,
            height: None,
            radius: None,
        }
    }

    /// A circle, for a picture of a person or an icon.
    pub fn circle(id: impl Into<ElementId>, side: impl Into<Pixels>) -> Self {
        let side = side.into();
        Self::new(id).width(side).height(side).radius(side / 2.0)
    }

    /// The width, as a length or as `relative(0.8)` of the container.
    pub fn width(mut self, width: impl Into<DefiniteLength>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// The corner of the shape that comes, such as that of a chip.
    pub fn radius(mut self, radius: impl Into<Pixels>) -> Self {
        self.radius = Some(radius.into());
        self
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let bar = div()
            .h(self.height.unwrap_or(t.px(16.0)))
            .map(|bar| match self.width {
                Some(DefiniteLength::Absolute(width)) => bar.flex_none().w(width),
                Some(width) => bar.min_w_0().w(width),
                None => bar.min_w_0().w_full(),
            })
            .rounded(self.radius.unwrap_or(t.length("radius-md")))
            .bg(t.color("muted"));
        bar.with_animation(self.id, pulse(), |bar, at| bar.opacity(strength(at)))
    }
}

/// The fade of a shape that waits. All of them use the same clock.
pub(super) fn pulse() -> Animation {
    Animation::new(Duration::from_secs(2))
        .repeat_synced()
        .with_max_fps(crate::parts::PULSE_FPS)
}

/// How strong the shape is at a share of the fade: full at both ends, and half in the middle.
pub(super) fn strength(at: f32) -> f32 {
    0.75 + 0.25 * (at * TAU).cos()
}

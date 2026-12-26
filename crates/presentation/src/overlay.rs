//! The parts that the titles on top of a picture share: their sizes, and the picture from which
//! they take their size.

use gpui::{App, Hsla, Pixels};
use sokkel_gpui::{TextRole, Tokens, VideoOverlayTone};

use crate::SlideView;
use crate::stage::SLIDE_WIDTH;

/// The size of a title on top of a picture. Each size uses larger type when the picture grows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoOverlaySize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// The widths where the titles step up, a container's `@md` to `@7xl`.
pub(crate) const MD: f32 = 448.0;
pub(crate) const LG: f32 = 512.0;
pub(crate) const XL: f32 = 576.0;
pub(crate) const XL3: f32 = 768.0;
pub(crate) const XL4: f32 = 896.0;
pub(crate) const XL6: f32 = 1152.0;
pub(crate) const XL7: f32 = 1280.0;

/// The value of the last step that `width` has reached.
pub(crate) fn stepped<T: Copy>(width: f32, first: T, steps: &[(f32, T)]) -> T {
    let reached = steps.iter().rev().find(|(from, _)| width >= *from);
    reached.map_or(first, |(_, value)| *value)
}

/// The picture a title lies on: its width in its own pixels, how large those are drawn, and what is
/// held at its foot. On a slide it is the slide's canvas, elsewhere the box around it.
pub(crate) struct Under {
    pub width: f32,
    pub scale: f32,
    pub held: f32,
}

impl Under {
    pub fn of(room: Pixels, cx: &App) -> Self {
        match sokkel_gpui::innermost::<SlideView>(cx) {
            Some(view) => Self {
                width: SLIDE_WIDTH,
                scale: view.scale,
                held: view.held,
            },
            None => Self {
                width: room.into(),
                scale: 1.0,
                held: 0.0,
            },
        }
    }

    pub fn px(&self, length: f32) -> Pixels {
        gpui::px(length * self.scale)
    }

    /// How far in from the picture's edges a title stands.
    pub fn inset(&self) -> f32 {
        stepped(self.width, 8.0, &[(LG, 12.0), (XL4, 24.0)])
    }

    /// The most a title is wide: `share` of a picture that is no longer small.
    pub fn most(&self, share: f32) -> f32 {
        let whole = self.width - 2.0 * self.inset();
        if self.width >= LG {
            whole.min(self.width * share)
        } else {
            whole
        }
    }
}

/// A title's ground, its tone's ink and its tone's mark.
pub(crate) fn toned(
    t: &Tokens,
    part: &str,
    tone: VideoOverlayTone,
) -> (sokkel_gpui::Paint, Option<Hsla>, Option<Hsla>) {
    let paint = t.paint(&format!("{part}.{}.rest.container", tone.key()));
    (paint, paint.ink, paint.mark)
}

/// The roles a title's text steps through as the picture grows.
pub(crate) type Steps = &'static [(f32, TextRole)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_steps_with_the_picture() {
        let under = |width: f32| Under {
            width,
            scale: 1.0,
            held: 0.0,
        };
        assert_eq!([400.0, 512.0, 900.0].map(|w| under(w).inset()), [8.0, 12.0, 24.0]);
        assert_eq!(under(400.0).most(0.75), 384.0);
        assert_eq!(under(1000.0).most(0.75), 750.0);
        assert_eq!(under(512.0).most(1.0), 488.0);
    }
}

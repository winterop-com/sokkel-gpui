//! What comes and goes on a slide, eased.

use std::time::Instant;

use gpui::{App, ElementId, Hsla, Rgba, Window};
use sokkel_gpui::tokens;

struct Glide {
    from: f32,
    to: f32,
    since: Instant,
}

impl Glide {
    /// Its end itself once `whole` seconds have gone: the sum may round beside it, and what is drawn
    /// until it is there would be drawn for good.
    fn at(&self, now: Instant, whole: f32) -> f32 {
        let share = now.saturating_duration_since(self.since).as_secs_f32() / whole.max(f32::EPSILON);
        if share >= 1.0 {
            return self.to;
        }
        self.from + (self.to - self.from) * (1.0 - (1.0 - share).powi(3))
    }
}

/// `to`, eased there from where it stood when it last changed, by the clock the app's timers go by;
/// at once where motion is reduced.
pub(crate) fn eased(id: impl Into<ElementId>, to: f32, window: &mut Window, cx: &mut App) -> f32 {
    let now = cx.background_executor().now();
    let glide = window.use_keyed_state(id, cx, |_, _| Glide {
        from: to,
        to,
        since: now,
    });
    if cx.reduce_motion() {
        glide.update(cx, |glide, _| (glide.from, glide.to) = (to, to));
        return to;
    }
    let whole = tokens(window, cx).duration("motion-base").as_secs_f32();
    let at = glide.update(cx, |glide, _| {
        let at = glide.at(now, whole);
        if glide.to != to {
            *glide = Glide {
                from: at,
                to,
                since: now,
            };
        }
        at
    });
    if at != to {
        window.request_animation_frame();
    }
    at
}

/// A color part of the way from one to another.
pub(crate) fn mixed(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_glide_ends_at_its_very_end() {
        // from + (to - from) is not to for these
        let since = Instant::now();
        let shares = (1..=40).flat_map(|n| (0..40).map(move |k| (k as f32 / 40.0, n as f32 / 40.0)));
        for (from, to) in shares {
            let glide = Glide { from, to, since };
            assert_eq!(glide.at(since + Duration::from_millis(200), 0.2), to);
            assert_eq!(glide.at(since, 0.2), from);
        }
    }
}

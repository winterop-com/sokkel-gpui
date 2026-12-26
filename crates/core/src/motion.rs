//! Values that change smoothly.

use std::time::Instant;

use gpui::{App, ElementId, Window};

use crate::tokens;

/// The most of a glide one frame may take: where a frame is slow to draw, what moves is still seen moving.
const STEP: f32 = 1.0 / 6.0;

struct Glide {
    from: f32,
    to: f32,
    /// How much of its time has gone, 0 to 1.
    gone: f32,
    last: Instant,
}

impl Glide {
    /// Takes it on to `now`, `whole` seconds being all of it, and says where it is.
    fn on(&mut self, now: Instant, whole: f32) -> f32 {
        let step = now.saturating_duration_since(self.last).as_secs_f32() / whole.max(f32::EPSILON);
        self.gone += step.min(STEP);
        self.last = now;
        self.at()
    }

    /// Its end itself once its time has gone: the sum may round beside it, and what is drawn
    /// until it is there would be drawn for good.
    fn at(&self) -> f32 {
        if self.gone >= 1.0 - 1e-4 {
            return self.to;
        }
        self.from + (self.to - self.from) * (1.0 - (1.0 - self.gone).powi(3))
    }
}

/// Changes a value smoothly to `to`, from its position at the last change. It uses the clock of the
/// app's timers and a minimum of six frames. With reduced motion, the value changes immediately.
pub fn eased(id: impl Into<ElementId>, to: f32, window: &mut Window, cx: &mut App) -> f32 {
    let now = cx.background_executor().now();
    let glide = window.use_keyed_state(id, cx, |_, _| Glide {
        from: to,
        to,
        gone: 1.0,
        last: now,
    });
    if cx.reduce_motion() {
        glide.update(cx, |glide, _| (glide.from, glide.to, glide.gone) = (to, to, 1.0));
        return to;
    }
    let whole = tokens(window, cx).duration("motion-base").as_secs_f32();
    let at = glide.update(cx, |glide, _| {
        let at = glide.on(now, whole);
        if glide.to != to {
            *glide = Glide {
                from: at,
                to,
                gone: 0.0,
                last: now,
            };
        }
        at
    });
    if at != to {
        window.request_animation_frame();
    }
    at
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn glide(from: f32, to: f32) -> Glide {
        Glide {
            from,
            to,
            gone: 0.0,
            last: Instant::now(),
        }
    }

    #[test]
    fn a_glide_ends_at_its_very_end() {
        // from + (to - from) is not to for these
        let shares = (1..=40).flat_map(|n| (0..40).map(move |k| (k as f32 / 40.0, n as f32 / 40.0)));
        for (from, to) in shares {
            let mut glide = glide(from, to);
            let since = glide.last;
            assert_eq!(glide.on(since, 0.2), from);
            for frame in 1..=20 {
                glide.on(since + Duration::from_millis(frame * 10), 0.2);
            }
            assert_eq!(glide.at(), to);
        }
    }

    #[test]
    fn slow_frames_still_show_it_move() {
        let mut glide = glide(0.0, 1.0);
        let since = glide.last;
        let seen: Vec<f32> = (1..=6).map(|n| glide.on(since + Duration::from_secs(n), 0.2)).collect();
        assert!(seen.windows(2).all(|two| two[0] < two[1]), "{seen:?}");
        assert!(seen[4] < 1.0 && seen[5] == 1.0, "{seen:?}");
    }
}

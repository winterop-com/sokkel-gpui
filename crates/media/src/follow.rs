//! Keeps the current line in the middle of its scroll area, but never while the user scrolls.

use std::time::{Duration, Instant};

use gpui::{App, Entity, Pixels, ScrollHandle, canvas, point, prelude::*, px};

/// How long following waits after the reader last scrolled.
const PAUSE: Duration = Duration::from_secs(4);

/// Where the scroller is on its way to.
#[derive(Default)]
pub(crate) struct Following {
    /// Drawn once before, so the next move glides.
    settled: bool,
    glide: Option<Glide>,
    /// The reader scrolled then.
    scrolled: Option<Instant>,
}

struct Glide {
    from: Pixels,
    to: Pixels,
    since: Instant,
}

impl Following {
    /// The reader scrolls: following waits.
    pub fn pause(state: &Entity<Self>, cx: &mut App) {
        let now = cx.background_executor().now();
        state.update(cx, |state, _| state.scrolled = Some(now));
    }

    /// Follows again at once, as after a press on a line.
    pub fn resume(state: &Entity<Self>, cx: &mut App) {
        state.update(cx, |state, _| state.scrolled = None);
    }

    fn waits(&self, now: Instant) -> bool {
        self.scrolled.is_some_and(|at| now - at < PAUSE)
    }
}

/// Keeps the child numbered `line` in the middle of its scroller.
pub(crate) fn follower(
    state: Entity<Following>,
    scroll: ScrollHandle,
    line: usize,
    glide: Duration,
) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let Some(at) = scroll.bounds_for_item(line) else { return };
            let room = scroll.bounds();
            let to = (room.center().y - at.center().y).clamp(-scroll.max_offset().y, px(0.0));
            let here = scroll.offset().y;
            let now = cx.background_executor().now();
            let still = cx.reduce_motion() || glide.is_zero();
            let moved = state.update(cx, |state, _| {
                if state.waits(now) {
                    state.glide = None;
                    return None;
                }
                if !std::mem::replace(&mut state.settled, true) || still {
                    return Some(to);
                }
                if (to - here).abs() < px(1.0) {
                    state.glide = None;
                    return None;
                }
                let glides = state.glide.as_ref().is_some_and(|glide| glide.to == to);
                if !glides {
                    state.glide = Some(Glide {
                        from: here,
                        to,
                        since: now,
                    });
                }
                let way = state.glide.as_ref()?;
                let share = ((now - way.since).as_secs_f32() / glide.as_secs_f32()).min(1.0);
                Some(way.from + (way.to - way.from) * (1.0 - (1.0 - share).powi(3)))
            });
            if let Some(y) = moved.filter(|y| *y != here) {
                scroll.set_offset(point(px(0.0), y));
                window.request_animation_frame();
            } else if state.read(cx).glide.is_some() {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

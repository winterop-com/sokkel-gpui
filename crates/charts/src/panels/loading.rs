//! Content that loads again (sokkel-ui's `LoadingOverlay`). After a short wait, it becomes dim in
//! its place below a bar that moves.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, App, Div, ElementId, Role, Task, Window, div, prelude::*, px, relative};
use sokkel_gpui::{Tokens, col, word};

/// A wait shorter than this is not shown.
const LONG: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Wait {
    waiting: bool,
    long: bool,
    _timer: Option<Task<()>>,
}

/// Whether the wait named `id` has lasted long enough to be shown.
fn long_wait(id: ElementId, waiting: bool, window: &mut Window, cx: &mut App) -> bool {
    let wait = window.use_keyed_state((id, "wait"), cx, |_, _| Wait::default());
    if wait.read(cx).waiting != waiting {
        wait.update(cx, |wait, cx| {
            wait.waiting = waiting;
            wait.long = false;
            wait._timer = waiting.then(|| {
                cx.spawn(async move |wait, cx| {
                    cx.background_executor().timer(LONG).await;
                    wait.update(cx, |wait, cx| {
                        wait.long = true;
                        cx.notify();
                    })
                    .ok();
                })
            });
        });
    }
    wait.read(cx).long
}

/// `body`, at half strength under the bar and taking no presses while a long wait lasts.
pub(crate) fn loading_over(
    id: ElementId,
    loading: bool,
    body: impl IntoElement,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let long = long_wait(id.clone(), loading, window, cx);
    let slide = Animation::new(Duration::from_millis(1400))
        .repeat_synced()
        .with_max_fps(sokkel_gpui::parts::MOTION_FPS)
        .with_easing(gpui::ease_in_out);
    let segment = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(relative(0.4))
        .rounded(px(1.0))
        .bg(t.color("primary"));
    // held still where motion is reduced, it stands in the middle
    let slider = if cx.reduce_motion() {
        segment.left(relative(0.3)).into_any_element()
    } else {
        segment
            .with_animation((id.clone(), "slide"), slide, |el, share| {
                el.left(relative(share * 1.4 - 0.4))
            })
            .into_any_element()
    };
    col()
        .relative()
        .child(col().flex_1().when(long, |el| el.opacity(0.5)).child(body))
        .when(long, |el| {
            el.child(
                div().absolute().inset_0().occlude().child(
                    div()
                        .id((id.clone(), "bar"))
                        .role(Role::ProgressIndicator)
                        .aria_label(word(cx, "loading.label"))
                        .relative()
                        .h(px(2.0))
                        .w_full()
                        .overflow_hidden()
                        .bg(t.color_at("primary", 0.15))
                        .child(slider),
                ),
            )
        })
}

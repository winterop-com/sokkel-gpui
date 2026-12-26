//! A sideways drag that changes a number, after sokkel-ui's `useScrub`. The label of a number field, the label of a
//! property row and the axis tags of a vector field are such handles.

use std::rc::Rc;

use gpui::{
    App, CursorStyle, ElementId, FocusHandle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Window, prelude::*, px,
};

use crate::widgets::values::decimals;

/// How far a press must travel before it counts as a scrub, so a click on the handle stays a click.
const SLOP: Pixels = px(3.0);

/// How a drag changes a number: a `step` for each pixel, the grid for the value, and the limits `min` and `max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrubRange {
    pub step: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl ScrubRange {
    pub fn new(step: f64) -> Self {
        Self {
            step,
            min: None,
            max: None,
        }
    }

    fn clamp(&self, value: f64) -> f64 {
        let value = self.min.map_or(value, |m| value.max(m));
        self.max.map_or(value, |m| value.min(m))
    }
}

/// Where a scrub stands after a drag of `pixels`: one step a pixel, a tenth of a step with `fine`,
/// kept within the bounds, as the web's `scrubBy`. Not on the step grid yet; [`scrubbed`] puts it
/// there.
fn scrub_by(at: f64, pixels: f64, range: ScrubRange, fine: bool) -> f64 {
    let unit = if fine { range.step / 10.0 } else { range.step };
    range.clamp(at + pixels * unit)
}

/// The value a scrub at `at` gives, as the web's `scrubbed`: on the grid of steps from `min` (or
/// 0), of a tenth of `step` with `fine`, written with no more decimals than the step has, and kept
/// within the bounds; at a bound it is the bound, so a drag to the end reaches it.
fn scrubbed(at: f64, range: ScrubRange, fine: bool) -> f64 {
    if let Some(max) = range.max.filter(|max| at >= *max) {
        return max;
    }
    if let Some(min) = range.min.filter(|min| at <= *min) {
        return min;
    }
    let unit = if fine { range.step / 10.0 } else { range.step };
    let origin = range.min.unwrap_or(0.0);
    let places = (decimals(range.step) + usize::from(fine)).max(decimals(origin));
    let on_grid = origin + ((at - origin) / unit).round() * unit;
    let scale = 10f64.powi(places as i32);
    range.clamp((on_grid * scale).round() / scale)
}

#[derive(Clone, Copy)]
struct Drag {
    x: Pixels,
    at: f64,
    last: f64,
    held: bool,
    moved: bool,
}

/// A number, and how a drag changes it. [`Scrub::on`] adds it to a label or a tag.
#[derive(Clone)]
pub struct Scrub {
    value: Option<f64>,
    range: ScrubRange,
    change: Rc<dyn Fn(f64, &mut Window, &mut App)>,
}

impl Scrub {
    pub fn new(value: Option<f64>, range: ScrubRange, change: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        Self {
            value,
            range,
            change: Rc::new(change),
        }
    }

    /// Makes `handle` the place to drag, with a sideways arrow as its pointer. Each pixel is one step, or a tenth of a
    /// step with Shift. A press without a move puts the focus on `focus`.
    pub fn on<E: StatefulInteractiveElement + ParentElement + Styled>(
        self,
        id: impl Into<ElementId>,
        handle: E,
        focus: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) -> E {
        let drag = window.use_keyed_state(ElementId::from((id.into(), "scrub")), cx, |_, _| None::<Drag>);
        let (down, click) = (drag.clone(), drag.clone());
        let Self { value, range, change } = self;
        handle
            .cursor_ew_resize()
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                let at = range.clamp(value.unwrap_or(0.0));
                down.update(cx, |drag, _| {
                    *drag = Some(Drag {
                        x: event.position.x,
                        at,
                        last: at,
                        held: true,
                        moved: false,
                    });
                });
            })
            .on_click(move |_, window, cx| {
                let moved = click.read(cx).is_some_and(|drag| drag.moved);
                if let Some(focus) = focus.as_ref().filter(|_| !moved) {
                    window.focus(focus, cx);
                }
            })
            .child(
                // the window's own events, so a drag goes on past the handle's edge
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, cx| {
                        if drag.read(cx).is_some_and(|drag| drag.held && drag.moved) {
                            window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                        }
                        let moving = drag.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            let Some(mut at) = moving.read(cx).filter(|drag| drag.held && phase.bubble()) else {
                                return;
                            };
                            let pixels = event.position.x - at.x;
                            if !at.moved && pixels.abs() < SLOP {
                                return;
                            }
                            let fine = event.modifiers.shift;
                            at.moved = true;
                            at.x = event.position.x;
                            at.at = scrub_by(at.at, f64::from(f32::from(pixels)), range, fine);
                            let next = scrubbed(at.at, range, fine);
                            let told = next != at.last;
                            at.last = next;
                            moving.update(cx, |drag, cx| {
                                *drag = Some(at);
                                cx.notify();
                            });
                            if told {
                                change(next, window, cx);
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase.capture() && drag.read(cx).is_some_and(|drag| drag.held) {
                                drag.update(cx, |drag, cx| {
                                    if let Some(drag) = drag {
                                        drag.held = false;
                                    }
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ScrubRange, scrub_by, scrubbed};

    #[test]
    fn a_scrub_lands_on_the_step_grid_within_the_bounds() {
        let range = ScrubRange {
            step: 0.1,
            min: Some(0.0),
            max: Some(1.0),
        };
        assert_eq!(scrubbed(scrub_by(0.5, 3.0, range, false), range, false), 0.8);
        assert_eq!(scrubbed(scrub_by(0.5, 3.0, range, true), range, true), 0.53);
        assert_eq!(scrubbed(scrub_by(0.5, 40.0, range, false), range, false), 1.0);
        assert_eq!(scrubbed(scrub_by(0.5, -40.0, range, false), range, false), 0.0);
        let free = ScrubRange::new(1.0);
        assert_eq!(scrubbed(scrub_by(2.0, -5.0, free, false), free, false), -3.0);
        assert_eq!(scrubbed(12.4, free, false), 12.0);
    }
}

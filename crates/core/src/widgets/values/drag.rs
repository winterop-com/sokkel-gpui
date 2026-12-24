//! A press followed wherever the pointer goes, for a slider's track, a color's plane and strips.

use std::rc::Rc;

use gpui::{
    App, Bounds, Canvas, ElementId, HitboxBehavior, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Window, canvas, prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    Start,
    Move,
    End,
}

/// Where a drag stands.
#[derive(Clone, Copy, Debug)]
pub struct DragAt {
    pub phase: DragPhase,
    pub position: Point<Pixels>,
    /// The area's own box.
    pub bounds: Bounds<Pixels>,
    pub modifiers: Modifiers,
}

impl DragAt {
    /// How far across and down the area the pointer is, 0 to 1 and never past its edges.
    pub fn share(&self) -> (f32, f32) {
        let part = |at: Pixels, start: Pixels, length: Pixels| {
            if length <= Pixels::ZERO {
                0.0
            } else {
                ((at - start) / length).clamp(0.0, 1.0)
            }
        };
        (
            part(self.position.x, self.bounds.left(), self.bounds.size.width),
            part(self.position.y, self.bounds.top(), self.bounds.size.height),
        )
    }
}

type Heard = Rc<dyn Fn(&DragAt, &mut Window, &mut App)>;

/// Lies over the `relative()` box it is put in and tells `heard` of each press in it, every move
/// until the release, also outside the box, and the release.
pub fn drag_area(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
    heard: impl Fn(&DragAt, &mut Window, &mut App) + 'static,
) -> Canvas<gpui::Hitbox> {
    let held = window.use_keyed_state(id, cx, |_, _| false);
    let heard: Heard = Rc::new(heard);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let at = move |phase, position, modifiers| DragAt {
                phase,
                position,
                bounds,
                modifiers,
            };
            let (down, hears) = (held.clone(), heard.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                    down.update(cx, |held, _| *held = true);
                    window.capture_pointer(hitbox.id);
                    hears(&at(DragPhase::Start, event.position, event.modifiers), window, cx);
                }
            });
            let (moving, hears) = (held.clone(), heard.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() && *moving.read(cx) {
                    hears(&at(DragPhase::Move, event.position, event.modifiers), window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.capture() && *held.read(cx) {
                    held.update(cx, |held, _| *held = false);
                    heard(&at(DragPhase::End, event.position, event.modifiers), window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn a_drag_past_the_edge_stays_at_it() {
        let at = |x: f32, y: f32| DragAt {
            phase: DragPhase::Move,
            position: point(px(x), px(y)),
            bounds: Bounds::new(point(px(10.0), px(10.0)), size(px(100.0), px(50.0))),
            modifiers: Modifiers::default(),
        };
        assert_eq!(at(60.0, 35.0).share(), (0.5, 0.5));
        assert_eq!(at(-40.0, 900.0).share(), (0.0, 1.0));
    }
}

//! The layer below the boxes of a canvas: its dots and edges, and the element that gets the pointer
//! events of the full canvas.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Entity, Hitbox, HitboxBehavior, Hsla, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, ScrollEvent, SharedString, Window, canvas,
    fill, point, prelude::*, px,
};
use sokkel_gpui::PopoverHandle;

use crate::canvas::{GraphFrame, GraphOptions};
use crate::controls::{CanvasState, Grip, Press};
use crate::edge::Stroke;
use crate::editing::GraphEvent;
use crate::view::{GraphView, held_wheel_factor, wheel_factor};

/// The stage's dots: the gap between them, and their size.
const DOT_GAP: f32 = 18.0;
const DOT_SIZE: f32 = 1.0;
/// How long one notch of a filled canvas's wheel holds before the next zooms, so a trackpad's
/// stream is one step.
const NOTCH: Duration = Duration::from_millis(160);
/// How far a press moves before it is a drag.
const SLACK: f32 = 3.0;

pub(crate) struct Ground {
    pub state: Entity<CanvasState>,
    pub view: GraphView,
    pub strokes: Vec<Stroke>,
    /// How far flowing dashes have moved, from 0 to 1.
    pub flow: f32,
    pub dots: Option<Hsla>,
    pub options: GraphOptions,
    pub menu: PopoverHandle,
    pub chosen: Rc<[SharedString]>,
    /// A press on a node drags it, rather than the view.
    pub drags: bool,
    /// Whether the node under the pointer is drawn otherwise.
    pub lights: bool,
}

/// Several can be chosen: a press with one of these held adds a node or takes it out.
pub(crate) fn adds(held: &Modifiers) -> bool {
    held.shift || held.platform || held.control
}

impl GraphOptions {
    /// Whether a node can be chosen, and so is a button.
    pub(crate) fn selects(&self) -> bool {
        self.select.is_some() || self.select_several.is_some()
    }

    /// A node was chosen, or with `None` the ground; `add` turns the node in what is chosen already.
    pub(crate) fn choose(
        &self,
        code: Option<&SharedString>,
        add: bool,
        chosen: &[SharedString],
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(several) = &self.select_several {
            let codes = match code {
                Some(code) if add && chosen.contains(code) => chosen.iter().filter(|c| *c != code).cloned().collect(),
                Some(code) if add => chosen.iter().chain([code]).cloned().collect(),
                _ => Vec::from_iter(code.cloned()),
            };
            several(&codes, window, cx);
        }
        if let Some(select) = &self.select {
            select(&code.cloned(), window, cx);
        }
    }
}

impl Ground {
    pub(crate) fn paint(self) -> impl IntoElement {
        let placed = self.state.clone();
        canvas(
            move |bounds, window, cx| {
                placed.update(cx, |state, _| state.origin = bounds.origin);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, cx| {
                let cursor = match &self.state.read(cx).press {
                    Some(Press {
                        grip: Grip::Port { .. },
                        ..
                    }) => CursorStyle::Crosshair,
                    Some(Press { grip: Grip::Band, .. }) => CursorStyle::Crosshair,
                    Some(_) => CursorStyle::ClosedHand,
                    None => CursorStyle::OpenHand,
                };
                window.set_cursor_style(cursor, &hitbox);
                if let Some(color) = self.dots {
                    dots(bounds, &self.view, color, window);
                }
                let at = bounds.origin + self.view.at.map(px);
                for stroke in &self.strokes {
                    stroke.paint(bounds, at, self.view.zoom, self.flow, window);
                }
                self.listen(hitbox, window);
            },
        )
        .absolute()
        .inset_0()
    }

    fn listen(self, hitbox: Hitbox, window: &mut Window) {
        let this = Rc::new(self);
        let (here, over) = (this.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase: DispatchPhase, window, cx| {
            if !phase.bubble() || !over.is_hovered(window) {
                return;
            }
            match event.button {
                MouseButton::Left => here.press(event, cx),
                MouseButton::Right => here.open_menu(event.position, window, cx),
                _ => {}
            }
        });

        let (here, over) = (this.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase: DispatchPhase, window, cx| {
            if !phase.bubble() {
                return;
            }
            if here.state.read(cx).press.is_some() {
                here.drag(event, cx);
            } else if here.lights || here.options.editing.is_some() {
                let over = over.is_hovered(window);
                here.state.update(cx, |state, cx| {
                    if state.point_at(event.position, over) {
                        cx.notify();
                    }
                });
            }
        });

        let (here, over) = (this.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseUpEvent, phase: DispatchPhase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left {
                here.let_go(event, over.is_hovered(window), window, cx);
            }
        });

        let (here, over) = (this.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &ScrollEvent, phase: DispatchPhase, window, cx| {
            let held = event.modifiers.control || event.modifiers.platform;
            let frame = here.options.frame;
            if !phase.bubble() || !over.should_handle_scroll(window) || (frame == GraphFrame::Fitted && !held) {
                return;
            }
            cx.stop_propagation();
            let turned = f32::from(event.delta.pixel_delta(px(16.0)).y);
            if turned == 0.0 {
                return;
            }
            let now = cx.background_executor().now();
            here.state.update(cx, |state, cx| {
                let about = state.on_canvas(event.position);
                let view = match frame {
                    _ if held => state.view.zoomed(held_wheel_factor(turned), about),
                    GraphFrame::Filled => {
                        if state.wheeled.is_some_and(|last| now.duration_since(last) < NOTCH) {
                            return;
                        }
                        state.wheeled = Some(now);
                        state.view.stepped(turned > 0.0, about)
                    }
                    _ => state.view.zoomed(wheel_factor(turned), about),
                };
                state.go(view);
                cx.notify();
            });
        });
        let here = this;
        window.on_mouse_event(move |event: &PinchEvent, phase: DispatchPhase, window, cx| {
            if phase.bubble() && hitbox.should_handle_scroll(window) {
                cx.stop_propagation();
                here.state.update(cx, |state, cx| {
                    let about = state.on_canvas(event.position);
                    state.go(state.view.zoomed((1.0 + event.delta).max(0.1), about));
                    cx.notify();
                });
            }
        });
    }

    fn press(&self, event: &MouseDownEvent, cx: &mut App) {
        let several = self.options.select_several.is_some();
        self.state.update(cx, |state, cx| {
            let port = self.options.editing.is_some().then(|| state.port_at(event.position));
            let node = state.node_at(event.position).cloned();
            let grip = match (port.flatten(), node) {
                (Some((node, outward)), _) => Grip::Port { node, outward },
                (None, Some(node)) if self.drags => {
                    // one of several chosen takes the others along
                    let with = |code: &SharedString| {
                        *code == node || (self.chosen.contains(&node) && self.chosen.contains(code))
                    };
                    let taken = state.nodes.iter().filter(|(code, _)| with(code));
                    Grip::Nodes(taken.map(|(code, at)| (code.clone(), at.origin)).collect())
                }
                (None, None) if several && event.modifiers.shift => Grip::Band,
                _ => Grip::Ground,
            };
            state.dragged = false;
            state.linking = None;
            state.last = Some(grip.clone());
            state.pointer = event.position;
            state.press = Some(Press {
                at: event.position,
                view: state.view,
                grip,
            });
            cx.notify();
        });
    }

    fn drag(&self, event: &MouseMoveEvent, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            let Some(press) = state.press.clone() else { return };
            if event.pressed_button != Some(MouseButton::Left) {
                state.press = None;
                return cx.notify();
            }
            state.pointer = event.position;
            let far = (event.position - press.at).map(f32::from);
            state.dragged |= far.x.hypot(far.y) > SLACK;
            if state.dragged {
                // a graph being changed under the pointer keeps still, so it is not fitted either
                let view = match press.grip {
                    Grip::Ground => GraphView {
                        at: press.view.at + far,
                        ..press.view
                    },
                    _ => state.view,
                };
                state.go(view);
                cx.notify();
            }
        });
    }

    fn let_go(&self, event: &MouseUpEvent, over: bool, window: &mut Window, cx: &mut App) {
        let state = self.state.read(cx);
        let Some(press) = state.press.clone() else { return };
        let (dragged, carried, banded) = (state.dragged, state.carried(), state.banded());
        self.state.update(cx, |state, cx| {
            state.press = None;
            cx.notify();
        });
        let editing = self.options.editing.as_ref();
        match press.grip {
            Grip::Nodes(_) if dragged => {
                if let Some(editing) = editing {
                    (editing.tell)(&GraphEvent::Move(carried), window, cx);
                }
            }
            Grip::Port { node, outward } if dragged => {
                let state = self.state.read(cx);
                let at = state.pointer_at(event.position);
                let Some(editing) = editing else { return };
                let asked = match state.node_near(event.position) {
                    Some(over) => editing.joined(&node, outward, over),
                    None if over && outward && editing.drop => Some(GraphEvent::Drop { source: node, at }),
                    None => None,
                };
                if let Some(asked) = asked {
                    (editing.tell)(&asked, window, cx);
                }
            }
            Grip::Band if dragged => {
                if let Some(several) = &self.options.select_several {
                    several(&banded, window, cx);
                }
            }
            Grip::Ground | Grip::Band if !dragged && over => self.press_ground(event, window, cx),
            _ => {}
        }
    }

    fn press_ground(&self, event: &MouseUpEvent, window: &mut Window, cx: &mut App) {
        if self.options.double_click && self.options.frame != GraphFrame::Fitted && event.click_count == 2 {
            self.state.update(cx, |state, cx| {
                let about = state.on_canvas(event.position);
                state.go(state.view.stepped(!event.modifiers.shift, about));
                cx.notify();
            });
        }
        let editable = self.options.editing.is_some();
        let ground = self.state.update(cx, |state, _| {
            // a node hears its own press
            if state.node_at(event.position).is_some() {
                return false;
            }
            state.edge = editable.then(|| state.edge_at(event.position)).flatten();
            state.edge.is_none()
        });
        if ground {
            self.options.choose(None, false, &self.chosen, window, cx);
        }
    }

    fn open_menu(&self, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let node = self.state.read(cx).node_at(position).cloned();
        if self
            .options
            .open_menu(&self.state, &self.menu, node.as_ref(), position, window, cx)
        {
            cx.stop_propagation();
        }
    }
}

impl GraphOptions {
    /// Opens a node's menu, or the ground's, at a point of the window; false where there is none.
    pub(crate) fn open_menu(
        &self,
        state: &Entity<CanvasState>,
        handle: &PopoverHandle,
        node: Option<&SharedString>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let at = state.read(cx).pointer_at(position).graph;
        let items = match node {
            Some(node) => self.node_menu.as_ref().map(|menu| menu(node, at, window, cx)),
            None => self.pane_menu.as_ref().map(|menu| menu(at, window, cx)),
        };
        let Some(items) = items.filter(|items| !items.is_empty()) else {
            return false;
        };
        state.update(cx, |state, _| state.menu = Some((position, items)));
        handle.show(window, cx);
        true
    }
}

/// The dots of a stage, which move and grow with the view; far out only some of them, so they
/// neither close up nor cost much.
fn dots(room: Bounds<Pixels>, view: &GraphView, color: Hsla, window: &mut Window) {
    let mut gap = DOT_GAP * view.zoom;
    while gap < DOT_GAP / 2.0 {
        gap *= 2.0;
    }
    let side = DOT_SIZE * view.zoom;
    let (width, height) = (f32::from(room.size.width), f32::from(room.size.height));
    let start = point(view.at.x.rem_euclid(gap), view.at.y.rem_euclid(gap));
    for row in 0..=(height / gap) as usize {
        for column in 0..=(width / gap) as usize {
            let at = point(start.x + column as f32 * gap, start.y + row as f32 * gap);
            if at.x > width || at.y > height {
                continue;
            }
            let corner = room.origin + point(px(at.x - side / 2.0), px(at.y - side / 2.0));
            let dot = Bounds::new(corner, gpui::size(px(side), px(side)));
            window.paint_quad(fill(dot, color).corner_radii(px(side / 2.0)));
        }
    }
}

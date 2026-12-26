//! `scene-canvas`: a 3D viewport of the app's objects on a ground grid.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};
use gpui::{
    AnyElement, App, ClickEvent, Context, Corners, CursorStyle, ElementId, Entity, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, RenderImage, Role, ScrollDelta,
    SharedString, WeakEntity, Window, canvas, div, prelude::*, px,
};
use sokkel_gpui::{
    Button, ControlSize, PaintExt, TextExt, TextRole, col, focus, probe, ring, spinner, spoken, tokens, within, word,
};

use crate::context::{SceneContext, Tell, Tells, tell};
use crate::gpu::{Gpu, Slot};
use crate::handles::{Drag, Handle, Handles, Mark, SceneSnap, TransformSpaceValue};
use crate::scene::{SceneObject, SceneTransform};
use crate::tools::SceneTool;
use crate::view::{Camera, Room, SceneCamera, SceneView, at, on_screen};
use crate::world::{Look, Meshes, World, picture};

/// How far a press may travel and still pick; past it the press turns the camera.
const CLICK_SLOP: f32 = 4.0;

/// How long the camera takes to turn to a view, in seconds.
const FLY_SECONDS: f32 = 0.32;

/// The state of the app's scene. The app loads the scene, so it gives the state.
#[derive(Clone, Default)]
pub enum SceneStatus {
    #[default]
    Ready,
    /// The current scene, below a spinner.
    Loading,
    /// The scene did not load. A message replaces it, with a button that asks the app to try again.
    Failed(Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>),
}

impl SceneStatus {
    pub fn failed(retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::Failed(Rc::new(retry))
    }
}

/// An object that a handle moved, rotated or scaled, and its new transform.
#[derive(Clone, Debug, PartialEq)]
pub struct Transformed {
    pub id: SharedString,
    pub to: SceneTransform,
}

/// Controls a canvas from outside, for the app's own buttons.
#[derive(Clone, Default)]
pub struct SceneHandle(Rc<RefCell<Option<WeakEntity<SceneState>>>>);

impl SceneHandle {
    /// Moves the camera so that the selected object, or the full scene, is in view. The F key does
    /// the same.
    pub fn frame(&self, cx: &mut App) {
        let state = self.0.borrow().clone();
        if let Some(state) = state.and_then(|state| state.upgrade()) {
            state.update(cx, |state, cx| {
                state.frame_asked = true;
                cx.notify();
            });
        }
    }
}

struct Fly {
    from: Camera,
    to: Camera,
    began: Instant,
}

struct Press {
    at: Vec2,
    last: Vec2,
    button: MouseButton,
    moved: bool,
}

/// What a canvas keeps between its frames.
pub(crate) struct SceneState {
    camera: Camera,
    pub selected: Option<SharedString>,
    pub tool: SceneTool,
    pub space: TransformSpaceValue,
    pub view: SceneView,
    /// The view the camera was last turned to.
    applied: SceneView,
    pub frame_asked: bool,
    fly: Option<Fly>,
    press: Option<Press>,
    /// A drag on a handle, the object it moves and where it has it now.
    drag: Option<(Drag, SharedString, SceneTransform)>,
    hot: Option<Handle>,
    /// The name of the object an arrow key picked.
    said: SharedString,
    /// When the last frame was drawn while playing.
    played: Option<Instant>,
    room: Room,
    meshes: Meshes,
    slot: Slot,
    /// The picture shown, and the key it was drawn under.
    shown: Option<(u64, Arc<RenderImage>)>,
}

impl SceneState {
    fn new(canvas: &SceneCanvas, cx: &mut Context<Self>) -> Self {
        cx.on_release(|state: &mut Self, cx| {
            if let Some((_, image)) = state.shown.take() {
                cx.drop_image(image, None);
            }
        })
        .detach();
        let camera = Camera::from(canvas.camera);
        let view = canvas.view.unwrap_or(canvas.default_view);
        Self {
            // a canvas that starts down an axis starts there, without the turn
            camera: match view {
                SceneView::Persp => camera,
                view => camera.looking(view),
            },
            selected: canvas.default_selected.clone(),
            tool: canvas.default_tool,
            space: canvas.default_space,
            view: canvas.default_view,
            applied: view,
            frame_asked: false,
            fly: None,
            press: None,
            drag: None,
            hot: None,
            said: SharedString::default(),
            played: None,
            room: Room::default(),
            meshes: Meshes::default(),
            slot: Slot::default(),
            shown: None,
        }
    }

    /// Moves the camera as far as its flight has come: whether it is still under way.
    fn fly(&mut self, now: Instant, still: bool) -> bool {
        let Some(fly) = &self.fly else {
            return false;
        };
        let share = if still {
            1.0
        } else {
            (now.duration_since(fly.began).as_secs_f32() / FLY_SECONDS).min(1.0)
        };
        self.camera = fly.from.lerp(&fly.to, 1.0 - (1.0 - share).powi(3));
        if share >= 1.0 {
            self.fly = None;
        }
        self.fly.is_some()
    }

    fn fly_to(&mut self, to: Camera, now: Instant) {
        self.fly = Some(Fly {
            from: self.camera,
            to,
            began: now,
        });
    }
}

/// A 3D viewport of the app's objects on a ground grid.
///
/// - A click selects an object, a drag turns the camera, and a drag with the right button pans. The
///   wheel or a pinch zooms.
/// - With the move, rotate or scale tool, the selected object has handles.
/// - With the focus, Q, W, E and R choose the tool, and F frames the selection. The arrow keys
///   select the objects one by one. Enter gives the selected object to the app, and Escape clears
///   the selection.
///
/// The children are on top of the viewport. They are [`crate::ViewportOverlay`]s, and their tools
/// follow the tool, space, view and camera of the canvas. The canvas draws its scene again only
/// when something in it has changed.
#[derive(IntoElement)]
pub struct SceneCanvas {
    id: ElementId,
    objects: Rc<[SceneObject]>,
    selected: Option<Option<SharedString>>,
    default_selected: Option<SharedString>,
    tool: Option<SceneTool>,
    default_tool: SceneTool,
    space: Option<TransformSpaceValue>,
    default_space: TransformSpaceValue,
    view: Option<SceneView>,
    default_view: SceneView,
    camera: SceneCamera,
    snap: bool,
    snap_steps: SceneSnap,
    playing: bool,
    grid: bool,
    status: SceneStatus,
    handle: Option<SceneHandle>,
    tells: Tells,
    moved: Tell<Transformed>,
    committed: Tell<Transformed>,
    inspect: Tell<SharedString>,
    frame: Tell<Duration>,
    children: Vec<AnyElement>,
}

impl SceneCanvas {
    pub fn new(id: impl Into<ElementId>, objects: impl Into<Rc<[SceneObject]>>) -> Self {
        Self {
            id: id.into(),
            objects: objects.into(),
            selected: None,
            default_selected: None,
            tool: None,
            default_tool: SceneTool::Move,
            space: None,
            default_space: TransformSpaceValue::World,
            view: None,
            default_view: SceneView::Persp,
            camera: SceneCamera::default(),
            snap: false,
            snap_steps: SceneSnap::default(),
            playing: false,
            grid: true,
            status: SceneStatus::Ready,
            handle: None,
            tells: Tells::default(),
            moved: None,
            committed: None,
            inspect: None,
            frame: None,
            children: Vec::new(),
        }
    }

    /// The id of the selected object, when the app controls it with [`Self::on_select`].
    pub fn selected(mut self, selected: impl Into<Option<SharedString>>) -> Self {
        self.selected = Some(selected.into());
        self
    }

    pub fn default_selected(mut self, selected: impl Into<SharedString>) -> Self {
        self.default_selected = Some(selected.into());
        self
    }

    /// The tool, when the app controls it with [`Self::on_tool`].
    pub fn tool(mut self, tool: SceneTool) -> Self {
        self.tool = Some(tool);
        self
    }

    pub fn default_tool(mut self, tool: SceneTool) -> Self {
        self.default_tool = tool;
        self
    }

    /// The axes of the handles, when the app controls them with [`Self::on_space`].
    pub fn space(mut self, space: TransformSpaceValue) -> Self {
        self.space = Some(space);
        self
    }

    pub fn default_space(mut self, space: TransformSpaceValue) -> Self {
        self.default_space = space;
        self
    }

    /// The view, when the app controls it with [`Self::on_view`]. The view of an axis turns the
    /// camera to that axis, at the same distance.
    pub fn view(mut self, view: SceneView) -> Self {
        self.view = Some(view);
        self
    }

    /// The view at the start, which is also the direction of the camera at the start.
    pub fn default_view(mut self, view: SceneView) -> Self {
        self.default_view = view;
        self
    }

    /// The camera at the start. The canvas reads it only one time.
    pub fn default_camera(mut self, camera: SceneCamera) -> Self {
        self.camera = camera;
        self
    }

    /// Makes the handles move in the snap steps.
    pub fn snap(mut self, snap: bool) -> Self {
        self.snap = snap;
        self
    }

    pub fn snap_steps(mut self, steps: SceneSnap) -> Self {
        self.snap_steps = steps;
        self
    }

    /// Draws every frame, and calls [`Self::on_frame`] with the time since the frame before.
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// Shows the ground grid with the X and Z axes. The default is on.
    pub fn grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    pub fn status(mut self, status: SceneStatus) -> Self {
        self.status = status;
        self
    }

    /// Lets `handle` control this canvas from outside.
    pub fn handle(mut self, handle: &SceneHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    pub fn on_select(mut self, told: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.tells.selected = Some(Rc::new(told));
        self
    }

    pub fn on_tool(mut self, told: impl Fn(&SceneTool, &mut Window, &mut App) + 'static) -> Self {
        self.tells.tool = Some(Rc::new(told));
        self
    }

    pub fn on_space(mut self, told: impl Fn(&TransformSpaceValue, &mut Window, &mut App) + 'static) -> Self {
        self.tells.space = Some(Rc::new(told));
        self
    }

    pub fn on_view(mut self, told: impl Fn(&SceneView, &mut Window, &mut App) + 'static) -> Self {
        self.tells.view = Some(Rc::new(told));
        self
    }

    /// Called with the transform of an object on every move of a handle.
    pub fn on_transform(mut self, told: impl Fn(&Transformed, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(told));
        self
    }

    /// Called one time at the end of a drag that changed the object.
    pub fn on_transform_commit(mut self, told: impl Fn(&Transformed, &mut Window, &mut App) + 'static) -> Self {
        self.committed = Some(Rc::new(told));
        self
    }

    /// Called with the selected object on Enter, for the inspector of the app.
    pub fn on_inspect(mut self, told: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.inspect = Some(Rc::new(told));
        self
    }

    pub fn on_frame(mut self, told: impl Fn(&Duration, &mut Window, &mut App) + 'static) -> Self {
        self.frame = Some(Rc::new(told));
        self
    }
}

impl ParentElement for SceneCanvas {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The canvas as it was drawn last, for what is pressed on it.
struct Live {
    context: SceneContext,
    objects: Rc<[SceneObject]>,
    snap: Option<SceneSnap>,
    moved: Tell<Transformed>,
    committed: Tell<Transformed>,
    inspect: Tell<SharedString>,
}

impl Live {
    fn state(&self) -> &Entity<SceneState> {
        &self.context.state
    }

    /// Where the selected object is in the scene.
    fn index(&self) -> Option<usize> {
        let id = self.context.selected.as_ref()?;
        self.objects.iter().position(|object| &object.id == id)
    }

    fn handles(&self, state: &SceneState) -> Option<Handles> {
        let object = &self.objects[self.index()?];
        let context = &self.context;
        Handles::new(
            context.tool,
            context.space,
            &object.transform(),
            &state.camera,
            state.room,
        )
    }

    fn pressed(&self, event: &MouseDownEvent, cx: &mut App) {
        let at = at(event.position);
        self.state().update(cx, |state, cx| {
            // a second button while one is held changes nothing
            if state.press.is_some() {
                return;
            }
            let handles = self.handles(state).filter(|_| event.button == MouseButton::Left);
            if let (Some(handles), Some(index)) = (handles, self.index())
                && let Some(handle) = handles.hit(&state.camera, state.room, at)
            {
                let start = self.objects[index].transform();
                let drag = handles.begin(handle, &state.camera, state.room, at, start);
                state.drag = Some((drag, self.objects[index].id.clone(), start));
                state.fly = None;
            }
            state.press = Some(Press {
                at,
                last: at,
                button: event.button,
                moved: false,
            });
            cx.notify();
        });
    }

    fn dragged(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        if self.state().read(cx).press.is_none() {
            return;
        }
        if event.pressed_button.is_none() {
            return self.released(None, window, cx);
        }
        let at = at(event.position);
        let context = &self.context;
        let mut moved = None;
        let turned = self.state().update(cx, |state, cx| {
            if let Some((drag, id, now)) = &mut state.drag {
                let next = drag.update(context.tool, context.space, self.snap, &state.camera, state.room, at);
                if let Some(next) = next
                    && next != *now
                {
                    *now = next;
                    moved = Some(Transformed {
                        id: id.clone(),
                        to: next,
                    });
                    cx.notify();
                }
                return false;
            }
            let Some(press) = &mut state.press else {
                return false;
            };
            if !press.moved && (at - press.at).length() <= CLICK_SLOP {
                return false;
            }
            press.moved = true;
            let delta = at - std::mem::replace(&mut press.last, at);
            let height = state.room.size.y.max(1.0);
            match press.button {
                MouseButton::Left => state.camera.orbit(delta, height),
                MouseButton::Right => state.camera.pan(delta, height),
                _ => state.camera.dolly(0.95_f32.powf(-delta.y * 0.1)),
            }
            true
        });
        if let Some(moved) = moved {
            tell(&self.moved, &moved, window, cx);
        }
        if turned {
            self.turned(window, cx);
        }
    }

    /// A person moved the camera, so it no longer looks down the view it was turned to.
    fn turned(&self, window: &mut Window, cx: &mut App) {
        self.state().update(cx, |state, cx| {
            state.fly = None;
            cx.notify();
        });
        if self.context.view != SceneView::Persp {
            self.context.set_view(SceneView::Persp, window, cx);
        }
    }

    /// The press is over, at `up` or, when it ended unseen, nowhere.
    fn released(&self, up: Option<Point<Pixels>>, window: &mut Window, cx: &mut App) {
        let (press, drag) = self.state().update(cx, |state, cx| {
            let ended = (state.press.take(), state.drag.take());
            if ended.0.is_some() {
                cx.notify();
            }
            ended
        });
        let Some(press) = press else {
            return;
        };
        if let Some((drag, id, now)) = drag {
            // a drag that ends where it began changed nothing
            if !drag.start.same(&now) {
                tell(&self.committed, &Transformed { id, to: now }, window, cx);
            }
            return;
        }
        let Some(up) = up.map(at) else {
            return;
        };
        if press.button != MouseButton::Left || press.moved {
            return;
        }
        let t = tokens(window, cx);
        let picked = self.state().update(cx, |state, _| {
            if !state.room.contains(up) {
                return self.context.selected.clone();
            }
            let world = World::new(&self.objects, &t, &mut state.meshes);
            let (start, direction) = state.camera.ray(state.room, up);
            world.pick(start, direction).map(|i| self.objects[i].id.clone())
        });
        if picked != self.context.selected {
            self.context.select(picked, window, cx);
        }
    }

    fn hovered(&self, over: Option<Point<Pixels>>, cx: &mut App) {
        self.state().update(cx, |state, cx| {
            if state.press.is_some() {
                return;
            }
            let hot = over.and_then(|position| self.handles(state)?.hit(&state.camera, state.room, at(position)));
            if hot != state.hot {
                state.hot = hot;
                cx.notify();
            }
        });
    }

    fn zoomed(&self, scale: f32, window: &mut Window, cx: &mut App) {
        self.state().update(cx, |state, _| state.camera.dolly(scale));
        self.turned(window, cx);
    }

    /// A key on the canvas itself: whether it did something with it.
    fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        let held = event.keystroke.modifiers;
        if held.platform || held.control || held.alt {
            return false;
        }
        let context = &self.context;
        match event.keystroke.key.as_str() {
            key @ ("right" | "down" | "left" | "up") => {
                let count = self.objects.len();
                if count == 0 {
                    return false;
                }
                let next = match (self.index(), matches!(key, "right" | "down")) {
                    (None, true) => 0,
                    (None, false) => count - 1,
                    (Some(at), true) => (at + 1) % count,
                    (Some(at), false) => (at + count - 1) % count,
                };
                let picked = &self.objects[next];
                self.state().update(cx, |state, cx| {
                    state.said = picked.name.clone();
                    cx.notify();
                });
                if context.selected.as_ref() != Some(&picked.id) {
                    context.select(Some(picked.id.clone()), window, cx);
                }
            }
            "enter" => match &context.selected {
                Some(id) => tell(&self.inspect, id, window, cx),
                None => return false,
            },
            "escape" => match &context.selected {
                Some(_) => context.select(None, window, cx),
                None => return false,
            },
            "f" => context.frame(cx),
            key => match SceneTool::of_key(key) {
                Some(tool) if tool != context.tool => context.set_tool(tool, window, cx),
                Some(_) => {}
                None => return false,
            },
        }
        true
    }
}

impl RenderOnce for SceneCanvas {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state((self.id.clone(), "scene"), cx, |_, cx| SceneState::new(&self, cx));
        if let Some(handle) = &self.handle {
            *handle.0.borrow_mut() = Some(state.downgrade());
        }
        let page = div()
            .id(self.id.clone())
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .paint(t.paint("scene-canvas.base.rest.viewport"));

        let message = |words: SharedString| {
            col()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .p(px(24.0))
                .text_role(&t, TextRole::Body)
                .text_center()
                .paint(t.paint("scene-canvas.base.rest.message"))
                .child(words)
        };
        if let SceneStatus::Failed(retry) = &self.status {
            let retry = retry.clone();
            return page.child(
                message(word(cx, "sceneCanvas.failed")).child(
                    Button::new("retry", word(cx, "sceneCanvas.retry"))
                        .outline()
                        .size(ControlSize::Sm)
                        .on_click(move |event, window, cx| retry(event, window, cx)),
                ),
            );
        }
        let Some(gpu) = Gpu::of(cx) else {
            return page.child(message(word(cx, "sceneCanvas.unavailable")));
        };

        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let (selected, view, objects) = {
            let held = state.read(cx);
            let selected = self.selected.clone().unwrap_or_else(|| held.selected.clone());
            let view = self.view.unwrap_or(held.view);
            // the object under a drag keeps the drag's transform, whatever the app made of it
            let objects = match &held.drag {
                Some((_, id, now)) => self
                    .objects
                    .iter()
                    .map(|object| match &object.id == id {
                        true => object.clone().with_transform(*now),
                        false => object.clone(),
                    })
                    .collect(),
                None => self.objects.clone(),
            };
            (selected, view, objects)
        };
        let index = selected
            .as_ref()
            .and_then(|id| objects.iter().position(|object| &object.id == id));
        let (flying, orientation, elapsed) = state.update(cx, |state, _| {
            if view != state.applied {
                state.applied = view;
                if view != SceneView::Persp {
                    state.fly_to(state.camera.looking(view), now);
                }
            }
            if std::mem::take(&mut state.frame_asked) {
                let world = World::new(&objects, &t, &mut state.meshes);
                if let Some(to) = framed(&world, index, &state.camera) {
                    state.fly_to(to, now);
                }
            }
            let flying = state.fly(now, still);
            let before = std::mem::replace(&mut state.played, self.playing.then_some(now));
            let elapsed = before.filter(|_| self.playing).map(|before| now - before);
            (flying, state.camera.orientation(), elapsed)
        });
        if let Some(elapsed) = elapsed.filter(|elapsed| !elapsed.is_zero()) {
            let frame = self.frame.clone();
            window.defer(cx, move |window, cx| tell(&frame, &elapsed, window, cx));
        }
        if flying || self.playing {
            window.request_animation_frame();
        }

        let context = SceneContext {
            tells: self.tells,
            tool: self.tool.unwrap_or(state.read(cx).tool),
            space: self.space.unwrap_or(state.read(cx).space),
            selected,
            view,
            orientation,
            state: state.clone(),
        };
        let live = Rc::new(Live {
            context: context.clone(),
            objects,
            snap: self.snap.then_some(self.snap_steps),
            moved: self.moved,
            committed: self.committed,
            inspect: self.inspect,
        });
        let focus = focus((self.id.clone(), "keys"), window, cx);
        let outline = t.paint("scene-canvas.base.focus.viewport").outline;
        let label = word(cx, "sceneCanvas.label");
        let (hot, dragging) = {
            let state = state.read(cx);
            (state.hot, state.drag.is_some())
        };
        let hears = |button: MouseButton, scene: gpui::Stateful<gpui::Div>| {
            let live = live.clone();
            scene.on_mouse_down(button, move |event, _, cx| live.pressed(event, cx))
        };
        let scene = div()
            .id("scene")
            .role(Role::Application)
            .aria_label(label.clone())
            .absolute()
            .inset_0()
            .track_focus(&focus.handle.clone().tab_stop(true))
            .when(hot.is_some(), |b| {
                b.cursor(if dragging {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
            })
            .child(probe(label))
            .child(drawing(live.clone(), gpu, self.grid));
        let scene = [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
            .into_iter()
            .fold(scene, |scene, button| hears(button, scene));
        let (moves, leaves, wheel, pinch, keys) = (live.clone(), live.clone(), live.clone(), live.clone(), live);
        let scene = scene
            .on_mouse_move(move |event, _, cx| moves.hovered(Some(event.position), cx))
            .on_hover(move |over, _, cx| {
                if !over {
                    leaves.hovered(None, cx);
                }
            })
            .on_scroll(move |event, window, cx| {
                // as a browser counts the wheel: pixels, positive toward the viewer
                let down = match event.delta {
                    ScrollDelta::Pixels(by) => -f32::from(by.y),
                    ScrollDelta::Lines(by) => -by.y * 100.0,
                };
                if down != 0.0 {
                    let scale = 0.95_f32.powf((down * 0.01).abs());
                    wheel.zoomed(if down < 0.0 { scale } else { 1.0 / scale }, window, cx);
                }
                cx.stop_propagation();
            })
            .on_pinch(move |event, window, cx| {
                pinch.zoomed(1.0 / (1.0 + event.delta).max(0.1), window, cx);
                cx.stop_propagation();
            })
            .on_key_down(move |event, window, cx| {
                if keys.key(event, window, cx) {
                    cx.stop_propagation();
                }
            });

        page.child(scene)
            .when(matches!(self.status, SceneStatus::Loading), |page| {
                page.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .paint(t.paint("scene-canvas.base.rest.message"))
                        .child(spoken("loading", word(cx, "sceneCanvas.loading")).around(spinner("spinner", px(16.0)))),
                )
            })
            .when(state.read(cx).slot.starved(), |page| {
                page.child(message(word(cx, "sceneCanvas.unavailable")))
            })
            .child(within(context, div().absolute().inset_0().children(self.children)))
            .child(spoken("said", state.read(cx).said.clone()))
            .children(
                outline
                    .filter(|_| focus.visible)
                    .map(|outline| ring(outline, px(0.0), px(0.0))),
            )
    }
}

/// The scene's picture with the handles over it, and what a press on it does wherever it goes.
fn drawing(live: Rc<Live>, gpu: Arc<Gpu>, grid: bool) -> impl IntoElement {
    let drawn = live.clone();
    canvas(
        move |bounds, window, cx| {
            let t = tokens(window, cx);
            // as many pixels as the window gives the box once its edges are on whole ones
            let scale = window.scale_factor();
            let pixels = |from: Pixels, length: Pixels| {
                let edge = |v: Pixels| (f32::from(v) * scale).round();
                (edge(from + length) - edge(from)).max(1.0) as u32
            };
            let size = [
                pixels(bounds.origin.x, bounds.size.width),
                pixels(bounds.origin.y, bounds.size.height),
            ];
            let index = drawn.index();
            let (image, old, marks, turned) = drawn.state().clone().update(cx, |state, _| {
                state.room = bounds.into();
                let world = World::new(&drawn.objects, &t, &mut state.meshes);
                let look = Look {
                    grid,
                    outline: index.and_then(|index| world.bounds(Some(index))),
                };
                let picture = picture(&world, &state.camera, state.room.aspect(), &t, &look);
                let key = picture.key(size);
                let (mut old, was) = (None, state.slot.starved());
                if state.shown.as_ref().is_none_or(|(shown, _)| *shown != key)
                    && let Some(image) = gpu.draw(&mut state.slot, size, &picture)
                {
                    old = state.shown.replace((key, image));
                }
                if state.slot.starved() {
                    // no memory for this picture: the canvas says so, over no older picture
                    old = state.shown.take();
                }
                let turned = state.slot.starved() != was;
                let hot = state.drag.as_ref().map(|(drag, _, _)| drag.handle).or(state.hot);
                let marks = drawn
                    .handles(state)
                    .map(|handles| handles.marks(&t, &state.camera, state.room, hot));
                (state.shown.as_ref().map(|(_, image)| image.clone()), old, marks, turned)
            });
            if let Some((_, old)) = old {
                window.drop_image(old).ok();
            }
            if gpu.lost() || turned {
                // the next frame opens another device, or says that this one has no memory
                cx.defer(App::refresh_windows);
            }
            (image, marks.unwrap_or_default())
        },
        move |bounds, (image, marks), window, _| {
            if let Some(image) = image {
                window
                    .paint_image(bounds, bounds, Corners::default(), image, 0, false)
                    .ok();
            }
            for mark in marks {
                paint(mark, window);
            }
            let moves = live.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    moves.dragged(event, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                let held = live.state().read(cx).press.as_ref().map(|press| press.button);
                if phase.capture() && held == Some(event.button) {
                    live.released(Some(event.position), window, cx);
                }
            });
        },
    )
    .size_full()
}

fn paint(mark: Mark, window: &mut Window) {
    let (mut path, points, ink) = match mark {
        Mark::Line(points, width, ink) => (PathBuilder::stroke(px(width)), points, ink),
        Mark::Fill(points, ink) => (PathBuilder::fill(), points, ink),
    };
    let closed = matches!(path.style, gpui::PathStyle::Fill(_));
    let points: Vec<_> = points.into_iter().map(on_screen).collect();
    path.add_polygon(&points, closed);
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// Where the camera stands to bring the selected object, or the whole scene, into view from the
/// side it looks from now.
fn framed(world: &World, selected: Option<usize>, camera: &Camera) -> Option<Camera> {
    let (lo, hi) = world.bounds(selected).or_else(|| world.bounds(None))?;
    let target = (lo + hi) / 2.0;
    let radius = ((hi - lo).length() / 2.0).max(0.5);
    let distance = radius / (camera.fov.to_radians() / 2.0).sin() * 1.1;
    let direction = (camera.position - camera.target).normalize_or(Vec3::Z);
    Some(Camera {
        position: target + direction * distance,
        target,
        fov: camera.fov,
    })
}

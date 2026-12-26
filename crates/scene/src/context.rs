//! The data that a part on top of a viewport can read: the canvas and the bar that contain it.

use std::rc::Rc;

use gpui::{App, Entity, SharedString, Window};
use sokkel_gpui::{Side, innermost};

use crate::canvas::SceneState;
use crate::handles::TransformSpaceValue;
use crate::tools::SceneTool;
use crate::view::{Orientation, SceneView};

pub(crate) type Tell<T> = Option<Rc<dyn Fn(&T, &mut Window, &mut App)>>;

/// Who hears what the canvas changes.
#[derive(Clone, Default)]
pub(crate) struct Tells {
    pub selected: Tell<Option<SharedString>>,
    pub tool: Tell<SceneTool>,
    pub space: Tell<TransformSpaceValue>,
    pub view: Tell<SceneView>,
}

/// The canvas that contains a part. It has the tool, the space, the view and the camera of the
/// canvas, and the functions that change them. A change calls the same handlers of the app as a
/// change by the canvas itself.
#[derive(Clone)]
pub struct SceneContext {
    pub(crate) state: Entity<SceneState>,
    pub(crate) tells: Tells,
    pub(crate) selected: Option<SharedString>,
    pub(crate) tool: SceneTool,
    pub(crate) space: TransformSpaceValue,
    pub(crate) view: SceneView,
    pub(crate) orientation: Orientation,
}

impl SceneContext {
    /// The canvas around the content that is drawn now. Call it in the `render` of a part.
    pub fn current(cx: &App) -> Option<Self> {
        innermost(cx)
    }

    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    pub fn tool(&self) -> SceneTool {
        self.tool
    }

    pub fn space(&self) -> TransformSpaceValue {
        self.space
    }

    pub fn view(&self) -> SceneView {
        self.view
    }

    /// The turn of the canvas's camera.
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    pub fn select(&self, selected: Option<SharedString>, window: &mut Window, cx: &mut App) {
        self.keep(cx, |state| state.selected = selected.clone());
        tell(&self.tells.selected, &selected, window, cx);
    }

    pub fn set_tool(&self, tool: SceneTool, window: &mut Window, cx: &mut App) {
        self.keep(cx, |state| state.tool = tool);
        tell(&self.tells.tool, &tool, window, cx);
    }

    pub fn set_space(&self, space: TransformSpaceValue, window: &mut Window, cx: &mut App) {
        self.keep(cx, |state| state.space = space);
        tell(&self.tells.space, &space, window, cx);
    }

    /// Turns the view to one of the axes, as the axis gizmo does.
    pub fn set_view(&self, view: SceneView, window: &mut Window, cx: &mut App) {
        self.keep(cx, |state| state.view = view);
        tell(&self.tells.view, &view, window, cx);
    }

    /// Moves the camera so that the selected object, or the full scene, is in view. The F key does
    /// the same.
    pub fn frame(&self, cx: &mut App) {
        self.keep(cx, |state| state.frame_asked = true);
    }

    fn keep(&self, cx: &mut App, change: impl FnOnce(&mut SceneState)) {
        self.state.update(cx, |state, cx| {
            change(state);
            cx.notify();
        });
    }
}

pub(crate) fn tell<T>(heard: &Tell<T>, value: &T, window: &mut Window, cx: &mut App) {
    if let Some(heard) = heard {
        heard(value, window, cx);
    }
}

/// The bar that contains an item. It has the side toward the inside of the viewport, on which the
/// tooltips open, and the direction of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayContext {
    pub inward: Side,
    pub vertical: bool,
}

impl OverlayContext {
    /// The bar around the content that is drawn now. Call it in the `render` of a part.
    pub fn current(cx: &App) -> Option<Self> {
        innermost(cx)
    }
}

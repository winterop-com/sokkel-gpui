//! What a part standing over a viewport reads of it: the canvas it is in, and the bar.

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

/// The canvas a part stands over: its tool, space, view and camera, and the ways to change them,
/// which the canvas's app hears as it hears the canvas's own.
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
    /// The canvas around what is drawn now, for a part's `render` to read.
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

    /// How the canvas's camera is turned.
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

    /// Looks down one of the axes, as the axis gizmo does.
    pub fn set_view(&self, view: SceneView, window: &mut Window, cx: &mut App) {
        self.keep(cx, |state| state.view = view);
        tell(&self.tells.view, &view, window, cx);
    }

    /// Brings the selected object, or the whole scene, into view, as F does.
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

/// The bar a piece stands in: the side facing into the viewport, which its tooltips open toward,
/// and the way it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayContext {
    pub inward: Side,
    pub vertical: bool,
}

impl OverlayContext {
    /// The bar around what is drawn now, for a part's `render` to read.
    pub fn current(cx: &App) -> Option<Self> {
        innermost(cx)
    }
}

//! `transform-tools` and `transform-space`: the tool bar of a 3D viewport, and the switch between
//! world and local axes.

use std::rc::Rc;

use gpui::{App, Div, ElementId, FocusHandle, KeyDownEvent, Role, Stateful, Window, div, prelude::*, px};
use sokkel_gpui::{
    ControlSize, Focus, Icon, PaintExt, Side, TextExt, TextRole, Tokens, Tooltip, Weight, focus, icons, probe, ring,
    tokens, word,
};

use crate::context::{OverlayContext, SceneContext, Tell, tell};
use crate::handles::TransformSpaceValue;

/// The action of a press in a viewport: select an object, move, rotate or scale the selected
/// object, or draw a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SceneTool {
    Select,
    #[default]
    Move,
    Rotate,
    Scale,
    Rect,
}

impl SceneTool {
    pub const ALL: [SceneTool; 5] = [
        SceneTool::Select,
        SceneTool::Move,
        SceneTool::Rotate,
        SceneTool::Scale,
        SceneTool::Rect,
    ];

    /// The name of the tool, as on the web (`select`, `move`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Move => "move",
            Self::Rotate => "rotate",
            Self::Scale => "scale",
            Self::Rect => "rect",
        }
    }

    /// The key of the tool while a viewport has the focus, as in other editors. The box tool has
    /// none.
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::Select => Some("Q"),
            Self::Move => Some("W"),
            Self::Rotate => Some("E"),
            Self::Scale => Some("R"),
            Self::Rect => None,
        }
    }

    /// The tool of a key. The key is only the letter, in upper or lower case.
    pub fn of_key(key: &str) -> Option<SceneTool> {
        let upper = key.to_uppercase();
        Self::ALL.into_iter().find(|tool| tool.key() == Some(upper.as_str()))
    }

    fn icon(self) -> Icon {
        match self {
            Self::Select => icons::MOUSE_POINTER_2,
            Self::Move => icons::MOVE,
            Self::Rotate => icons::ROTATE_3D,
            Self::Scale => icons::SCALING,
            Self::Rect => icons::SQUARE_DASHED,
        }
    }
}

/// A toggle's box in the paints of `piece` of `part`: at least square, 10 in at its sides.
fn toggle(
    id: impl Into<ElementId>,
    (part, piece): (&str, &str),
    size: ControlSize,
    pressed: bool,
    focus: &Focus,
    t: &Tokens,
) -> Stateful<Div> {
    let paint = |state: &str| t.paint(&format!("{part}.base.{state}.{piece}"));
    let (height, radius) = (t.target(size.height(t)), size.radius(t));
    let (hover, outline) = (paint("hover"), paint("focus").outline);
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .h(height)
        .min_w(height)
        .px(px(10.0))
        .rounded(radius)
        .cursor_pointer()
        .paint(paint(if pressed { "pressed" } else { "rest" }))
        .when(!pressed, |b| b.hover(move |b| b.paint(hover)))
        .children(
            outline
                .filter(|_| focus.visible)
                .map(|outline| ring(outline, radius, px(0.0))),
        )
}

/// The tools of a viewport as icon buttons. One button is pressed. The tooltip of each shows its
/// name and its key.
///
/// On top of a [`crate::SceneCanvas`], the bar shows and sets the tool of the canvas. In other
/// places, it controls the tool itself, or follows `value`.
#[derive(IntoElement)]
pub struct TransformTools {
    id: ElementId,
    value: Option<SceneTool>,
    default_value: SceneTool,
    tools: Vec<SceneTool>,
    vertical: Option<bool>,
    size: ControlSize,
    change: Tell<SceneTool>,
}

impl TransformTools {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            default_value: SceneTool::Move,
            tools: SceneTool::ALL.to_vec(),
            vertical: None,
            size: ControlSize::Sm,
            change: None,
        }
    }

    /// The current tool, when the app controls it with [`Self::on_change`].
    pub fn value(mut self, tool: SceneTool) -> Self {
        self.value = Some(tool);
        self
    }

    pub fn default_value(mut self, tool: SceneTool) -> Self {
        self.default_value = tool;
        self
    }

    /// The tools in the bar, in this order. The default is all five.
    pub fn tools(mut self, tools: impl IntoIterator<Item = SceneTool>) -> Self {
        self.tools = tools.into_iter().collect();
        self
    }

    /// Makes the buttons go down, or across with false. In a [`crate::ViewportOverlay`], the
    /// default is the direction of the bar. In other places, it is down.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = Some(vertical);
        self
    }

    /// Sets the size. The default is small.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SceneTool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for TransformTools {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let scene = SceneContext::current(cx);
        let bar = OverlayContext::current(cx);
        let own = window.use_keyed_state((self.id.clone(), "tool"), cx, |_, _| self.default_value);
        let shown = self
            .value
            .or(scene.as_ref().map(SceneContext::tool))
            .unwrap_or(*own.read(cx));
        let vertical = self.vertical.or(bar.map(|bar| bar.vertical)).unwrap_or(true);
        let side = bar.map_or(if vertical { Side::Right } else { Side::Bottom }, |bar| bar.inward);
        let (held, change) = (self.value.is_some(), self.change);
        let pick = move |tool: SceneTool, window: &mut Window, cx: &mut App| {
            match &scene {
                _ if held => {}
                Some(scene) => scene.set_tool(tool, window, cx),
                None => own.update(cx, |own, cx| {
                    *own = tool;
                    cx.notify();
                }),
            }
            tell(&change, &tool, window, cx);
        };

        // one Tab stop: the tool with the focus, else the one in use, else the first
        let focuses: Vec<Focus> = self
            .tools
            .iter()
            .map(|tool| focus((self.id.clone(), tool.name()), window, cx))
            .collect();
        let stop = focuses
            .iter()
            .position(|focus| focus.handle.is_focused(window))
            .or(self.tools.iter().position(|&tool| tool == shown))
            .unwrap_or(0);
        let handles: Rc<[FocusHandle]> = focuses.iter().map(|focus| focus.handle.clone()).collect();
        let size = self.size;
        let buttons: Vec<_> = self
            .tools
            .iter()
            .zip(focuses)
            .enumerate()
            .map(|(at, (&tool, focus))| {
                let name = word(cx, &format!("transformTools.{}", tool.name()));
                let pressed = tool == shown;
                let id = ElementId::from((self.id.clone(), tool.name()));
                let (pick, handles) = (pick.clone(), handles.clone());
                let button = toggle(id.clone(), ("transform-tools", "tool"), size, pressed, &focus, &t)
                    .role(Role::RadioButton)
                    .aria_label(name.clone())
                    .aria_toggled(pressed.into())
                    .track_focus(&focus.handle.clone().tab_stop(at == stop))
                    .child(tool.icon().size(size.icon()))
                    .child(probe(name.clone()))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let last = handles.len() - 1;
                        let to = match event.keystroke.key.as_str() {
                            "down" | "right" if at == last => 0,
                            "down" | "right" => at + 1,
                            "up" | "left" if at == 0 => last,
                            "up" | "left" => at - 1,
                            _ => return,
                        };
                        window.focus(&handles[to], cx);
                        cx.stop_propagation();
                    })
                    .when(!pressed, |b| b.on_click(move |_, window, cx| pick(tool, window, cx)));
                Tooltip::new(name)
                    .side(side)
                    .keys(tool.key().map(Into::into))
                    .on(id, focus.visible, button, window, cx)
            })
            .collect();
        div()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(word(cx, "transformTools.label"))
            .flex()
            .flex_none()
            .when(vertical, |b| b.flex_col())
            .gap(px(2.0))
            .children(buttons)
    }
}

/// The switch between world and local axes for the handles of a viewport. It is one toggle that
/// shows the current axes, and is pressed while they are local.
///
/// On top of a [`crate::SceneCanvas`], it shows and sets the space of the canvas. In other places,
/// it controls the space itself, or follows `value`.
#[derive(IntoElement)]
pub struct TransformSpace {
    id: ElementId,
    value: Option<TransformSpaceValue>,
    default_value: TransformSpaceValue,
    size: ControlSize,
    change: Tell<TransformSpaceValue>,
}

impl TransformSpace {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            default_value: TransformSpaceValue::World,
            size: ControlSize::Sm,
            change: None,
        }
    }

    /// The current space, when the app controls it with [`Self::on_change`].
    pub fn value(mut self, space: TransformSpaceValue) -> Self {
        self.value = Some(space);
        self
    }

    pub fn default_value(mut self, space: TransformSpaceValue) -> Self {
        self.default_value = space;
        self
    }

    /// Sets the size. The default is small.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&TransformSpaceValue, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for TransformSpace {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let scene = SceneContext::current(cx);
        let own = window.use_keyed_state((self.id.clone(), "space"), cx, |_, _| self.default_value);
        let shown = self
            .value
            .or(scene.as_ref().map(SceneContext::space))
            .unwrap_or(*own.read(cx));
        let side = OverlayContext::current(cx).map_or(Side::Bottom, |bar| bar.inward);
        let local = shown == TransformSpaceValue::Local;
        let (next, icon) = if local {
            (TransformSpaceValue::World, icons::BOX)
        } else {
            (TransformSpaceValue::Local, icons::GLOBE)
        };
        let (held, change) = (self.value.is_some(), self.change);
        let name = word(cx, &format!("transformSpace.{}", shown.name()));
        let role = match self.size {
            ControlSize::Xs | ControlSize::Sm => TextRole::Xs,
            ControlSize::Md | ControlSize::Lg => TextRole::Sm,
        };
        let focus = focus(self.id.clone(), window, cx);
        let paints = ("transform-space", "button");
        let button = toggle(self.id.clone(), paints, self.size, local, &focus, &t)
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_toggled(local.into())
            .track_focus(&focus.handle.clone().tab_stop(true))
            .text_role(&t, role)
            .weight(&t, Weight::Medium)
            .whitespace_nowrap()
            .child(icon.size(self.size.icon()))
            .child(name.clone())
            .child(probe(name))
            .on_click(move |_, window, cx| {
                match &scene {
                    _ if held => {}
                    Some(scene) => scene.set_space(next, window, cx),
                    None => own.update(cx, |own, cx| {
                        *own = next;
                        cx.notify();
                    }),
                }
                tell(&change, &next, window, cx);
            });
        Tooltip::new(word(cx, "transformSpace.label"))
            .side(side)
            .on(self.id, focus.visible, button, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_pick_tools() {
        assert_eq!(SceneTool::of_key("w"), Some(SceneTool::Move));
        assert_eq!(SceneTool::of_key("R"), Some(SceneTool::Scale));
        assert_eq!(SceneTool::of_key("T"), None);
    }
}

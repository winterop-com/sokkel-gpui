//! The lines that show what a model did before its answer (sokkel-ui `ui/trace`), and the fold that opens a line into
//! its detail.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Div, ElementId, Hsla, SharedString, Window, div, prelude::*,
    px,
};

use crate::parts::pressable;
use crate::{TextExt, TextRole, Tokens, col, focus_outline, icons, ring, row, tokens};

/// Words that breathe while what they say goes on.
pub(super) fn breathing(id: impl Into<ElementId>, words: impl IntoElement) -> impl IntoElement {
    let breath = Animation::new(Duration::from_secs(2))
        .repeat()
        .with_max_fps(crate::parts::PULSE_FPS);
    div()
        .min_w_0()
        .truncate()
        .child(words)
        .with_animation(id, breath, |words, at| words.opacity(0.75 + 0.25 * (at * TAU).cos()))
}

/// The line of something under way, with its mark before it where it has one.
pub(super) fn trace(mark: Option<AnyElement>, words: impl IntoElement) -> Div {
    row()
        .min_w_0()
        .gap(px(8.0))
        .children(mark.map(|mark| row().flex_none().justify_center().size(px(16.0)).child(mark)))
        .child(words)
}

/// What stands under a line that was opened, along a rule that hangs from its mark.
fn under(content: AnyElement, t: &Tokens) -> Div {
    div()
        .mt(px(8.0))
        .mb(px(4.0))
        .ml(px(7.0))
        .min_w_0()
        .border_l_1()
        .border_color(t.color("border"))
        .pl(px(16.0))
        .pr(px(4.0))
        .child(content)
}

/// A line that opens into what stands under it.
#[derive(IntoElement)]
pub(super) struct Fold {
    id: ElementId,
    name: SharedString,
    line: AnyElement,
    ink: Option<Hsla>,
    content: Option<AnyElement>,
    press: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl Fold {
    /// `name` is what the line says to a screen reader, and `content` is there while it is open.
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        line: impl IntoElement,
        content: Option<AnyElement>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            line: line.into_any_element(),
            ink: None,
            content,
            press: None,
        }
    }

    /// An ink the pointer does not change, for one that failed.
    pub fn ink(mut self, ink: Option<Hsla>) -> Self {
        self.ink = ink;
        self
    }

    pub fn on_press(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Box::new(press));
        self
    }
}

impl RenderOnce for Fold {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let open = self.content.is_some();
        let (face, focus) = pressable(self.id, self.name, window, cx);
        let turn = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        let line = face
            .aria_expanded(open)
            .self_start()
            .max_w_full()
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(t.length("radius-md"))
            .text_role(&t, TextRole::Sm)
            .text_color(self.ink.unwrap_or_else(|| t.color("muted-foreground")))
            .when(self.ink.is_none(), |line| {
                line.hover(|line| line.text_color(t.color("foreground")))
            })
            .child(self.line)
            .child(turn.size(px(16.0)))
            .when(focus.visible, |line| {
                line.child(ring(focus_outline(&t), t.length("radius-md"), px(0.0)))
            })
            .when_some(self.press, |line, press| line.on_click(press));
        col()
            .w_full()
            .min_w_0()
            .child(line)
            .children(self.content.map(|content| under(content, &t)))
    }
}

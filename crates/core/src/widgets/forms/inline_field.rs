//! Inline field (sokkel-ui `InlineField`): a label and its control on one row.

use gpui::{AnyElement, App, ElementId, FocusHandle, MouseButton, SharedString, Window, div, prelude::*, px};

use crate::{TextExt, TextRole, row, tokens};

/// A row of a form with lines between its rows, such as the form for a new message. With [`InlineField::small`], it is
/// a muted label beside a small control.
#[derive(IntoElement)]
pub struct InlineField {
    id: ElementId,
    label: SharedString,
    control: AnyElement,
    focus: Option<FocusHandle>,
    small: bool,
}

impl InlineField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            control: control.into_any_element(),
            focus: None,
            small: false,
        }
    }

    /// The focus handle of the control. A press at any place on the row moves the focus there.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Small words beside a small control, such as a select in the head of a section.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl RenderOnce for InlineField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        row()
            .id(self.id)
            .w_full()
            .min_w_0()
            .map(|el| match self.small {
                true => el.gap(px(8.0)).text_role(&t, TextRole::Xs),
                false => el
                    .min_h(t.target(t.density("control")))
                    .py(px(4.0))
                    .border_b_1()
                    .border_color(t.color("border"))
                    .text_role(&t, TextRole::Sm),
            })
            .when_some(self.focus, |el, focus| {
                el.cursor_text().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&focus, cx);
                    window.prevent_default();
                })
            })
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .when(!self.small, |el| el.pl(px(4.0)).pr(px(6.0)))
                    .text_color(t.color("muted-foreground"))
                    .child(self.label),
            )
            .child(row().flex_1().min_w_0().child(self.control))
    }
}

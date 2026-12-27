//! The one search box: an icon, the text, and a button that clears the text if there is some.

use gpui::{App, ElementId, Entity, Focusable as _, KeyDownEvent, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::input::Input;

use super::{Shortcut, listen};
use crate::{
    ControlSize, InputState, TextExt, TextRole, Tooltip, dialogs_open, focus, icons, name_input, probe, row,
    style_input, tokens, word,
};

/// The search box. The app keeps the text in an [`InputState`] and gets its `InputEvent`s.
#[derive(IntoElement)]
pub struct SearchField {
    state: Entity<InputState>,
    label: Option<SharedString>,
    placeholder: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    shortcut: bool,
    size: ControlSize,
}

impl SearchField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            label: None,
            placeholder: None,
            disabled: false,
            reason: None,
            shortcut: true,
            size: ControlSize::Md,
        }
    }

    /// The name for a screen reader, if the empty field shows only "Search".
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot search now, in a tooltip.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// `Md` for the list of a page, and `Sm` for a bar with little space, such as that of a log.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Whether `/` moves the focus here from any place in the window. Use it for only one field on a page.
    pub fn shortcut(mut self, shortcut: bool) -> Self {
        self.shortcut = shortcut;
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.disabled || self.reason.is_some();
        let words = self.placeholder.unwrap_or_else(|| word(cx, "searchField.placeholder"));
        let name = self.label.unwrap_or_else(|| words.clone());
        let handle = self.state.focus_handle(cx);
        let focused = handle.is_focused(window);
        let id = ElementId::from(("search-field", self.state.entity_id()));
        if self.shortcut && !shut {
            let to = handle.clone();
            let slash = Shortcut::new("/", move |window, cx| window.focus(&to, cx)).label(name.clone());
            listen(id.clone(), vec![slash], window, cx);
        }
        let faint = t.color("faint");
        let paint = crate::Paint {
            ink: Some(t.color("foreground")),
            placeholder: Some(faint),
            ..Default::default()
        };
        style_input(&self.state, paint, &t, cx);
        name_input(&self.state, Role::SearchInput, name.clone(), cx);
        self.state.update(cx, |state, cx| {
            state.set_disabled(shut, cx);
            state.set_placeholder(words, window, cx);
        });
        let empty = self.state.read(cx).value().is_empty();
        let edge = t.color(if focused { "ring" } else { "input" });
        let small = matches!(self.size, ControlSize::Xs | ControlSize::Sm);
        let size = t.typed(if small { TextRole::Xs } else { TextRole::Body }).size;

        let radius = t.radius("control");
        let clear = {
            let state = self.state.clone();
            move |window: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| state.set_value("", window, cx));
                window.focus(&state.focus_handle(cx), cx);
            }
        };
        let escape = clear.clone();
        let clears = word(cx, "searchField.clear");
        let field = row()
            .id(id.clone())
            .role(Role::Search)
            .aria_label(name.clone())
            .relative()
            .w_full()
            .min_w_0()
            .h(t.target(self.size.height(&t)))
            .px(px(10.0))
            .gap(px(8.0))
            .border_1()
            .border_color(edge)
            .rounded(radius)
            .bg(t.color("field"))
            .text_role(&t, TextRole::Body)
            .text_size(px(size))
            .when(focused, |f| {
                f.child(
                    div()
                        .absolute()
                        .inset(px(-2.0))
                        .rounded(radius + px(1.0))
                        .border_1()
                        .border_color(edge),
                )
            })
            .when(shut, |f| f.opacity(t.number("disabled-opacity")))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                if !empty {
                    cx.stop_propagation();
                    escape(window, cx);
                } else if dialogs_open(window, cx) == 0 {
                    cx.stop_propagation();
                    window.blur(cx);
                }
            })
            .child(icons::SEARCH.size(px(16.0)).ink(faint))
            .child(div().flex_1().min_w_0().child(Input::new(&self.state)))
            .when(!empty && !shut, |f| {
                f.child(
                    row()
                        .id("clear")
                        .role(Role::Button)
                        .aria_label(clears.clone())
                        .relative()
                        .flex_none()
                        .justify_center()
                        .size(px(20.0))
                        .rounded(t.length("radius-sm"))
                        .cursor_pointer()
                        .text_color(faint)
                        .hover(|b| b.text_color(t.color("foreground")))
                        .child(icons::X.size(px(14.0)))
                        .child(probe(clears))
                        .on_click(move |_, window, cx| clear(window, cx)),
                )
            })
            .when(empty && self.shortcut && !shut && !t.phone, |f| {
                f.child(
                    div()
                        .flex_none()
                        .code_role(&t, TextRole::Xs)
                        .text_color(faint)
                        .child("/"),
                )
            })
            .child(probe(name));
        match self.reason {
            Some(reason) => {
                let own = focus((id.clone(), "reason"), window, cx);
                let field = field.track_focus(&own.handle.tab_stop(true));
                Tooltip::new(reason)
                    .tap()
                    .on((id, "why"), own.visible, field, window, cx)
                    .into_any_element()
            }
            None => field.into_any_element(),
        }
    }
}

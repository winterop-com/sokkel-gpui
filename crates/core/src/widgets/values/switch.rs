//! Switch field (sokkel-design `parts/switch-field`): only the switch, and an on/off setting. The setting has its label
//! at the start of the row and the switch at the end.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{checkbox::reach, entry::Change};
use crate::widgets::field::halo;
use crate::{PaintExt, TextExt, TextRole, Tooltip, col, focus, icons, noted, probe, ring, row, tokens};

/// Only the switch, with `label` as its name, for a row of properties or a toolbar.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    checked: bool,
    small: bool,
    invalid: bool,
    disabled: bool,
    /// What the row around it says it is shut for.
    reason: Option<SharedString>,
    change: Option<Change<bool>>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked: false,
            small: false,
            invalid: false,
            disabled: false,
            reason: None,
            change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("switch-field.base.{state}.{piece}"));
        let state = if self.checked { "checked" } else { "rest" };
        let mut track = paint(state, "switch");
        if self.invalid {
            let invalid = paint(if own.visible { "invalid+focus" } else { "invalid" }, "switch");
            track.edge = invalid.edge;
            track.ring = invalid.ring;
        }
        let size = if self.small { "-sm" } else { "" };
        let width = t.length(&format!("spacing-switch-width{size}"));
        let height = t.length(&format!("spacing-switch-height{size}"));
        let thumb = px(if self.small { 12.0 } else { 16.0 });
        let radius = t.radius("control");
        let press = self.change.filter(|_| !self.disabled).map(|change| {
            let next = !self.checked;
            move |window: &mut Window, cx: &mut App| change(&next, window, cx)
        });
        let shut = self.disabled;
        let switch = div()
            .id(self.id.clone())
            .role(Role::Switch)
            .aria_label(self.label.clone())
            .when_some(self.reason, |s, reason| s.aria_description(reason))
            .aria_toggled(self.checked.into())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w(width)
            .h(height)
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded(radius)
            .paint(track)
            .when_some(track.ring, |s, (color, width)| s.child(halo(color, width, radius)))
            .when(!self.disabled, |s| s.track_focus(&own.handle.clone().tab_stop(true)))
            .when(self.disabled, |s| {
                s.opacity(t.number("disabled-opacity")).cursor_not_allowed()
            })
            .child(
                div()
                    .square(thumb)
                    .when(self.checked, |d| d.ml(thumb - px(2.0)))
                    .rounded(t.radius("thumb"))
                    .paint(paint(state, "thumb")),
            )
            .when_some(press, |s, press| {
                let around = press.clone();
                s.cursor_pointer()
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        press(window, cx);
                    })
                    .child(reach(around))
            })
            .when_some(
                paint("focus", "switch").outline.filter(|_| own.visible),
                |s, outline| s.child(ring(outline, radius, px(1.0))),
            )
            .child(probe(self.label));
        noted(switch, move |node| {
            if shut {
                node.set_disabled();
            }
        })
    }
}

/// An on/off setting. The user can press the full row.
#[derive(IntoElement)]
pub struct SwitchField {
    switch: Switch,
    explain: Option<SharedString>,
    note: Option<SharedString>,
    reason: Option<SharedString>,
}

impl SwitchField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            switch: Switch::new(id, label),
            explain: None,
            note: None,
            reason: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.switch.checked = checked;
        self
    }

    /// The effect of the setting when it is on, behind a help mark beside the label.
    pub fn explain(mut self, words: impl Into<SharedString>) -> Self {
        self.explain = Some(words.into());
        self
    }

    /// A short word after the label, such as `default`.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// Why the user cannot change the switch now, on a line below the label.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.switch.disabled = disabled;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.switch = self.switch.on_change(change);
        self
    }
}

impl RenderOnce for SwitchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut switch = self.switch;
        switch.disabled |= self.reason.is_some();
        switch.reason = self.reason.clone();
        let shut = switch.disabled;
        let (id, label) = (switch.id.clone(), switch.label.clone());
        let paint = |state: &str, piece: &str| t.paint(&format!("switch-field.base.{state}.{piece}"));

        let help = self.explain.filter(|_| self.reason.is_none()).map(|words| {
            let own = focus((id.clone(), "help"), window, cx);
            let hover = paint("hover", "help");
            let mark = row()
                .id((id.clone(), "help"))
                .role(Role::Button)
                .aria_label(words.clone())
                .relative()
                .square(px(16.0))
                .justify_center()
                .rounded_full()
                .paint(paint("rest", "help"))
                .hover(|m| m.paint(hover))
                .track_focus(&own.handle.clone().tab_stop(true))
                // a press on it says what the switch does and does not turn it
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(icons::CIRCLE_HELP.size(px(14.0)))
                .when_some(paint("focus", "help").outline.filter(|_| own.visible), |m, outline| {
                    m.child(ring(outline, px(8.0), px(0.0)))
                })
                .child(probe(words.clone()));
            Tooltip::new(words).on((id.clone(), "explain"), own.visible, mark, window, cx)
        });
        let press = switch.change.clone().filter(|_| !shut);
        let next = !switch.checked;
        row()
            .id((id, "row"))
            .w_full()
            .min_w_0()
            .min_h(t.density("control"))
            .justify_between()
            .gap(px(16.0))
            .text_role(&t, TextRole::Body)
            .map(|r| {
                if shut {
                    r.cursor_not_allowed()
                } else {
                    r.cursor_pointer()
                }
            })
            .when_some(press, |r, press| {
                r.on_click(move |_, window, cx| press(&next, window, cx))
            })
            .child(
                col()
                    .min_w_0()
                    .child(
                        row()
                            .min_w_0()
                            .flex_wrap()
                            .gap_x(px(6.0))
                            .child(div().min_w_0().child(label))
                            .children(self.note.map(|words| {
                                div()
                                    .min_w_0()
                                    .text_role(&t, TextRole::Xs)
                                    .paint(paint("rest", "note"))
                                    .child(words)
                            }))
                            .children(help),
                    )
                    .children(self.reason.map(|words| {
                        div()
                            .text_role(&t, TextRole::Help)
                            .paint(paint("rest", "reason"))
                            .child(words)
                    })),
            )
            .child(switch)
    }
}

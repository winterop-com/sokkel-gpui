//! Checkbox field (sokkel-design `parts/checkbox-field`): the box alone, the box with its label in
//! one pressable row, and a titled list of them.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Hsla, Pixels, Role, SharedString, Stateful, Toggled, Window, div, prelude::*, px};

use super::entry::Change;
use crate::widgets::field::halo;
use crate::{
    Columns, Focus, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, col, dot, focus, icons, noted, probe, ring,
    row, tokens,
};

/// The box alone, named by `label`, for a row or a cell that says what it is.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: bool,
    mixed: bool,
    invalid: bool,
    disabled: bool,
    reason: Option<SharedString>,
    /// The focus of the row around it, which fades, says the reason and takes the presses beside
    /// the box.
    row: Option<Focus>,
    skip: bool,
    change: Option<Change<bool>>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked: false,
            mixed: false,
            invalid: false,
            disabled: false,
            reason: None,
            row: None,
            skip: false,
            change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Some of what it stands for is ticked: a dash for its mark.
    pub fn indeterminate(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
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

    /// Why it cannot be ticked now, said in a tooltip; it stays in the tab order.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Whether Tab reaches it; not in a table whose own keys tick its rows.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.skip = !stop;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// A press's room around a small mark: 12 past it across and 8 up and down.
pub(crate) fn reach(press: impl Fn(&mut Window, &mut App) + 'static) -> Stateful<Div> {
    div()
        .id("reach")
        .absolute()
        .top(px(-9.0))
        .bottom(px(-9.0))
        .left(px(-13.0))
        .right(px(-13.0))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            press(window, cx);
        })
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.disabled || self.reason.is_some();
        let in_row = self.row.is_some();
        let own = self.row.unwrap_or_else(|| focus(self.id.clone(), window, cx));
        let on = self.checked || self.mixed;
        let paint = |state: &str| t.paint(&format!("checkbox-field.base.{state}.box"));
        let mut look = paint(match (self.mixed, self.checked) {
            (true, _) => "indeterminate",
            (_, true) => "checked",
            _ => "rest",
        });
        if self.invalid && !on {
            look = paint(if own.visible { "invalid+focus" } else { "invalid" });
        }
        let outline = paint("focus").outline;
        let radius = t.radius("sm");
        let press = self.change.filter(|_| !shut).map(|change| {
            let next = !self.checked;
            move |window: &mut Window, cx: &mut App| change(&next, window, cx)
        });
        let around = press.clone().filter(|_| !in_row);
        let mark = if self.mixed { icons::MINUS } else { icons::CHECK };
        let toggled = if self.mixed {
            Toggled::Mixed
        } else {
            self.checked.into()
        };
        let square = div()
            .id(self.id.clone())
            .role(Role::CheckBox)
            .aria_label(self.label.clone())
            .aria_toggled(toggled)
            .when_some(self.reason.clone(), |b, reason| b.aria_description(reason))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .square(px(16.0))
            .border_1()
            .rounded(radius)
            .paint(look)
            .when_some(look.ring, |b, (color, width)| b.child(halo(color, width, radius)))
            .when(!self.disabled, |b| {
                b.track_focus(&own.handle.clone().tab_stop(!self.skip))
            })
            .when(shut && !in_row, |b| {
                b.opacity(t.number("disabled-opacity")).cursor_not_allowed()
            })
            .when_some(press, |b, press| {
                b.cursor_pointer().on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    press(window, cx);
                })
            })
            .when(on, |b| b.child(mark.size(px(14.0))))
            .when_some(around, |b, press| b.child(reach(press)))
            .when_some(outline.filter(|_| own.visible), |b, outline| {
                b.child(ring(outline, radius, px(1.0)))
            })
            .when(!in_row, |b| b.child(probe(self.label)));
        let square = noted(square, move |node| {
            if shut {
                node.set_disabled();
            }
        });
        match self.reason.filter(|_| !in_row) {
            Some(reason) => Tooltip::new(reason)
                .tap()
                .on((self.id, "why"), own.visible, square, window, cx)
                .into_any_element(),
            None => square.into_any_element(),
        }
    }
}

/// In which state a checkbox field's label is set in the muted ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuietWhen {
    /// While ticked, struck through: a step that is done.
    Checked,
    /// While unticked: a calendar hidden while off.
    Unchecked,
}

/// A checkbox with its label beside it, the whole row pressable.
#[derive(IntoElement)]
pub struct CheckboxField {
    square: Checkbox,
    description: Option<SharedString>,
    critical: bool,
    dot: Option<Hsla>,
    quiet: Option<QuietWhen>,
}

impl CheckboxField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            square: Checkbox::new(id, label),
            description: None,
            critical: false,
            dot: None,
            quiet: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.square.checked = checked;
        self
    }

    pub fn indeterminate(mut self, mixed: bool) -> Self {
        self.square.mixed = mixed;
        self
    }

    /// A line under the label.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// Frames the row as an acknowledgement a destructive step waits on.
    pub fn critical(mut self) -> Self {
        self.critical = true;
        self
    }

    /// The color of the thing it stands for, such as a calendar's `kind-blue`.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    pub fn quiet(mut self, quiet: QuietWhen) -> Self {
        self.quiet = Some(quiet);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.square.invalid = invalid;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.square.disabled = disabled;
        self
    }

    /// Why it cannot be ticked now, said in a tooltip; it stays in the tab order.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.square.reason = reason.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.square = self.square.on_change(change);
        self
    }
}

impl RenderOnce for CheckboxField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut square = self.square;
        let shut = square.disabled || square.reason.is_some();
        let kind = if self.critical { "critical" } else { "plain" };
        let paint = |state: &str| t.try_paint(&format!("checkbox-field.{kind}.{state}.container"));
        let hover = paint("hover").filter(|_| !shut && !self.critical);
        let hushed = self
            .quiet
            .is_some_and(|quiet| square.checked == (quiet == QuietWhen::Checked));
        let struck = hushed && self.quiet == Some(QuietWhen::Checked);
        let press = square.change.clone().filter(|_| !shut);
        let next = !square.checked;
        let (id, label, reason) = (square.id.clone(), square.label.clone(), square.reason.clone());
        let own = focus(id.clone(), window, cx);
        let visible = own.visible;
        square.row = Some(own);
        let line = t.role(TextRole::Body);

        let words = div()
            .min_w_0()
            .line_height(px(20.0))
            .when(hushed, |l| l.paint(t.paint("checkbox-field.base.quiet.label")))
            .when(struck, |l| l.line_through())
            .child(label.clone());
        let row = row()
            .id((id.clone(), "row"))
            .relative()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(10.0))
            .rounded(t.radius("control"))
            .map(|r| {
                if self.critical {
                    r.border_1().px(px(12.0)).py(px(10.0))
                } else {
                    r.px(px(8.0)).py(px(6.0))
                }
            })
            .text_spec(&t, line)
            .paint(paint("rest").unwrap_or_default())
            .when(shut, |r| r.opacity(t.number("disabled-opacity")).cursor_not_allowed())
            .when_some(press, |r, press| {
                r.cursor_pointer()
                    .on_click(move |_, window, cx| press(&next, window, cx))
            })
            .when_some(hover, |r, hover| r.hover(|r| r.paint(hover)))
            .child(div().flex_none().pt(px(2.0)).child(square))
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .children(self.dot.map(|color| {
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .h(px(20.0))
                                    .pr(px(8.0))
                                    .child(dot(px(10.0), color))
                            }))
                            .child(words),
                    )
                    .children(self.description.map(|words| {
                        div()
                            .text_role(&t, TextRole::Xs)
                            .paint(t.paint("checkbox-field.base.rest.description"))
                            .child(words)
                    })),
            )
            .child(probe(label));
        match reason {
            Some(reason) => Tooltip::new(reason)
                .tap()
                .on((id, "why"), visible, row, window, cx)
                .into_any_element(),
            None => row.into_any_element(),
        }
    }
}

/// Checkbox fields one under the other, under the title that names what they choose among.
#[derive(IntoElement)]
pub struct CheckboxList {
    id: ElementId,
    label: SharedString,
    boxes: Vec<CheckboxField>,
    columns: Option<(u16, Pixels)>,
}

impl CheckboxList {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        boxes: impl IntoIterator<Item = CheckboxField>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            boxes: boxes.into_iter().collect(),
            columns: None,
        }
    }

    /// Up to `most` side by side, and fewer where one would be narrower than `least`, for many short
    /// names.
    pub fn columns(mut self, most: u16, least: impl Into<Pixels>) -> Self {
        self.columns = Some((most, least.into()));
        self
    }
}

impl RenderOnce for CheckboxList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label.clone())
            .w_full()
            .min_w_0()
            .child(title(&t, self.label).pb(px(6.0)))
            .child(match self.columns {
                None => col().gap(px(2.0)).children(self.boxes).into_any_element(),
                Some((most, least)) => Columns::fitting("columns", most, least)
                    .gap(px(0.0))
                    .children(self.boxes)
                    .into_any_element(),
            })
    }
}

/// A group's or a slider's name over it.
pub(crate) fn title(t: &Tokens, words: SharedString) -> Div {
    div()
        .text_role(t, TextRole::Body)
        .weight(t, Weight::Medium)
        .child(words)
}

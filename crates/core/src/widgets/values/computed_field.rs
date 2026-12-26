//! Computed field (sokkel-design `parts/computed-field`): a value that the form calculates from other answers. It shows
//! in a frame of its own, with the reason.

use gpui::{App, Div, ElementId, MouseButton, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::SelectableText;

use crate::{Field, PaintExt, TextExt, TextRole, col, focus, icons, probe, row, tokens, widgets::field::halo, word};

#[derive(IntoElement)]
pub struct ComputedField {
    field: Field,
    why: SharedString,
    value: Option<SharedString>,
    unit: Option<SharedString>,
    formula: Option<SharedString>,
    numeric: bool,
    pending: Option<SharedString>,
    computed: Option<SharedString>,
}

impl ComputedField {
    /// `why` tells what the form calculates the value from.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, why: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            why: why.into(),
            value: None,
            unit: None,
            formula: None,
            numeric: false,
            pending: None,
            computed: None,
        }
    }

    /// The value, or `None` while the answers that it needs are missing.
    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The formula, below `why`, in the code face.
    pub fn formula(mut self, formula: impl Into<SharedString>) -> Self {
        self.formula = Some(formula.into());
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.field.description = Some(words.into());
        self
    }

    /// The value is a number, so its digits have the same width.
    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    /// Its own words for a missing value and for the source of the value, such as for an id from a server.
    pub fn words(mut self, pending: impl Into<SharedString>, computed: impl Into<SharedString>) -> Self {
        (self.pending, self.computed) = (Some(pending.into()), Some(computed.into()));
        self
    }
}

impl RenderOnce for ComputedField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut field = self.field;
        field.hint = Some(self.computed.unwrap_or_else(|| word(cx, "computedField.computed")));
        let own = focus(field.id.clone(), window, cx);
        let focused = own.handle.is_focused(window);
        let look = t.paint(if focused {
            "computed-field.base.focus.control"
        } else {
            "computed-field.base.rest.control"
        });
        let radius = t.radius("control");
        let text = match (&self.value, &self.unit) {
            (Some(value), Some(unit)) => SharedString::from(format!("{value} {unit}")),
            (Some(value), None) => value.clone(),
            (None, _) => self.pending.unwrap_or_else(|| word(cx, "computedField.pending")),
        };
        let handle = own.handle.clone();
        let box_ = div()
            .id(field.id.clone())
            .role(Role::TextInput)
            .aria_label(field.label.clone())
            .aria_value(text.clone())
            .track_focus(&own.handle)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| window.focus(&handle, cx))
            .relative()
            .flex()
            .items_center()
            .size_full()
            .min_w_0()
            .px(px(10.0))
            .border_1()
            .rounded(radius)
            .cursor_text()
            .paint(look)
            .when_some(look.ring, |c, (color, width)| c.child(halo(color, width, radius)))
            .when(self.numeric, |c| c.tabular())
            .when_some(look.placeholder.filter(|_| self.value.is_none()), |c, ink| {
                c.text_color(ink)
            })
            .child(
                div().min_w_0().truncate().child(
                    SelectableText::new((field.id.clone(), "text"), text)
                        .in_paint_order()
                        .selection_color(t.color_at("primary", 0.25)),
                ),
            )
            .child(probe(field.label.clone()));
        let control = bare_control(&field, &t).child(box_);
        let paint = |piece: &str| t.paint(&format!("computed-field.base.rest.{piece}"));
        let why = row()
            .items_start()
            .gap(px(6.0))
            .text_role(&t, TextRole::Help)
            .paint(paint("why"))
            .child(div().flex_none().pt(px(2.0)).child(icons::CALCULATOR.size(px(14.0))))
            .child(
                col().min_w_0().child(self.why).children(
                    self.formula
                        .map(|formula| div().code_role(&t, TextRole::Xs).paint(paint("formula")).child(formula)),
                ),
            );
        let framed = field.clone().frame(control, Some(own.handle), window, cx).child(why);
        field.explain(framed, window, cx)
    }
}

/// The room of a control and its text, with nothing painted.
fn bare_control(field: &Field, t: &crate::Tokens) -> Div {
    let clear = gpui::transparent_black();
    field
        .control(false, t)
        .p_0()
        .border_0()
        .bg(clear)
        .text_color(t.color("foreground"))
}

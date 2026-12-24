//! Vector field (sokkel-design `parts/vector-field`): two, three or four numbers in one row, each
//! behind its axis's tag, which scrubs it.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{
    entry::{Change, Typed},
    number_field::{NumberField, read_number, write_number},
};
use crate::widgets::field::explain;
use crate::{
    ControlSize, Fielded, PaintExt, Scrub, ScrubRange, TextExt, TextRole, numbers::to_fixed, probe, tokens, word,
};

/// How many axes a vector has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VectorAxes {
    Xy,
    #[default]
    Xyz,
    Xyzw,
}

impl VectorAxes {
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Xy => &["x", "y"],
            Self::Xyz => &["x", "y", "z"],
            Self::Xyzw => &["x", "y", "z", "w"],
        }
    }
}

#[derive(IntoElement)]
pub struct VectorField {
    id: ElementId,
    label: SharedString,
    axes: VectorAxes,
    value: Vec<f64>,
    step: f64,
    precision: Option<usize>,
    size: ControlSize,
    disabled: bool,
    reason: Option<SharedString>,
    read_only: bool,
    change: Option<Change<[f64]>>,
}

impl VectorField {
    /// Three axes at 0, a tenth a step.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            axes: VectorAxes::default(),
            value: Vec::new(),
            step: 0.1,
            precision: None,
            size: ControlSize::Md,
            disabled: false,
            reason: None,
            read_only: false,
            change: None,
        }
    }

    /// A number for each axis; one it has none for is 0.
    pub fn value(mut self, value: impl IntoIterator<Item = f64>) -> Self {
        self.value = value.into_iter().collect();
        self
    }

    pub fn axes(mut self, axes: VectorAxes) -> Self {
        self.axes = axes;
        self
    }

    /// How far an arrow key moves an axis, and a pixel of a drag on its tag.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// How many decimals each number is written with; as many as it has when not given.
    pub fn precision(mut self, places: impl Into<Option<usize>>) -> Self {
        self.precision = places.into();
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why it cannot be changed now, said in a tooltip; it stays in the tab order.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Told every axis's number each time one changes.
    pub fn on_change(mut self, change: impl Fn(&[f64], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for VectorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let names = self.axes.names();
        let shut = self.disabled || self.reason.is_some();
        let mut value = self.value;
        value.resize(names.len(), 0.0);
        let columns = match (t.phone, self.axes) {
            (true, VectorAxes::Xyz) => 1,
            (true, _) => 2,
            _ => names.len() as u16,
        };
        let precision = self.precision;
        let mut axes = Vec::with_capacity(names.len());
        for (at, axis) in names.iter().enumerate() {
            let name = word(cx, &format!("vectorField.{axis}"));
            let said = SharedString::from(format!("{} {name}", self.label));
            let id = ElementId::from((self.id.clone(), *axis));
            let set = {
                let (change, vector) = (self.change.clone(), value.clone());
                move |next: f64, window: &mut Window, cx: &mut App| {
                    if let Some(change) = &change {
                        let mut vector = vector.clone();
                        vector[at] = next;
                        change(&vector, window, cx);
                    }
                }
            };
            let tag = div()
                .id((id.clone(), "tag"))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(if t.phone { 28.0 } else { 16.0 }))
                .rounded_l(t.radius("control"))
                .code_role(&t, TextRole::TwoXs)
                .font_family(t.mono(600.0))
                .paint(t.paint(&format!("vector-field.{axis}.rest.container")))
                .when(shut, |tag| tag.opacity(t.number("disabled-opacity")))
                .child(name)
                .child(probe(format!("{said} tag")));
            let tag = if shut || self.read_only {
                tag
            } else {
                let scrub = Scrub::new(Some(value[at]), ScrubRange::new(self.step), set.clone());
                scrub.on(id.clone(), tag, None, window, cx)
            };
            let number = NumberField::new(id, said)
                .bare()
                .keep()
                .joined()
                .size(self.size)
                .step(self.step)
                .format(
                    move |number| match precision {
                        Some(places) => to_fixed(number, places),
                        None => write_number(number),
                    },
                    read_number,
                )
                .value(value[at])
                .disabled(shut)
                .read_only(self.read_only)
                .on_change(move |next, window, cx| {
                    if let Some(next) = next {
                        set(*next, window, cx);
                    }
                });
            axes.push(
                div()
                    .flex()
                    .min_w_0()
                    .child(tag)
                    .child(div().flex_1().min_w_0().child(number)),
            );
        }
        let (id, label) = (self.id.clone(), self.label.clone());
        let group = div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .grid()
            .grid_cols(columns)
            .w_full()
            .min_w_0()
            .gap(px(4.0))
            .children(axes);
        explain(
            (&id, &label),
            self.reason,
            div().w_full().min_w_0().child(group),
            window,
            cx,
        )
    }
}

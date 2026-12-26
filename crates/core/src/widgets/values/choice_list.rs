//! ChoiceOption list (sokkel-design `parts/choice-list`): one choice from a few. Each is a row with its radio button,
//! its name and a line that explains it.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::entry::Change;
use super::radio::{Radios, radio_mark};
use crate::widgets::field::explain;
use crate::{PaintExt, TextExt, TextRole, Weight, col, noted, probe, row, tokens};

pub struct ChoiceOption {
    value: SharedString,
    label: SharedString,
    face: Option<AnyElement>,
    description: Option<SharedString>,
    aside: Option<AnyElement>,
}

impl ChoiceOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            face: None,
            description: None,
            aside: None,
        }
    }

    /// An element in place of the label, such as a person. The label is still the name of the choice.
    pub fn face(mut self, face: impl IntoElement) -> Self {
        self.face = Some(face.into_any_element());
        self
    }

    /// The effect of the choice.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// A value at the end of the row, such as a price or a count.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }
}

#[derive(IntoElement)]
pub struct ChoiceList {
    id: ElementId,
    label: SharedString,
    options: Vec<ChoiceOption>,
    value: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    read_only: bool,
    change: Option<Change<SharedString>>,
}

impl ChoiceList {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = ChoiceOption>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into_iter().collect(),
            value: None,
            disabled: false,
            reason: None,
            read_only: false,
            change: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot change the choice now, in a tooltip. Tab still reaches the list.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Keeps the choice as it is, such as while the app sends the form. The focus can still move through the list.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for ChoiceList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let chosen = self
            .options
            .iter()
            .position(|choice| Some(&choice.value) == self.value.as_ref());
        let radios = Radios::new(&self.id, self.options.len(), chosen, window, cx);
        let shut = self.disabled || self.reason.is_some();
        let change = self.change.filter(|_| !(shut || self.read_only));
        let values: Vec<_> = self.options.iter().map(|choice| choice.value.clone()).collect();
        let paint = |state: &str, piece: &str| t.paint(&format!("choice-list.base.{state}.{piece}"));
        let count = self.options.len();
        let keys = {
            let change = change.clone();
            radios.keys(move |at, window, cx| {
                if let Some(change) = change.as_ref().filter(|_| chosen != Some(at)) {
                    change(&values[at], window, cx);
                }
            })
        };
        let rows = self.options.into_iter().enumerate().map(|(at, choice)| {
            let on = chosen == Some(at);
            let told = choice.description.is_some();
            let hover = paint("hover", "row");
            let press = change.clone().map(|change| (change, choice.value.clone()));
            row()
                .id((self.id.clone(), choice.value.clone()))
                .role(Role::RadioButton)
                .aria_label(choice.label.clone())
                .aria_toggled(on.into())
                .aria_position_in_set(at + 1)
                .aria_size_of_set(count)
                .when(!shut, |r| r.track_focus(&radios.handle(at)))
                .when(shut, |r| r.cursor_not_allowed())
                .relative()
                .w_full()
                .gap(px(12.0))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(t.radius("control"))
                .text_role(&t, TextRole::Sm)
                .paint(paint(if on { "chosen" } else { "rest" }, "row"))
                .when_some(press, |r, (change, value)| {
                    r.cursor_pointer().when(!on, |r| {
                        r.hover(|r| r.paint(hover))
                            .on_click(move |_, window, cx| change(&value, window, cx))
                    })
                })
                .child(
                    div()
                        .flex_none()
                        .when(told, |m| m.self_start().mt(px(2.0)))
                        .child(radio_mark(on, radios.visible(at), &t)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(match choice.face {
                            Some(face) => face,
                            None => div()
                                .weight(&t, Weight::Medium)
                                .child(choice.label.clone())
                                .into_any_element(),
                        })
                        .children(choice.description.map(|words| {
                            div()
                                .text_role(&t, TextRole::Xs)
                                .paint(paint("rest", "description"))
                                .child(words)
                        })),
                )
                .children(choice.aside.map(|aside| {
                    row()
                        .flex_none()
                        .gap(px(8.0))
                        .tabular()
                        .when(told, |a| a.self_start())
                        .paint(paint("rest", "aside"))
                        .child(aside)
                }))
                .child(probe(choice.label))
        });
        let rows = rows.collect::<Vec<_>>();
        let (id, label, fixed) = (self.id.clone(), self.label.clone(), self.read_only);
        let list = col()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .w_full()
            .min_w_0()
            .gap(px(2.0))
            .when(shut, |l| l.opacity(t.number("disabled-opacity")))
            .on_key_down(keys)
            .children(rows);
        let list = noted(list, move |node| {
            if fixed {
                node.set_read_only();
            }
        });
        let whole = div().w_full().min_w_0().child(list);
        explain((&id, &label), self.reason, whole, window, cx)
    }
}

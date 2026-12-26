//! Yes/no field (sokkel-design `parts/yes-no-field`): a question with the answer yes or no, or without an answer.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, div, prelude::*, px};

use super::entry::Change;
use super::segmented::{Segment, Segmented};
use crate::{Button, ControlSize, Field, Fielded, PaintExt, TextExt, TextRole, icons, probe, row, tokens, word};

#[derive(IntoElement)]
pub struct YesNoField {
    field: Field,
    value: Option<bool>,
    yes_only: bool,
    change: Option<Change<Option<bool>>>,
}

impl YesNoField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            value: None,
            yes_only: false,
            change: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<bool>>) -> Self {
        self.value = value.into();
        self
    }

    /// Accepts only yes as the answer, such as for a consent.
    pub fn yes_only(mut self) -> Self {
        self.yes_only = true;
        self
    }

    /// Called with the answer, or with `None` when the user clears it.
    pub fn on_change(mut self, change: impl Fn(&Option<bool>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for YesNoField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for YesNoField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let field = self.field;
        let mut options = vec![Segment::new("yes", word(cx, "yesNoField.yes"))];
        if !self.yes_only {
            options.push(Segment::new("no", word(cx, "yesNoField.no")));
        }
        let chosen = self.value.map(|yes| if yes { "yes" } else { "no" }.into());
        let answer = self.change.clone();
        let choice = Segmented::new((field.id.clone(), "choice"), field.label.clone(), options)
            .field_size()
            .value(chosen)
            .tone(field.tone().filter(|_| !field.shut()))
            .disabled(field.shut())
            .on_change(move |value, window, cx| {
                if let Some(answer) = &answer {
                    answer(&Some(value == "yes"), window, cx);
                }
            });
        let after = match (self.value, self.change) {
            (None, _) => Some(
                div()
                    .text_role(&t, TextRole::Help)
                    .paint(t.paint("yes-no-field.base.rest.unanswered"))
                    .child(word(cx, "yesNoField.unanswered"))
                    .into_any_element(),
            ),
            (Some(_), Some(change)) if !field.required => Some(
                Button::new((field.id.clone(), "clear"), word(cx, "yesNoField.clear"))
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::ERASER)
                    .disabled(field.shut())
                    .on_click(move |_, window, cx| change(&None, window, cx))
                    .into_any_element(),
            ),
            _ => None,
        };
        let control = row()
            .relative()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(8.0))
            .pr(field.end_pad(px(0.0)))
            .child(choice)
            .children(after)
            .child(probe(field.label.clone()));
        let framed = field.clone().frame(control, None, window, cx);
        field.explain(framed, window, cx)
    }
}

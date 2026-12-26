//! The control of a schema form for a value, from its schema.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use serde_json::Value;

use super::Set;
use super::draw::{Draw, Place};
use super::read::{
    Kind, SchemaWidget, Unset, accept_of, color_alpha, flag, given, kind_of, number_value, read_scalar, scalar_union,
    shown, shown_default, text, types, unset_choice, vector_length, widget_of,
};
use super::text::FormText;
use crate::dates::{ISO_DATE, format_date};
use crate::widgets::chat::code::schema::get;
use crate::widgets::forms::row_focus;
use crate::{
    ColorField, ControlSize, DateField, Day, Field, Fielded, Issue, IssuePlacement, IssueTone, NumberField, Reference,
    ReferenceField, SearchSource, SecretField, Select, SelectField, SelectOption, SliderField, Switch, Tokens, Typed,
    VectorAxes, VectorField, focus, phrase, row, tokens, word,
};

/// A value to draw a control for: where it stands, its schema, and how it is changed.
pub(super) struct Slot {
    pub place: Place,
    pub schema: Value,
    pub value: Option<Value>,
    pub set: Set,
    /// What text holds once it is emptied: nothing, or an empty string for a list's item.
    pub empty: Option<Value>,
    pub required: bool,
}

/// The part with the form's field in place of its own.
fn wear<F: Fielded>(mut part: F, field: Field) -> F {
    *part.field_mut() = field;
    part
}

impl Slot {
    fn number(&self, key: &str) -> Option<f64> {
        get(&self.schema, key).and_then(Value::as_f64)
    }

    fn text(&self) -> Option<SharedString> {
        let text = self.value.as_ref().and_then(Value::as_str);
        text.filter(|text| !text.is_empty()).map(|text| text.to_owned().into())
    }

    /// The step a number moves by: `multipleOf`, else one for an integer.
    fn step(&self) -> Option<f64> {
        self.number("multipleOf").or(self.integer().then_some(1.0))
    }

    fn integer(&self) -> bool {
        types(&self.schema).0.first().map(String::as_str) == Some("integer")
    }
}

impl Draw {
    /// The control of a value with its issues' mark: in a field with its label, or alone where the
    /// field hides it.
    pub(super) fn control(&self, slot: Slot, field: Field, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let (at, id) = (slot.place.at.clone(), field.id.clone());
        let size = if self.inline { ControlSize::Sm } else { ControlSize::Md };
        let locked = flag(&slot.schema, "readOnly");
        let fallback = shown_default(&slot.schema, slot.value.as_ref());
        // an unset field shows what applies, muted
        let placeholder = match fallback {
            Some(fallback) => format!("{} ({})", shown(fallback), word(cx, "schemaForm.default")).into(),
            None => SharedString::default(),
        };
        // a row says a control's issues beside it, whichever it is
        let mut inner = field.clone();
        if self.inline {
            inner.issue_placement = IssuePlacement::Edge;
            inner.hide_label = true;
        }
        let aside = |control: AnyElement, window: &mut Window, cx: &mut App| {
            self.beside(field.clone(), control, &t, window, cx)
        };
        let done = |control: AnyElement, window: &mut Window, cx: &mut App| match self.inline {
            true => aside(control, window, cx),
            false => control,
        };
        let set = slot.set.clone();
        let form = self.form.clone();
        let unread = {
            let at = at.clone();
            move |issue: &Option<Issue>, _: &mut Window, cx: &mut App| {
                form.update(cx, |form, cx| form.unread(&at, issue.clone(), cx));
            }
        };

        match widget_of(&slot.schema, &self.root) {
            Some(SchemaWidget::Vector) => {
                let length = vector_length(&slot.schema, &self.root).unwrap_or(3);
                let numbers = |value: Option<&Value>| value.and_then(Value::as_array).cloned();
                let held = numbers(slot.value.as_ref())
                    .or_else(|| numbers(fallback))
                    .unwrap_or_default();
                let axis = |at| held.get(at).and_then(Value::as_f64).unwrap_or(0.0);
                let vector = VectorField::new(id, field.label.clone())
                    .value((0..length).map(axis))
                    .axes(match length {
                        2 => VectorAxes::Xy,
                        3 => VectorAxes::Xyz,
                        _ => VectorAxes::Xyzw,
                    })
                    .step(slot.step().unwrap_or(0.1))
                    .size(size)
                    .read_only(locked)
                    .on_change(move |numbers, window, cx| {
                        let numbers = numbers.iter().copied().map(number_value).collect();
                        set(Some(Value::Array(numbers)), window, cx);
                    });
                aside(vector.into_any_element(), window, cx)
            }
            Some(SchemaWidget::Slider) => {
                let (min, max) = (
                    slot.number("minimum").unwrap_or(0.0),
                    slot.number("maximum").unwrap_or(1.0),
                );
                let held = slot.value.as_ref().or(fallback).and_then(Value::as_f64);
                let slider = SliderField::new(id, field.label.clone())
                    .value(held.unwrap_or(min))
                    .max(max)
                    .min(min)
                    .step(slot.step().unwrap_or((max - min) / 100.0))
                    .inline()
                    .editable()
                    .size(size)
                    .disabled(locked)
                    .on_change(move |value, window, cx| set(Some(number_value(*value)), window, cx));
                aside(slider.into_any_element(), window, cx)
            }
            Some(SchemaWidget::Reference) => {
                let source = self.references.clone().unwrap_or_else(|| SearchSource::held([]));
                let value = slot.text().map(|id| {
                    let held = match &source {
                        SearchSource::Held(items) => items.iter().find(|item| item.id == id).cloned(),
                        _ => None,
                    };
                    let known = held.or_else(|| self.form.read(cx).known.get(&id).cloned());
                    known.unwrap_or_else(|| Reference::new(id.clone(), id))
                });
                let form = self.form.clone();
                let mut reference = ReferenceField::new(id, field.label.clone(), source)
                    .size(size)
                    .value(value)
                    .disabled(locked)
                    .invalid(field.tone() == Some(IssueTone::Critical))
                    .on_change(move |picked, window, cx| {
                        if let Some(picked) = picked {
                            form.update(cx, |form, _| form.known.insert(picked.id.clone(), picked.clone()));
                        }
                        let id = picked.as_ref().map(|picked| Value::from(picked.id.to_string()));
                        set(id, window, cx);
                    });
                if let Some(kinds) = accept_of(&slot.schema) {
                    reference = reference.accept(kinds);
                }
                aside(reference.into_any_element(), window, cx)
            }
            Some(SchemaWidget::Color) => {
                let mut color = wear(ColorField::new(id, ""), inner)
                    .value(slot.text())
                    .size(size)
                    .read_only(locked)
                    .on_issue(unread)
                    .on_change(move |color, window, cx| {
                        set(color.as_ref().map(|color| color.to_string().into()), window, cx)
                    });
                if color_alpha(&slot.schema) {
                    color = color.alpha();
                }
                if fallback.is_some() {
                    color = color.placeholder(placeholder);
                }
                color.typed_mut().quiet = true;
                color.typed_mut().bare = self.inline;
                done(color.into_any_element(), window, cx)
            }
            None => match kind_of(&slot.schema, &self.root) {
                Kind::Enum => {
                    let select = self.select(&slot, field.clone(), inner, placeholder, window, cx);
                    done(select, window, cx)
                }
                Kind::Number => {
                    let held = slot.value.as_ref().and_then(Value::as_f64);
                    let mut number = wear(NumberField::new(id, ""), inner)
                        .value(held)
                        .min(slot.number("minimum"))
                        .max(slot.number("maximum"))
                        .step(slot.step().unwrap_or(1.0))
                        .size(size)
                        .placeholder(placeholder)
                        .read_only(locked)
                        .on_issue(unread)
                        .on_change(move |number, window, cx| set(number.map(number_value), window, cx));
                    number.typed_mut().quiet = true;
                    if slot.integer() {
                        number = number.integer();
                    }
                    if self.inline {
                        number = number.scrub().bare();
                    }
                    done(number.into_any_element(), window, cx)
                }
                Kind::Boolean => {
                    let on = slot.value.as_ref().or(fallback) == Some(&Value::Bool(true));
                    let switch = Switch::new(id, field.label.clone())
                        .checked(on)
                        .invalid(field.tone() == Some(IssueTone::Critical))
                        .disabled(locked)
                        .on_change(move |on, window, cx| set(Some(Value::Bool(*on)), window, cx));
                    aside(
                        row().min_h(size.height(&t)).child(switch).into_any_element(),
                        window,
                        cx,
                    )
                }
                Kind::Text if flag(&slot.schema, "writeOnly") => {
                    let sealed = self.form.read(cx).secret(&at).cloned();
                    let secret = wear(SecretField::new(id, ""), inner)
                        .value(slot.text())
                        .sealed(sealed.is_some())
                        .read_only(locked)
                        .on_change(move |secret, window, cx| {
                            set(secret.as_ref().map(|secret| secret.to_string().into()), window, cx)
                        });
                    let secret = secret.set_at(sealed.flatten());
                    let secret = if self.inline { secret.bare() } else { secret };
                    done(secret.into_any_element(), window, cx)
                }
                Kind::Text if text(&slot.schema, "format") == Some("date") && dated(&slot) => {
                    let day = slot.text().and_then(|text| Day::parse(&text));
                    let mut date = wear(DateField::new(id, ""), inner)
                        .value(day)
                        .size(size)
                        .read_only(locked)
                        .on_issue(unread)
                        .on_change(move |day, window, cx| {
                            set(day.map(|day| format_date(day, ISO_DATE).into()), window, cx)
                        });
                    if fallback.is_some() {
                        date = date.placeholder(placeholder);
                    }
                    date.typed_mut().quiet = true;
                    date.typed_mut().bare = self.inline;
                    done(date.into_any_element(), window, cx)
                }
                // several lines keep a block of their own in either layout, the mark inside it
                kind @ (Kind::LongText | Kind::Json) => self
                    .text(slot, kind, field.clone(), placeholder, ControlSize::Md, cx)
                    .into_any_element(),
                kind => {
                    let text = self.text(slot, kind, inner, placeholder, size, cx);
                    done(text.into_any_element(), window, cx)
                }
            },
        }
    }

    fn select(
        &self,
        slot: &Slot,
        field: Field,
        inner: Field,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let choices = get(&slot.schema, "enum")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let unset = unset_choice(&slot.schema, slot.required).map(|unset| {
            let words = match unset {
                Unset::Default(value) => phrase(cx, "schemaForm.useDefault", &[("value", value.into())]),
                Unset::None => word(cx, "schemaForm.none"),
            };
            SelectOption::new("", words)
        });
        // a choice that is none itself stands for the empty one
        let choices = choices.iter().filter(|one| unset.is_none() || given(Some(one)));
        let options = unset
            .clone()
            .into_iter()
            .chain(choices.map(|one| SelectOption::new(one.to_string(), shown(one))));
        let value = match &slot.value {
            value if given(value.as_ref()) => value.as_ref().map(|value| value.to_string().into()),
            // unset with a default, its placeholder shows it
            _ => placeholder.is_empty().then(SharedString::default),
        };
        let placeholder = match placeholder.is_empty() {
            true => word(cx, "schemaForm.choose"),
            false => placeholder,
        };
        let (set, form, at) = (slot.set.clone(), self.form.clone(), slot.place.at.clone());
        let change = move |picked: &SharedString, window: &mut Window, cx: &mut App| {
            set(serde_json::from_str(picked).ok(), window, cx);
            form.update(cx, |form, cx| form.touch(&at, cx));
        };
        let locked = flag(&slot.schema, "readOnly");
        if !self.inline {
            return wear(SelectField::new(field.id.clone(), field.label.clone(), options), inner)
                .value(value)
                .placeholder(placeholder)
                .disabled(locked)
                .on_change(change)
                .into_any_element();
        }
        let handle = focus((field.id.clone(), "control"), window, cx).handle;
        row_focus(cx, &handle);
        Select::new((field.id, "select"), field.label, options)
            .full()
            .size(ControlSize::Sm)
            .fine()
            .value(value)
            .placeholder(placeholder)
            .held_by(&inner, handle)
            .disabled(locked)
            .on_change(change)
            .into_any_element()
    }

    /// Text typed into the value: as it is, as the narrowest type it reads as, or as JSON.
    fn text(
        &self,
        slot: Slot,
        kind: Kind,
        field: Field,
        placeholder: SharedString,
        size: ControlSize,
        cx: &App,
    ) -> FormText {
        let Slot {
            place,
            schema,
            value,
            set,
            empty,
            ..
        } = slot;
        let (at, form) = (place.at, self.form.clone());
        let written = match (&value, kind) {
            (None, _) => String::new(),
            (Some(value), Kind::Json) => serde_json::to_string_pretty(value).unwrap_or_default(),
            (Some(Value::Null), _) => String::new(),
            (Some(value), _) => shown(value),
        };
        let draft = self.form.read(cx).draft(&at).cloned();
        let read_as = |set: Set, read: Rc<dyn Fn(&str) -> Option<Option<Value>>>| {
            move |text: &SharedString, window: &mut Window, cx: &mut App| {
                let value = read(text);
                let reads = value.is_some();
                if let Some(value) = value {
                    set(value, window, cx);
                }
                form.update(cx, |form, cx| form.keep_draft(&at, text.clone(), reads, cx));
            }
        };
        let locked = flag(&schema, "readOnly");
        let format = text(&schema, "format");
        let code = get(&schema, "pattern").is_some() || matches!(format, Some("uri" | "uuid" | "hostname"));
        FormText {
            text: match kind {
                Kind::Json | Kind::Scalars => draft.unwrap_or(written.into()),
                _ => written.into(),
            },
            placeholder: match kind {
                Kind::Json => SharedString::default(),
                _ => placeholder,
            },
            area: matches!(kind, Kind::LongText | Kind::Json),
            mono: kind == Kind::Json || (kind == Kind::Text && code),
            size,
            read_only: locked,
            field,
            typed: match kind {
                Kind::Scalars => {
                    let allowed = scalar_union(&schema, &self.root).unwrap_or_default();
                    Rc::new(read_as(set, Rc::new(move |text| Some(read_scalar(text, &allowed)))))
                }
                Kind::Json => Rc::new(read_as(
                    set,
                    Rc::new(|text| match text.trim() {
                        "" => Some(None),
                        text => serde_json::from_str(text).ok().map(Some),
                    }),
                )),
                _ => Rc::new(move |text, window, cx| {
                    let value = match text.is_empty() {
                        true => empty.clone(),
                        false => Some(text.to_string().into()),
                    };
                    set(value, window, cx)
                }),
            },
        }
    }

    /// A control with the mark for its issues right after it, in the frame its field asks for.
    pub(super) fn beside(
        &self,
        mut field: Field,
        control: AnyElement,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let square = t.density(if self.inline { "control-xs" } else { "control-sm" });
        let mark = (!field.issues.is_empty()).then(|| div().flex_none().child(field.mark(square, t)));
        let control = row()
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(4.0))
            .child(div().flex_1().min_w_0().child(control))
            .children(mark);
        field.issues.clear();
        if self.inline || field.hide_label {
            return control.into_any_element();
        }
        field.frame(control, None, window, cx).into_any_element()
    }
}

/// Whether a date field can show the value: nothing, or a day.
fn dated(slot: &Slot) -> bool {
    slot.text().is_none_or(|text| Day::parse(&text).is_some())
}

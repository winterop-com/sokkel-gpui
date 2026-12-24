//! What the pages share, as the web's `ui.tsx`: a form's kind, a state's chip and color, an answer
//! in words, and dates and counts as the web writes them.

use gpui::{App, ElementId, Hsla, SharedString};
use sokkel_gpui::dates::{format_time, on_clock};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Badge, Chip, Crumb, Day, KindColor, StatusColor, StatusLook, TimeFormat, Toast, ToastKind, Tokens, zone,
};

use crate::app::Hand;
use crate::data::backend::ReceiptState;
use crate::data::forms::{AnswerValue, Form, FormKind, Question};

/// The states a response or a household is in, in the app's colors.
pub fn statuses() -> [(&'static str, StatusLook); 6] {
    [
        ("received", StatusColor::Info),
        ("forwarded", StatusColor::Good),
        ("rejected", StatusColor::Critical),
        ("withdrawn", StatusColor::Neutral),
        ("active", StatusColor::Good),
        ("completed", StatusColor::Neutral),
    ]
    .map(|(state, color)| (state, StatusLook::new(state, color)))
}

pub fn state_chip(id: impl Into<ElementId>, state: &'static str, cx: &App) -> Chip {
    Chip::status(id, state, cx)
}

/// The color of a state, for a dot.
pub fn state_dot(state: ReceiptState, t: &Tokens) -> Hsla {
    match state {
        ReceiptState::Received => StatusColor::Running,
        ReceiptState::Forwarded => StatusColor::Succeeded,
        ReceiptState::Rejected => StatusColor::Failed,
        ReceiptState::Withdrawn => StatusColor::Cancelled,
    }
    .color(t)
}

pub fn kind_badge(id: impl Into<ElementId>, form: &Form) -> Badge {
    let color = match form.kind {
        FormKind::Periodic => KindColor::Teal,
        FormKind::Event => KindColor::Pink,
        FormKind::Registration => KindColor::Violet,
        FormKind::Followup => KindColor::Green,
    };
    Badge::new(id, form.kind.label()).kind(color)
}

/// The places above a page reached from a section's list: the project, then the section.
pub fn section_trail(label: &'static str, path: &'static str, hand: &Hand) -> [Crumb; 2] {
    [
        Crumb::new("juniper")
            .code()
            .on_click(hand.press(|app, _, _| app.go_to(""))),
        Crumb::new(label).on_click(hand.press(move |app, _, _| app.go_to(path))),
    ]
}

/// `3 forms`, `1 form`.
pub fn count(value: usize, one: &str) -> String {
    count_as(value, one, &format!("{one}s"))
}

pub fn count_as(value: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        locale_number(value as f64),
        if value == 1 { one } else { many }
    )
}

/// A moment on the app's clock: `Nov 18, 2026, 9:00 AM`.
pub fn when(at: i64, cx: &App) -> String {
    let (day, minutes) = on_clock(at, &zone(cx));
    let twelve = TimeFormat {
        twelve: true,
        ..TimeFormat::default()
    };
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    format!("{}, {}", day.medium(), format_time(&time, &twelve))
}

/// A `YYYY-MM-DD` day as a date: `Nov 18, 2026`.
pub fn on_day(text: &str) -> String {
    Day::parse(text).map_or_else(|| text.to_owned(), Day::medium)
}

/// An answer as the record shows it: yes or no in words, a choice by its label, a number with its
/// unit. Empty where there is none.
pub fn answer_text(question: Option<&Question>, value: Option<&AnswerValue>) -> String {
    match value {
        None => String::new(),
        Some(AnswerValue::Bool(true)) => "Yes".into(),
        Some(AnswerValue::Bool(false)) => "No".into(),
        Some(AnswerValue::List(texts)) => {
            let said: Vec<&str> = texts
                .iter()
                .map(|one| one.trim())
                .filter(|one| !one.is_empty())
                .collect();
            said.join(", ")
        }
        Some(AnswerValue::Text(text)) => {
            let options = question.map_or(&[][..], |question| question.options);
            let chosen = options.iter().find(|option| option.value == text);
            chosen.map_or_else(|| text.clone(), |option| option.label.to_owned())
        }
        Some(AnswerValue::Number(number)) => {
            let unit = question
                .and_then(|question| question.unit)
                .filter(|unit| !unit.contains(" to "));
            let number = locale_number(*number);
            unit.map_or_else(|| number.clone(), |unit| format!("{number} {unit}"))
        }
    }
}

pub fn told(title: impl Into<SharedString>, words: impl Into<SharedString>) -> Toast {
    Toast::new(title).kind(ToastKind::Success).description(words)
}

pub fn failed(title: impl Into<SharedString>, words: impl Into<SharedString>) -> Toast {
    Toast::new(title).kind(ToastKind::Error).description(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::forms::{form_of, questions_of};

    #[test]
    fn an_answer_is_said_in_the_questions_own_words() {
        let form = form_of("FRM-SITE").expect("a form");
        let question = |id: &str| questions_of(form).find(|question| question.id == id);
        let said = |id: &str, value: AnswerValue| answer_text(question(id), Some(&value));
        assert_eq!(said("level", AnswerValue::Number(1.25)), "1.25 m");
        assert_eq!(said("turbidity", AnswerValue::Number(1000.0)), "1,000 NTU");
        // a unit that is a range is said beside the field alone
        assert_eq!(said("ph", AnswerValue::Number(7.0)), "7");
        assert_eq!(said("access", AnswerValue::Text("partly".into())), "Only part of it");
        let bottles = AnswerValue::List(vec!["B-1".into(), " ".into(), "B-2".into()]);
        assert_eq!(answer_text(None, Some(&bottles)), "B-1, B-2");
    }
}

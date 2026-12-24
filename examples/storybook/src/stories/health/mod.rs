//! The languages of the DHIS2 and FHIR add-ons in the core's code editor.

use gpui::{AnyView, App, Div, Entity, Focusable, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    CodeCompletion, CodeEditor, CodeEditorState, CodeLanguage, CodeMark, CodeSize, Field, Fielded, Issue, MarkPlace,
    MarkTone, col,
};

use crate::Story;

mod dhis2;
mod fhir;

pub fn stories() -> Vec<Story> {
    [dhis2::stories(), fhir::stories()].concat()
}

/// What an app's own check says of a stretch of code, while the code still holds it.
type Finding = (&'static str, &'static str);
type Offer = fn(&str, &str) -> Vec<CodeCompletion>;
type Draw = fn(&[Entity<CodeEditorState>], &mut Window, &mut App) -> Div;

struct Page {
    states: Vec<Entity<CodeEditorState>>,
    draw: Draw,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        crate::page().child((self.draw)(&self.states, window, cx))
    }
}

fn page(texts: &[&'static str], draw: Draw, window: &mut Window, cx: &mut App) -> AnyView {
    let states = texts
        .iter()
        .map(|text| cx.new(|cx| CodeEditorState::new(*text, window, cx)))
        .collect();
    cx.new(|_| Page { states, draw }).into()
}

fn mark(state: &Entity<CodeEditorState>, (code, message): Finding, cx: &App) -> Option<(usize, CodeMark)> {
    let text = state.read(cx).text(cx);
    let from = text.find(code)?;
    let line = text[..from].lines().count().max(1);
    let place = MarkPlace::Range(from..from + code.len());
    Some((line, CodeMark::new(place, MarkTone::Error).message(message)))
}

/// An expression in a field, its finding underlined and on the field's mark.
struct Expression {
    label: &'static str,
    help: Option<&'static str>,
    language: CodeLanguage,
    offer: Offer,
    finding: Option<Finding>,
    line_numbers: bool,
}

impl Expression {
    fn draw(self, state: &Entity<CodeEditorState>, window: &mut Window, cx: &mut App) -> Div {
        let found = self.finding.and_then(|finding| mark(state, finding, cx));
        let issue = found.iter().filter_map(|(line, mark)| {
            let message = mark.message.as_ref()?;
            Some(Issue::critical(SharedString::from(format!("Line {line}: {message}"))))
        });
        let mut field = Field::new(("expression", state.entity_id()), self.label).issues(issue);
        if let Some(help) = self.help {
            field = field.help(help);
        }
        let editor = CodeEditor::new(state, self.label)
            .language(self.language)
            .size(CodeSize::Sm)
            .line_numbers(self.line_numbers)
            .wrap(true)
            .bracket_colors(self.line_numbers)
            .complete(self.offer)
            .invalid(found.is_some())
            .marks(found.into_iter().map(|(_, mark)| mark).collect());
        let focus = state.focus_handle(cx);
        field.frame(div().relative().child(editor), Some(focus), window, cx)
    }
}

fn column() -> Div {
    col().w(px(560.0)).gap(px(20.0))
}

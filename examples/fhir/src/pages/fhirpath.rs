//! A FHIRPath playground: an expression evaluated as it is typed against a resource on the server or
//! the whole server as a Bundle, the result beside it and an error marked where it stops reading.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, Context, Entity, IntoElement, SharedString, Task, Window, div, prelude::*};
use serde_json::Value;
use sokkel_gpui::{
    Align, Banner, BannerTone, Button, CodeCompletion, CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage,
    CodeMark, CodeVariant, ControlSize, MarkPlace, MarkTone, Menu, MenuItem, PageHeader, PaneHeader, SelectField,
    SelectOption, ShellPage, SplitPane, icons, now, zone,
};
use tidevann_shared::Demo as _;

use super::{dressed, offered, pane};
use crate::app::{Fhir, Hand};
use crate::data::evaluate::{Evaluation, describe_word, element_names, evaluate, functions, variables_offered};
use crate::data::model::type_of;
use crate::json::pretty;
use crate::ui::{count, title_of};

/// The subject that is the whole server.
const SERVER: &str = "server";

/// The most of a result that is shown, in bytes.
const MOST_SHOWN: usize = 1_000_000;

/// The most of an error's message that is shown, in characters.
const MOST_SAID: usize = 2_000;

/// An example's name, what it is evaluated against, and the expression.
const EXAMPLES: [(&str, &str, &str); 6] = [
    (
        "Official name",
        "Patient/pat-001",
        "// The official name, given names first\nname.where(use = 'official')\n  .select(given.join(' ') + ' ' + family)",
    ),
    (
        "Older than 65",
        "Patient/pat-006",
        "// Born more than 65 years ago\nbirthDate < today() - 65 years",
    ),
    (
        "High blood pressure",
        SERVER,
        "// Who had a systolic pressure of 140 or more\nentry.resource.ofType(Observation)\n  .where(code.coding.exists(system = %loinc and code = '8480-6'))\n  .where(value.ofType(Quantity).value >= 140)\n  .subject.display\n  .distinct()",
    ),
    (
        "Active conditions",
        SERVER,
        "entry.resource.ofType(Condition)\n  .where(clinicalStatus.coding.code = 'active')\n  .code.text\n  .distinct()",
    ),
    (
        "Mean heart rate",
        SERVER,
        "/* The mean of every heart rate measured,\n   rounded to one decimal */\nentry.resource.ofType(Observation)\n  .where(code.coding.code = '8867-4')\n  .value.ofType(Quantity).value\n  .avg()\n  .round(1)",
    ),
    (
        "Patients by city",
        SERVER,
        "entry.resource.ofType(Patient)\n  .where(address.city = 'Troms\u{f8}')\n  .name.family",
    ),
];

/// The types whose resources are offered to evaluate against; the others are too many to choose from.
const SUBJECTS: [&str; 5] = ["Patient", "Practitioner", "Organization", "Condition", "Library"];

/// What is evaluated: the expression, the subject's key and the server's revision.
type Asked = (SharedString, String, usize);

pub struct Playground {
    pub expression: SharedString,
    /// The subject chosen, unless the address names another.
    pub chosen: String,
    pub editor: Entity<CodeEditorState>,
    result: Entity<CodeEditorState>,
    subject: Entity<CodeEditorState>,
    /// The expression last asked for and its subject, for while nothing is evaluated as typed.
    ran: Option<(SharedString, String)>,
    asked: Option<Asked>,
    pub answer: Answer,
    stop: Arc<AtomicBool>,
    working: Option<Task<()>>,
    /// The subject shown, at which revision, and its type.
    shown: Option<(String, usize)>,
    kind: String,
    reading: Option<Task<()>>,
    words: Rc<[CodeCompletion]>,
}

/// What an evaluation came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Answer {
    #[default]
    Nothing,
    Done {
        items: usize,
        ms: f64,
        /// The result is longer than what is shown of it.
        cut: bool,
    },
    Refused {
        message: SharedString,
        /// The line, from 1, and the column, from 0, where it stops reading.
        at: Option<(usize, usize)>,
    },
}

impl Answer {
    /// The items and the time they took: `3 items in 1.2 ms`.
    fn said(&self) -> Option<String> {
        match self {
            Self::Done { items, ms, cut } => {
                let end = if *cut { ", the first of it shown" } else { "" };
                Some(format!("{} in {ms:.1} ms{end}", count(*items, "item")))
            }
            _ => None,
        }
    }
}

impl Playground {
    pub fn new(window: &mut Window, cx: &mut Context<Fhir>) -> Self {
        let expression = SharedString::from(EXAMPLES[0].2);
        let editor = cx.new(|cx| CodeEditorState::new(expression.clone(), window, cx));
        cx.subscribe(&editor, |app, editor, event, cx| {
            match event {
                CodeEditorEvent::Change => app.playground.expression = editor.read(cx).text(cx),
                CodeEditorEvent::Run => app.evaluate_now(),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        Self {
            expression,
            chosen: EXAMPLES[0].1.to_owned(),
            editor,
            result: cx.new(|cx| CodeEditorState::new("", window, cx)),
            subject: cx.new(|cx| CodeEditorState::new("", window, cx)),
            ran: None,
            asked: None,
            answer: Answer::Nothing,
            stop: Arc::default(),
            working: None,
            shown: None,
            kind: String::new(),
            reading: None,
            words: Rc::new([]),
        }
    }

    pub fn write(&mut self, expression: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        self.expression = expression.into();
        let text = self.expression.clone();
        self.editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    }
}

impl Drop for Playground {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Fhir {
    fn subject_id(&self) -> String {
        match self.place() {
            crate::app::Place::FhirPath(Some(named)) => named,
            _ => self.playground.chosen.clone(),
        }
    }

    /// Evaluates the expression as it stands, where it is not evaluated as it is typed.
    pub fn evaluate_now(&mut self) {
        self.playground.ran = Some((self.playground.expression.clone(), self.subject_id()));
    }

    fn choose_subject(&mut self, key: &str) {
        self.playground.chosen = key.to_owned();
        self.go("fhirpath");
    }

    /// Has the page show the subject the address names, and evaluates what is to be.
    pub fn open_playground(&mut self, named: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let id = named.unwrap_or_else(|| self.playground.chosen.clone());
        let revision = self.backend.revision;
        let expression = match &self.playground.ran {
            _ if self.prefs.live => self.playground.expression.clone(),
            Some((expression, subject)) if *subject == id => expression.clone(),
            _ => SharedString::default(),
        };
        let asked = (expression, id.clone(), revision);
        let shown = (id.clone(), revision);
        let anew = self.playground.shown.as_ref() != Some(&shown);
        if !anew && self.playground.asked.as_ref() == Some(&asked) {
            return;
        }
        let held = self.held();
        let subject = if id == SERVER {
            Some(held.bundle.clone())
        } else {
            let row = held.rows.iter().find(|row| row.id == id);
            row.map(|row| Arc::new(row.resource.clone()))
        };
        if anew {
            let names = match subject.as_deref() {
                Some(_) if id == SERVER => {
                    let first = held.rows.iter().take(80).map(|row| row.resource.clone());
                    element_names(&Value::Array(first.collect()))
                }
                Some(subject) => element_names(subject),
                None => Vec::new(),
            };
            let words = functions().into_iter().chain(variables_offered()).chain(names);
            self.playground.words = words.map(offered).collect::<Vec<_>>().into();
            self.playground.kind = subject.as_deref().map(type_of).unwrap_or_default();
            self.playground.shown = Some(shown);
            let read = subject.clone();
            let text = cx
                .background_executor()
                .spawn(async move { read.map(|read| pretty(&read)) });
            self.playground.reading = Some(cx.spawn_in(window, async move |app, cx| {
                let text = text.await.unwrap_or_default();
                let shown = app.update_in(cx, |app, window, cx| {
                    let editor = app.playground.subject.clone();
                    editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
                    cx.notify();
                });
                shown.ok();
            }));
        }
        self.playground.asked = Some(asked.clone());
        self.playground.stop.store(true, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.playground.stop = stop.clone();
        let (at, zone, clock) = (now(cx), zone(cx), cx.background_executor().clone());
        let work = cx.background_executor().spawn(async move {
            let start = clock.now();
            let found = evaluate(&asked.0, subject.as_deref(), at, &zone, &stop);
            let ms = clock.now().duration_since(start).as_secs_f64() * 1000.0;
            answered(found, ms)
        });
        self.playground.working = Some(cx.spawn_in(window, async move |app, cx| {
            let (answer, text) = work.await;
            let told = app.update_in(cx, |app, window, cx| {
                app.playground.answer = answer;
                let editor = app.playground.result.clone();
                editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
                cx.notify();
            });
            told.ok();
        }));
    }

    pub fn playground_foot(&self) -> String {
        match &self.playground.answer {
            Answer::Refused { .. } => "The expression does not evaluate".to_owned(),
            answer => answer.said().unwrap_or_else(|| "Nothing evaluated yet".to_owned()),
        }
    }
}

/// An evaluation as the page shows it, and the text of its result.
fn answered(found: Evaluation, ms: f64) -> (Answer, String) {
    match found {
        Evaluation::Empty => (Answer::Nothing, String::new()),
        Evaluation::Done { value } => {
            let items = value.len();
            let mut text = pretty(&Value::Array(value));
            let cut = text.len() > MOST_SHOWN;
            if cut {
                let end = text.floor_char_boundary(MOST_SHOWN);
                text.truncate(text[..end].rfind('\n').unwrap_or(end));
            }
            (Answer::Done { items, ms, cut }, text)
        }
        Evaluation::Failed { message, line, column } => {
            let message = match message.char_indices().nth(MOST_SAID) {
                Some((end, _)) => format!("{}\u{2026}", &message[..end]),
                None => message,
            };
            let at = line.zip(column);
            let message = message.into();
            (Answer::Refused { message, at }, String::new())
        }
    }
}

/// The place an expression stops reading, marked, else its first line.
fn error_marks(answer: &Answer) -> Vec<CodeMark> {
    let Answer::Refused { message, at } = answer else {
        return Vec::new();
    };
    let place = match *at {
        Some((line, column)) => MarkPlace::Columns {
            line,
            from: column + 1,
            to: column + 2,
        },
        None => MarkPlace::Line(1),
    };
    vec![CodeMark::new(place, MarkTone::Error).message(message.clone())]
}

fn result(app: &Fhir) -> impl IntoElement + use<> {
    let page = &app.playground;
    let header = PaneHeader::new().title("Result");
    match &page.answer {
        Answer::Refused { message, at } => {
            let said = match at {
                Some((line, column)) => format!("Line {line}, column {}: {message}", column + 1),
                None => message.to_string(),
            };
            let banner = Banner::new("refused", said).tone(BannerTone::Critical);
            pane(header.meta(Some("Refused".into())), banner)
        }
        answer => {
            let editor = dressed(CodeEditor::new(&page.result, "Result"), &app.prefs)
                .language(CodeLanguage::Json)
                .variant(CodeVariant::Pane)
                .read_only(true)
                .folding(true)
                .placeholder(if app.prefs.live {
                    "Write an expression to see what it selects."
                } else {
                    "Press Evaluate or Mod-Enter."
                });
            pane(header.meta(answer.said().map(SharedString::from)), editor)
        }
    }
}

pub fn draw(app: &Fhir, hand: &Hand) -> impl IntoElement + use<> {
    let page = &app.playground;
    let id = app.subject_id();
    let examples = EXAMPLES.map(|(name, subject, expression)| {
        let show = hand.press(move |app, window, cx| {
            app.playground.write(expression, window, cx);
            app.choose_subject(subject);
            app.playground.ran = Some((expression.into(), subject.to_owned()));
        });
        MenuItem::action(name, show).into()
    });
    let examples = Menu::new("examples", examples)
        .align(Align::End)
        .trigger(|menu, _, cx| {
            Button::new("examples", "Examples")
                .icon(icons::BOOK_OPEN)
                .outline()
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        });
    let mut header = PageHeader::new("header", "FHIRPath")
        .description(
            "Write an expression and read what it selects, evaluated against a resource on the server or the whole \
             server as one Bundle.",
        )
        .action(examples);
    if !app.prefs.live {
        header = header.action(
            Button::new("evaluate", "Evaluate")
                .icon(icons::PLAY)
                .size(ControlSize::Sm)
                .on_click(hand.press(|app, _, _| app.evaluate_now())),
        );
    }
    let rows = app.backend.resources.rows();
    let whole = format!("The whole server, as a Bundle of {}", count(rows.len(), "resource"));
    let offered = rows
        .iter()
        .filter(|row| SUBJECTS.contains(&row.kind.as_str()) || row.id == id)
        .map(|row| SelectOption::new(row.id.clone(), format!("{}: {}", row.kind, title_of(&row.resource))));
    let subject = SelectField::new(
        "subject",
        "Evaluate against",
        [SelectOption::new(SERVER, whole)].into_iter().chain(offered),
    )
    .value(SharedString::from(id.clone()))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.choose_subject(to)));

    let how = if app.prefs.live {
        "Evaluated as typed"
    } else {
        "Mod-Enter evaluates"
    };
    let expression = dressed(CodeEditor::new(&page.editor, "FHIRPath expression"), &app.prefs)
        .language(CodeLanguage::Plugin(sokkel_gpui_fhir::FHIRPATH))
        .variant(CodeVariant::Pane)
        .completions(page.words.clone())
        .describe(|word, _| describe_word(word).map(Into::into))
        .marks(error_marks(&page.answer))
        .wrap(app.prefs.wrap)
        .bracket_colors(true);
    let expression = pane(PaneHeader::new().title("Expression").meta(Some(how.into())), expression);
    let written = SplitPane::new("fhirpath-expression", expression, result(app))
        .down()
        .default_share(0.5)
        .limits(0.2, 0.8);
    let title = if id == SERVER { "Bundle".to_owned() } else { id };
    let kind = (!page.kind.is_empty()).then(|| SharedString::from(page.kind.clone()));
    let read = dressed(CodeEditor::new(&page.subject, "Subject"), &app.prefs)
        .language(CodeLanguage::Json)
        .variant(CodeVariant::Pane)
        .read_only(true)
        .folding(true)
        .search(true);
    let split = SplitPane::new(
        "fhirpath-split",
        written,
        pane(PaneHeader::new().title(title).meta(kind), read),
    )
    .default_share(0.55)
    .limits(0.3, 0.75);
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_none().child(subject))
        .child(div().flex_1().min_h_0().child(split))
}

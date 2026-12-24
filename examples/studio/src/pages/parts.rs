//! What every editor's page draws with: a pane with its head, the editor's pane that pops out into
//! a window, and a run's log.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, IntoElement, SharedString, Window, div, prelude::*};
use sokkel_gpui::{
    ActiveLine, Button, CodeEditor, CodeEditorState, CodeSize, CodeVariant, ControlSize, LogLevel, LogLine, LogView,
    PaneHeader, WindowedPane, WindowedPaneButton, WindowedPlace, col, icons,
};

use crate::app::{Hand, Studio};
use crate::model::{Level, Prefs, Run, TextSize};

/// A head over what fills the rest.
pub fn pane(header: PaneHeader, content: impl IntoElement) -> gpui::Div {
    col()
        .size_full()
        .min_h_0()
        .child(header)
        .child(div().flex_1().min_h_0().child(content))
}

/// An editor dressed as the reader's settings say.
pub fn dressed(editor: CodeEditor, prefs: &Prefs) -> CodeEditor {
    editor
        .variant(CodeVariant::Pane)
        .wrap(prefs.wrap)
        .line_numbers(prefs.line_numbers)
        .size(match prefs.size {
            TextSize::Sm => CodeSize::Sm,
            TextSize::Md => CodeSize::Md,
            TextSize::Lg => CodeSize::Lg,
        })
        .bracket_colors(prefs.bracket_colors)
        .active_line(if prefs.line_wash {
            ActiveLine::Always
        } else {
            ActiveLine::Focused
        })
}

pub fn save_button(id: &str, dirty: bool, hand: &Hand) -> Button {
    let id = id.to_owned();
    Button::new("save", "Save")
        .icon(icons::SAVE)
        .size(ControlSize::Sm)
        .ghost()
        .disabled(!dirty)
        .on_click(hand.press(move |app, _, cx| app.save(&id, cx)))
}

/// The file's editor under its name and its actions. It opens into a window over the page, whose
/// own editor goes on in the same document, with `reference` beside it, while the page follows each
/// edit.
pub fn editor_pane(
    app: &Studio,
    dress: impl Fn(&Entity<CodeEditorState>) -> CodeEditor + 'static,
    actions: impl Fn() -> Vec<AnyElement> + 'static,
    reference: Option<AnyElement>,
    hand: &Hand,
    cx: &Context<Studio>,
) -> Option<WindowedPane> {
    let desk = app.desk.as_ref()?;
    let name = SharedString::from(app.backend.file(&desk.id)?.name.clone());
    let saved = if app.dirty(cx).contains(&desk.id) {
        "Unsaved changes"
    } else {
        "Saved"
    };
    let (editor, popped) = (desk.editor.clone(), desk.popped.clone());
    let title = name.clone();
    let content = move |place: WindowedPlace, _: &mut Window, _: &mut App| {
        let editor = match (place, &popped) {
            (WindowedPlace::Window, Some(popped)) => popped,
            _ => &editor,
        };
        let header = PaneHeader::new().title(title.clone()).meta(Some(saved.into()));
        let header = actions().into_iter().fold(header, PaneHeader::action);
        let header = header.action(WindowedPaneButton::new().size(ControlSize::Sm).label("Pop out"));
        pane(header, dress(editor))
    };
    let pane = WindowedPane::new("editor", name, content)
        .own_button()
        .keep_pane()
        .open(desk.popped.is_some())
        .on_open_change(hand.hear(|app, open: &bool, window, cx| app.pop_out(*open, window, cx)));
    Some(match reference {
        Some(reference) => pane.aside(reference),
        None => pane,
    })
}

/// Seconds from the run's start, as the log's lines are timed: +1.204s.
fn offset(ms: i64) -> String {
    format!("+{}.{:03}s", ms / 1000, ms % 1000)
}

/// A run's log, shown by level and searched from its bar.
pub fn run_log(app: &Studio, run: &Run, hand: &Hand) -> LogView {
    let lines = run.log.iter().map(|line| {
        let said = LogLine::new(line.text.clone())
            .at(offset(line.at))
            .level(match line.level {
                Level::Info => LogLevel::Info,
                Level::Warn => LogLevel::Warning,
                Level::Error => LogLevel::Error,
            });
        match &line.step {
            Some(step) => said.source(step.clone()),
            None => said.source("run").plain_source(),
        }
    });
    let prefs = &app.backend.prefs;
    let log = LogView::new(SharedString::from(format!("log-{}", run.id)), Rc::new(lines.collect()))
        .follow(true)
        .unframed()
        .search(&app.log_search)
        .filter()
        .hidden(app.log_hidden.iter().copied())
        .on_levels(hand.hear(|app, hidden: &Vec<LogLevel>, _, _| app.log_hidden.clone_from(hidden)));
    let log = if prefs.wrap { log.wrap() } else { log };
    if prefs.line_numbers { log } else { log.unnumbered() }
}

//! A query: SQL over the simulated tables, its rows in a table under it and a refusal marked where
//! it is.

use std::rc::Rc;

use gpui::{Context, IntoElement, SharedString, div, prelude::*};
use sokkel_gpui::{
    Banner, BannerTone, Button, CodeCompletion, CodeEditor, CodeLanguage, CompletionKind, ControlSize, PaletteCommand,
    PaletteGroup, PaneHeader, ShellCommands, SplitPane, icons,
};

use super::parts::{dressed, editor_pane, pane, save_button};
use super::results::table;
use crate::app::{Hand, Studio};
use crate::desk::{Outcome, QueryBench};
use crate::model::{WorkFile, counted, say_duration};
use crate::sql::Table;

/// The table and column names a query completes from, each with what it holds.
fn table_words(tables: &[Table]) -> Vec<CodeCompletion> {
    let word = |label: &str, detail: String, docs: &str, kind| {
        CodeCompletion::new(label.to_owned())
            .detail(detail)
            .info(docs.to_owned())
            .kind(kind)
    };
    let mut columns: Vec<(&str, String, &str)> = Vec::new();
    for table in tables {
        for column in &table.columns {
            match columns.iter_mut().find(|(name, ..)| *name == column.name) {
                // a name of several tables says the first and the last of them
                Some((_, detail, docs)) => {
                    let first = detail.split([',', ' ']).next().unwrap_or_default();
                    *detail = format!("{first} and {}", table.name);
                    *docs = &column.description;
                }
                None => {
                    let detail = format!("{}, {}", table.name, column.kind.name());
                    columns.push((&column.name, detail, &column.description));
                }
            }
        }
    }
    let named = tables.iter().map(|table| {
        word(
            &table.name,
            "table".to_owned(),
            &table.description,
            CompletionKind::Type,
        )
    });
    let held = columns
        .into_iter()
        .map(|(name, detail, docs)| word(name, detail, docs, CompletionKind::Property));
    named.chain(held).collect()
}

/// What a word of a query is: a table, or a column of some.
fn describe(tables: &[Table], word: &str) -> Option<SharedString> {
    let word = word.to_lowercase();
    if let Some(table) = tables.iter().find(|table| table.name == word) {
        let rows = counted(table.rows.len() as f64, "row", None);
        return Some(format!("{}: {} {rows}.", table.name, table.description).into());
    }
    let owners = tables.iter().filter_map(|table| {
        let column = table.columns.iter().find(|column| column.name == word)?;
        Some(format!("{}.{word}: {}", table.name, column.description))
    });
    let owners: Vec<String> = owners.collect();
    (!owners.is_empty()).then(|| owners.join("\n").into())
}

fn results(bench: &QueryBench) -> impl IntoElement + use<> {
    let header = PaneHeader::new().title("Results");
    match &bench.outcome {
        Outcome::Done { columns, rows, ms } => {
            let rows_said = counted(rows.len() as f64, "row", None);
            let header = header.meta(Some(format!("{rows_said} in {}", say_duration(*ms)).into()));
            let id = SharedString::from(format!("results-{}", bench.ran));
            let rows = table(id, "Results".into(), columns, rows.clone()).empty("The query found no rows.");
            pane(header, rows)
        }
        Outcome::Refused { message, .. } => pane(
            header.meta(Some("Refused".into())),
            Banner::new("refused", message.clone()).tone(BannerTone::Critical),
        ),
    }
}

pub fn draw(
    app: &Studio,
    bench: &QueryBench,
    file: &WorkFile,
    hand: &Hand,
    cx: &Context<Studio>,
) -> Option<impl IntoElement + use<>> {
    let tables = app.tables();
    let words: Rc<[CodeCompletion]> = table_words(&tables).into();
    let marks = match &bench.outcome {
        Outcome::Refused { mark, .. } => vec![mark.clone()],
        Outcome::Done { .. } => Vec::new(),
    };
    let (name, prefs) = (SharedString::from(file.name.clone()), app.backend.prefs.clone());
    let dress = move |state: &_| {
        let tables = tables.clone();
        dressed(CodeEditor::new(state, name.clone()), &prefs)
            .language(CodeLanguage::Sql)
            .completions(words.clone())
            .describe(move |word, _| describe(&tables, word))
            .marks(marks.clone())
            .search(true)
    };
    let (dirty, id, acts) = (app.dirty(cx).contains(&file.id), file.id.clone(), hand.clone());
    let actions = move || {
        let run = Button::new("run", "Run")
            .icon(icons::PLAY)
            .size(ControlSize::Sm)
            .on_click(acts.press(Studio::run_shown));
        vec![
            save_button(&id, dirty, &acts).into_any_element(),
            run.into_any_element(),
        ]
    };
    let commands = [
        PaletteCommand::new("query-run", "Run the query", hand.act(Studio::run_shown))
            .icon(icons::PLAY)
            .keys("mod-enter"),
        PaletteCommand::new(
            "query-pop",
            "Pop out the editor",
            hand.act(|app, window, cx| app.pop_out(true, window, cx)),
        )
        .icon(icons::MAXIMIZE_2),
    ];
    let editor = editor_pane(app, dress, actions, None, hand, cx)?;
    let split = SplitPane::new("studio-query", editor, results(bench))
        .down()
        .default_share(0.45)
        .limits(0.2, 0.8);
    Some(
        div()
            .size_full()
            .child(ShellCommands(vec![PaletteGroup::new(file.name.clone(), commands)]))
            .child(split),
    )
}

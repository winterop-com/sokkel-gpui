//! A JSON Schema: edited against its own schema, beside a value tried against it as it stands, so
//! each edit shows what it lets through.

use gpui::{Context, IntoElement, SharedString, div, prelude::*};
use sokkel_gpui::{
    Chip, CodeEditor, CodeLanguage, CodeProblem, MarkPlace, MarkTone, PaletteCommand, PaletteGroup, PaneHeader,
    PaneTab, PaneTabs, PaneTabsSize, ShellCommands, Side, SplitPane, icons, json_schema_2020_12,
};

use super::parts::{dressed, editor_pane, pane, save_button};
use super::problems;
use crate::app::{Hand, Studio};
use crate::desk::Bench;
use crate::model::WorkFile;

pub fn draw(app: &mut Studio, file: &WorkFile, hand: &Hand, cx: &Context<Studio>) -> Option<impl IntoElement + use<>> {
    let desk = app.desk.as_mut()?;
    let text = desk.doc.read(cx).text();
    let found = desk.editor.read(cx).problems();
    let Bench::Schema(bench) = &mut desk.bench else {
        return None;
    };
    let schema = bench.schema(&text, cx);
    let refused = bench.tried.read(cx).problems();
    let (tried, below) = (bench.tried.clone(), bench.below.clone());

    let (name, prefs) = (SharedString::from(file.name.clone()), app.backend.prefs.clone());
    let dress = {
        let (name, prefs) = (name.clone(), prefs.clone());
        move |state: &_| {
            dressed(CodeEditor::new(state, name.clone()), &prefs)
                .language(CodeLanguage::Json)
                .schema(json_schema_2020_12())
                .folding(prefs.folding)
                .indent_guides(prefs.indent_guides)
                .search(true)
        }
    };
    let dirty = app.dirty(cx).contains(&file.id);
    let (id, acts) = (file.id.clone(), hand.clone());
    let actions = move || vec![save_button(&id, dirty, &acts).into_any_element()];
    let editor = editor_pane(app, dress, actions, None, hand, cx)?;

    let ready = schema.is_some();
    let (status, verdict) = if !ready {
        ("skipped", "Schema not ready")
    } else if refused.iter().any(|problem| problem.tone == MarkTone::Error) {
        ("failed", "Refused")
    } else {
        ("succeeded", "Passes")
    };
    let verdict = Chip::status("verdict", status, cx).no_dot().label(verdict);
    let header = PaneHeader::new().title("Try a value").chip(verdict.into_any_element());
    let value = dressed(CodeEditor::new(&tried, format!("A value tried against {name}")), &prefs)
        .language(CodeLanguage::Json)
        .schema(schema);

    let passes = if ready {
        "The value passes the schema."
    } else {
        "Fix the schema first; the value is tried once it is valid."
    };
    let to_value = |app: &mut Studio, problem: &CodeProblem, window: &mut _, cx: &mut Context<Studio>| {
        if let Some(Bench::Schema(bench)) = app.desk.as_ref().map(|desk| &desk.bench) {
            let place = MarkPlace::Range(problem.range.clone());
            bench.tried.update(cx, |tried, cx| tried.reveal(&place, window, cx));
        }
    };
    let to_schema = |app: &mut Studio, problem: &CodeProblem, window: &mut _, cx: &mut Context<Studio>| {
        app.reveal(&MarkPlace::Range(problem.range.clone()), window, cx);
    };
    let counts = (refused.len(), found.len());
    let tabs = [
        PaneTab::new("value", "Value problems")
            .count(counts.0)
            .content(problems::draw("value-problems", refused, passes, to_value, hand)),
        PaneTab::new("schema", "Schema problems")
            .count(counts.1)
            .content(problems::draw(
                "schema-problems",
                found,
                "The schema is valid JSON Schema 2020-12.",
                to_schema,
                hand,
            )),
    ];
    let tabs = PaneTabs::new("below", tabs)
        .value(below)
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(Bench::Schema(bench)) = app.desk.as_mut().map(|desk| &mut desk.bench) {
                bench.below = to.clone();
            }
        }))
        .side(Side::Bottom)
        .size(PaneTabsSize::Sm)
        .label("Problems");
    let side = SplitPane::new("studio-schema-side", pane(header, value), tabs)
        .down()
        .default_share(0.55);

    let reverted = file.id.clone();
    let revert = PaletteCommand::new(
        "schema-revert",
        "Revert to the saved schema",
        hand.act(move |app, _, cx| app.revert(&reverted, cx)),
    )
    .icon(icons::ROTATE_CCW);
    let commands = [
        PaletteCommand::new(
            "schema-pop",
            "Pop out the editor",
            hand.act(|app, window, cx| app.pop_out(true, window, cx)),
        )
        .icon(icons::MAXIMIZE_2),
        if dirty {
            revert
        } else {
            revert.reason(Some("No changes to revert.".into()))
        },
    ];
    let split = SplitPane::new("studio-schema", editor, side)
        .default_share(0.55)
        .limits(0.3, 0.75);
    Some(
        div()
            .size_full()
            .child(ShellCommands(vec![PaletteGroup::new(name, commands)]))
            .child(split),
    )
}

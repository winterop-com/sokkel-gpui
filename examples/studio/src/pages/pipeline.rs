//! A pipeline: its YAML checked as it is typed, its steps on a graph that writes into the YAML, the
//! chosen step's settings, what is wrong, and a run with its graph and its log.

use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::{
    Button, Chip, CodeCompletion, CodeEditor, CodeLanguage, CodeMark, CodeProblem, CompletionKind, ControlSize,
    DescriptionList, Empty, Fact, FactLayout, MarkPlace, MarkTone, PaletteCommand, PaletteGroup, PaneHeader, PaneTab,
    PaneTabs, PaneTabsSize, Section, Segment, Segmented, ShellCommands, Side, SplitPane, SplitSide, col, icons,
};
use sokkel_gpui_graph::{GraphNodeWords as _, GraphOptioned as _, HistoryKey, RunGraph, RunStep, history_key};

use super::parts::{dressed, editor_pane, pane, run_log, save_button};
use super::{canvas, problems, step};
use crate::app::{Hand, Studio};
use crate::desk::{Below, GraphShows, step_issues};
use crate::model::{PipelineView, Run, WorkFile, counted};
use crate::pipeline::{
    Completion, Pipeline, RUN_FIELDS, STEP_FIELDS, STEP_KINDS, Tone, describe_word, holds_reference, kind_docs,
    pipeline_schema, reference_words,
};

const VIEWS: [(PipelineView, &str); 3] = [
    (PipelineView::Text, "Text"),
    (PipelineView::Split, "Both"),
    (PipelineView::Graph, "Graph"),
];

/// What a pipeline is written with: the kinds of step, and what a reference can name.
fn reference() -> impl IntoElement {
    let list = |facts: Vec<Fact>| DescriptionList::new(facts).layout(FactLayout::Stacked);
    let named = |fields: &[(&'static str, &'static str)]| {
        let facts = fields.iter().map(|(term, value)| Fact::new(*term, *value));
        list(facts.collect())
    };
    let kinds = STEP_KINDS.map(|kind| Fact::new(kind, kind_docs(kind).unwrap_or_default()));
    col()
        .gap(px(24.0))
        .child(Section::new("kinds", "Step kinds").flat().child(list(kinds.into())))
        .child(
            Section::new("step-fields", "Step fields")
                .flat()
                .description("Named as ${steps.<id>.<field>}.")
                .child(named(&STEP_FIELDS)),
        )
        .child(
            Section::new("run-fields", "Run fields")
                .flat()
                .description("Named as ${run.<field>}.")
                .child(named(&RUN_FIELDS)),
        )
}

fn completion(word: Completion) -> CodeCompletion {
    let kind = match word.kind {
        "keyword" => CompletionKind::Keyword,
        "variable" => CompletionKind::Variable,
        "function" => CompletionKind::Function,
        _ => CompletionKind::Property,
    };
    let offered = CodeCompletion::new(word.label).detail(word.detail).kind(kind);
    match word.docs {
        Some(docs) => offered.info(docs),
        None => offered,
    }
}

/// What the app checks beside the schema, and the line the last run failed on while its step is
/// still there.
fn marks(pipeline: &Pipeline, text: &str, latest: Option<&Run>) -> Vec<CodeMark> {
    let own = pipeline.marks.iter().map(|mark| {
        let tone = match mark.tone {
            Tone::Error => MarkTone::Error,
            Tone::Warning => MarkTone::Warning,
        };
        CodeMark::new(MarkPlace::Range(mark.from..mark.to), tone).message(mark.message.clone())
    });
    let failed = latest.and_then(|run| run.failed.as_ref());
    let failed = failed.and_then(|failed| pipeline.steps.iter().find(|step| step.id == failed.step));
    let failed = failed.map(|step| {
        let line = text[..step.from].split('\n').count();
        CodeMark::new(MarkPlace::Line(line), MarkTone::Error)
    });
    own.chain(failed).collect()
}

/// A run's steps, each as far as it got.
pub fn run_graph(run: &Run, selected: Option<SharedString>) -> RunGraph {
    let steps = run.steps.iter().map(|step| {
        RunStep::new(step.id.clone(), step.state.name())
            .kind(step.kind.clone())
            .needs(step.needs.iter().cloned())
            .duration_ms(step.duration_ms.map(|ms| ms as f64))
    });
    RunGraph::new("run-graph", steps).selected(selected)
}

/// What stops a pipeline from running.
fn run_reason(pipeline: &Pipeline, problems: &[CodeProblem]) -> Option<SharedString> {
    let errors = problems
        .iter()
        .filter(|problem| problem.tone == MarkTone::Error)
        .count();
    if errors > 0 {
        return Some(format!("Fix the {} first.", counted(errors as f64, "error", None)).into());
    }
    pipeline.broken.then(|| "The YAML does not read.".into())
}

fn view_switch(view: PipelineView, hand: &Hand) -> Segmented {
    let now = VIEWS.iter().find(|(one, _)| *one == view);
    Segmented::new("view", "Edit as", VIEWS.map(|(_, label)| Segment::from(label)))
        .value(now.map(|(_, label)| SharedString::from(*label)))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            if let Some((view, _)) = VIEWS.iter().find(|(_, label)| to == label) {
                app.set_prefs(cx, |prefs| prefs.pipeline_view = *view);
            }
        }))
}

fn graph_switch(graph: GraphShows, ran: bool, hand: &Hand) -> Segmented {
    let last = Segment::new("run", "Last run").disabled(!ran);
    let last = if ran { last } else { last.hint("Not run yet") };
    let now = match graph {
        GraphShows::Steps => "steps",
        GraphShows::Run => "run",
    };
    Segmented::new("graph", "Show", [Segment::new("steps", "Steps"), last])
        .value(SharedString::from(now))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(bench) = app.pipeline_bench() {
                bench.graph = if to == "run" {
                    GraphShows::Run
                } else {
                    GraphShows::Steps
                };
            }
        }))
}

/// Run, or Cancel while a run goes on.
fn run_button(going: Option<String>, reason: Option<SharedString>, hand: &Hand) -> Button {
    match going {
        Some(run) => Button::new("cancel", "Cancel")
            .icon(icons::SQUARE)
            .outline()
            .size(ControlSize::Sm)
            .on_click(hand.press(move |app, _, cx| app.cancel(&run, cx))),
        None => Button::new("run", "Run")
            .icon(icons::PLAY)
            .size(ControlSize::Sm)
            .reason(reason)
            .on_click(hand.press(Studio::run_shown)),
    }
}

fn commands(
    file: &WorkFile,
    view: PipelineView,
    latest: Option<&Run>,
    reason: Option<SharedString>,
    hand: &Hand,
) -> PaletteGroup {
    let going = latest.filter(|run| run.is_going()).map(|run| run.id.clone());
    let run = match going {
        Some(run) => PaletteCommand::new(
            "pipeline-cancel",
            "Cancel the run",
            hand.act(move |app, _, cx| app.cancel(&run, cx)),
        )
        .icon(icons::SQUARE),
        None => {
            let run = PaletteCommand::new("pipeline-run", "Run", hand.act(Studio::run_shown))
                .icon(icons::PLAY)
                .keys("mod-enter");
            match reason {
                Some(reason) => run.reason(Some(reason)),
                None => run,
            }
        }
    };
    let pop = PaletteCommand::new(
        "pipeline-pop",
        "Pop out the editor",
        hand.act(|app, window, cx| app.pop_out(true, window, cx)),
    )
    .icon(icons::MAXIMIZE_2);
    let edit = |id: &'static str, label: &'static str, icon, to: PipelineView| {
        let put = hand.act(move |app, _, cx| app.set_prefs(cx, |prefs| prefs.pipeline_view = to));
        let command = PaletteCommand::new(id, label, put).icon(icon);
        if view == to { command.disabled(true) } else { command }
    };
    let last = latest.map(|run| {
        let go = hand.go(format!("runs/{}", run.id));
        PaletteCommand::new("pipeline-last", format!("Open run {}", run.number), go).icon(icons::HISTORY)
    });
    let own = [
        run,
        pop,
        edit("pipeline-text", "Edit as text", icons::FILE_TEXT, PipelineView::Text),
        edit(
            "pipeline-split",
            "Edit as text and graph",
            icons::COLUMNS_2,
            PipelineView::Split,
        ),
        edit(
            "pipeline-graph",
            "Edit on the graph",
            icons::WORKFLOW,
            PipelineView::Graph,
        ),
    ];
    PaletteGroup::new(file.name.clone(), own.into_iter().chain(last).collect::<Vec<_>>())
}

/// The settings of the step chosen, the problems and the last run's log, a tab each.
#[allow(clippy::too_many_arguments)]
fn under(
    app: &mut Studio,
    pipeline: &Pipeline,
    problems: Rc<[CodeProblem]>,
    latest: Option<&Run>,
    view: PipelineView,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Studio>,
) -> Option<PaneTabs> {
    // a step is chosen on the graph, so the text alone has no step to set
    let settable = view != PipelineView::Text;
    let below = match app.pipeline_bench()?.below {
        Below::Step if !settable => Below::Problems,
        Below::Log if latest.is_none() => Below::Problems,
        below => below,
    };
    let count = problems.len();
    let reveal = |app: &mut Studio, problem: &CodeProblem, window: &mut Window, cx: &mut Context<Studio>| {
        // on the graph alone, a problem chooses the step it is in
        let alone = app.backend.prefs.pipeline_view == PipelineView::Graph;
        let text = app.desk.as_ref().map(|desk| desk.doc.read(cx).text());
        let step = app.pipeline_bench().zip(text).and_then(|(bench, text)| {
            let pipeline = bench.pipeline(&text);
            let step = pipeline
                .steps
                .iter()
                .find(|step| (step.from..step.to).contains(&problem.range.start))?;
            Some(SharedString::from(step.id.clone()))
        });
        match step.filter(|_| alone) {
            Some(step) => app.choose(Some(step), cx),
            None => app.reveal(&MarkPlace::Range(problem.range.clone()), window, cx),
        }
    };
    let list = problems::draw(
        "problems",
        problems,
        "No problems: the pipeline is ready to run.",
        reveal,
        hand,
    );
    let step = settable.then(|| {
        let held = app.pipeline_bench().and_then(|bench| bench.step.take());
        let drawn = step::draw(pipeline, held.as_ref(), window, cx);
        if let Some(bench) = app.pipeline_bench() {
            bench.step = held;
        }
        PaneTab::new("step", "Step").content(drawn)
    });
    let log = PaneTab::new("log", "Log");
    let log = match latest {
        None => log.disabled(true).hint("Not run yet"),
        Some(run) => {
            let meta = match &run.failed {
                Some(failed) => Some(format!("Failed at {}: {}", failed.step, failed.reason).into()),
                None => run.draft.then(|| "Run from unsaved changes".into()),
            };
            let header = PaneHeader::new().title(format!("Run {}", run.number)).meta(meta);
            log.content(pane(header, run_log(app, run, hand)))
        }
    };
    let list = PaneTab::new("problems", "Problems").count(count).content(list);
    let tabs = PaneTabs::new("below", step.into_iter().chain([list, log]))
        .value(SharedString::from(match below {
            Below::Step => "step",
            Below::Problems => "problems",
            Below::Log => "log",
        }))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(bench) = app.pipeline_bench() {
                bench.below = match to.as_ref() {
                    "step" => Below::Step,
                    "log" => Below::Log,
                    _ => Below::Problems,
                };
            }
        }))
        .side(Side::Bottom)
        .size(PaneTabsSize::Sm)
        .label("Show");
    Some(match latest {
        Some(run) => {
            let go = hand.go(format!("runs/{}", run.id));
            tabs.end(
                Button::new("open-run", "Open run")
                    .icon(icons::HISTORY)
                    .size(ControlSize::Xs)
                    .ghost()
                    .on_click(move |_, window, cx| go(window, cx)),
            )
        }
        None => tabs,
    })
}

pub fn draw(
    app: &mut Studio,
    file: &WorkFile,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Studio>,
) -> Option<impl IntoElement + use<>> {
    app.follow_step(window, cx);
    let desk = app.desk.as_ref()?;
    let text = desk.doc.read(cx).text();
    let problems = desk.editor.read(cx).problems();
    let latest = app.backend.latest_of(&file.id).cloned();
    let view = app.backend.prefs.pipeline_view;
    let bench = app.pipeline_bench()?;
    let pipeline = bench.pipeline(&text);
    let (graph, selected) = (bench.graph, bench.selected.clone());
    let issues = step_issues(&pipeline, &problems);
    let reason = run_reason(&pipeline, &problems);
    let going = latest.as_ref().filter(|run| run.is_going()).map(|run| run.id.clone());
    let dirty = app.dirty(cx).contains(&file.id);

    let (id, acts) = (file.id.clone(), hand.clone());
    let (held, why) = (going.clone(), reason.clone());
    let actions = Rc::new(move || -> Vec<AnyElement> {
        vec![
            view_switch(view, &acts).into_any_element(),
            save_button(&id, dirty, &acts).into_any_element(),
            run_button(held.clone(), why.clone(), &acts).into_any_element(),
        ]
    });

    let (name, prefs) = (SharedString::from(file.name.clone()), app.backend.prefs.clone());
    let schema = Rc::new(pipeline_schema().clone());
    let words: Rc<[CodeCompletion]> = reference_words(&pipeline).into_iter().map(completion).collect();
    let marked = marks(&pipeline, &text, latest.as_ref());
    let known = pipeline.clone();
    let dress = move |state: &_| {
        let known = known.clone();
        dressed(CodeEditor::new(state, name.clone()), &prefs)
            .language(CodeLanguage::Yaml)
            .schema(schema.clone())
            .deferred(|value: &Value| holds_reference(value))
            .marks(marked.clone())
            .completions(words.clone())
            .describe(move |word, _| describe_word(&known, word).map(Into::into))
            .folding(prefs.folding)
            .indent_guides(prefs.indent_guides)
            .search(true)
    };
    let dressed_actions = actions.clone();
    let editor = editor_pane(
        app,
        dress,
        move || dressed_actions(),
        Some(reference().into_any_element()),
        hand,
        cx,
    )?;

    let ran = latest.as_ref().filter(|_| graph == GraphShows::Run);
    let header = PaneHeader::new().title("Steps");
    let header = match ran {
        Some(run) => {
            let state = run.state.name();
            let chip = Chip::status("last", state, cx)
                .no_dot()
                .label(format!("Run {} {state}", run.number));
            header.chip(chip.into_any_element())
        }
        None => header.meta(Some(counted(pipeline.steps.len() as f64, "step", None).into())),
    };
    let header = header.action(graph_switch(graph, latest.is_some(), hand));
    let header = if view == PipelineView::Graph {
        actions().into_iter().fold(header, PaneHeader::action)
    } else {
        header
    };
    let steps = if pipeline.broken {
        Empty::new("broken", "The YAML does not read")
            .description("The steps show again once the problem marked in the editor is fixed.")
            .into_any_element()
    } else if let Some(run) = ran {
        run_graph(run, selected)
            .on_select(hand.hear(|app, step: &Option<SharedString>, _, _| {
                if let Some(bench) = app.pipeline_bench() {
                    bench.selected = step.clone();
                }
            }))
            .into_any_element()
    } else {
        // undo and redo pressed on the graph are the text's own
        let turn = hand.clone();
        div()
            .size_full()
            .on_key_down(move |event, window, cx| {
                if let Some(key) = history_key(&event.keystroke) {
                    let redo = key == HistoryKey::Redo;
                    turn.act(move |app, _, cx| app.turn_back(redo, cx))(window, cx);
                    cx.stop_propagation();
                }
            })
            .children(canvas::canvas(app, &pipeline, &issues, hand, cx))
            .into_any_element()
    };
    let below = under(app, &pipeline, problems, latest.as_ref(), view, hand, window, cx)?;
    let side = SplitPane::new("studio-pipeline-side", pane(header, steps), below)
        .down()
        .default_share(0.6)
        .only((view == PipelineView::Text).then_some(SplitSide::Second));
    let split = SplitPane::new("studio-pipeline", editor, side)
        .default_share(0.55)
        .limits(0.3, 0.75)
        .only((view == PipelineView::Graph).then_some(SplitSide::Second));
    Some(
        div()
            .size_full()
            .child(ShellCommands(vec![commands(file, view, latest.as_ref(), reason, hand)]))
            .child(split),
    )
}

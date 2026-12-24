//! The runs started in the studio, and one of them with its steps and its log.

use gpui::{App, Context, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ControlSize, Empty, LogLine, MetaLine, PageHeader, PaletteCommand, PaletteGroup,
    PaneHeader, Problem, SearchField, ShellCommands, ShellPage, SplitPane, StackPlace, Table, icons, zone,
};
use sokkel_gpui_graph::GraphOptioned as _;
use tidevann_shared::Demo as _;

use super::parts::{pane, run_log};
use super::pipeline::run_graph;
use crate::app::{Hand, Studio};
use crate::model::{FileKind, Run, clock, counted, say_duration};

/// Why a run's pipeline cannot be opened or run.
const DELETED: &str = "The pipeline was deleted.";

fn took(run: &Run) -> String {
    match run.finished {
        Some(finished) => say_duration((finished - run.started) as f64),
        None => "running".to_owned(),
    }
}

fn columns(now: i64, cx: &App) -> [Column<Run>; 8] {
    let zone = zone(cx);
    let failed = |run: &Run| run.failed.as_ref().map_or(String::new(), |failed| failed.step.clone());
    [
        Column::new("number", "Run", |run: &Run| Cell::text(run.number.to_string()))
            .width(px(80.0))
            .sort(|run: &Run| run.number as f64),
        Column::new("pipeline", "Pipeline", |run: &Run| Cell::text(run.pipeline.clone()))
            .share(px(160.0), 1.0)
            .stack(StackPlace::Primary)
            .sort(|run: &Run| SharedString::from(run.pipeline.clone())),
        Column::new("project", "Project", |run: &Run| Cell::text(run.project.name()))
            .width(px(112.0))
            .stack(StackPlace::Secondary)
            .sort(|run: &Run| SharedString::from(run.project.name())),
        Column::drawn("state", "State", |run: &Run, _, cx| {
            Cell::element(Chip::status(SharedString::from(format!("state-{}", run.id)), run.state.name(), cx).no_dot())
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary)
        .sort(|run: &Run| SharedString::from(run.state.name())),
        Column::new("failed", "Failed at", move |run: &Run| Cell::text(failed(run)))
            .width(px(112.0))
            .stack(StackPlace::Secondary)
            .sort(move |run: &Run| SharedString::from(failed(run))),
        Column::new("started", "Started", move |run: &Run| {
            Cell::text(clock(run.started, &zone))
        })
        .width(px(96.0))
        .end()
        .sort(|run: &Run| run.started as f64),
        Column::new("took", "Took", |run: &Run| Cell::text(took(run)))
            .width(px(96.0))
            .end()
            .sort(move |run: &Run| (run.finished.unwrap_or(now) - run.started) as f64),
        Column::new("draft", "From", |run: &Run| {
            Cell::text(if run.draft { "unsaved" } else { "saved" })
        })
        .width(px(112.0))
        .stack(StackPlace::Secondary),
    ]
}

/// Every run started in the studio, newest first; a running one moves as it goes.
pub fn draw(app: &Studio, hand: &Hand, cx: &Context<Studio>) -> impl IntoElement + use<> {
    let runs = app.backend.runs_newest();
    let header = PageHeader::new("header", "Runs")
        .count(runs.len().to_string())
        .description("The pipelines run from the studio, each with its steps and its log.");
    if runs.is_empty() {
        let empty = Empty::new("no-runs", "No runs yet")
            .description("Open a pipeline and press Run, or Cmd/Ctrl+Enter in its editor.");
        let mut files = app.backend.files.iter();
        let first = files.find(|file| file.kind == FileKind::Pipeline).map(|file| {
            let id = file.id.clone();
            Button::new("first", format!("Open {}", file.name))
                .icon(icons::FILE_CODE)
                .outline()
                .size(ControlSize::Sm)
                .on_click(hand.press(move |app, _, _| app.open(&id)))
        });
        let empty = match first {
            Some(first) => empty.action(first),
            None => empty,
        };
        return ShellPage::new().fill().child(header).child(empty);
    }
    let typed = app.run_search.read(cx).value().trim().to_lowercase();
    let holds = |run: &&Run| {
        let failed = run.failed.as_ref().map_or("", |failed| failed.step.as_str());
        let words = format!("{} {} {} {failed}", run.pipeline, run.project.name(), run.state.name());
        words.contains(&typed)
    };
    let shown: Vec<Run> = runs.into_iter().filter(holds).cloned().collect();
    let table = Table::new(
        "runs",
        "Runs",
        shown,
        |run: &Run| SharedString::from(run.id.clone()),
        columns(app.moment(cx), cx),
    )
    .named(|run: &Run| format!("Run {}", run.number))
    .search(SearchField::new(&app.run_search).placeholder("Search"))
    .on_open(hand.hear(|app, run: &Run, _, _| app.go(&format!("runs/{}", run.id))))
    .row_words(|count| counted(count as f64, "run", None))
    .empty("No run matches.")
    .min_width(Some(px(704.0)))
    .fill();
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}

impl Studio {
    /// Runs a run's pipeline again, and shows the new run.
    fn run_again(&mut self, file: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(made) = self.run(file, window, cx) {
            self.go(&format!("runs/{}", made.id));
        }
    }
}

fn commands(run: &Run, file: Option<String>, hand: &Hand) -> PaletteGroup {
    let known = |command: PaletteCommand| {
        if file.is_none() {
            command.reason(Some(DELETED.into()))
        } else {
            command
        }
    };
    let (id, opened) = (run.id.clone(), file.clone().unwrap_or_default());
    let ran = opened.clone();
    let act = if run.is_going() {
        let cancel = hand.act(move |app, _, cx| app.cancel(&id, cx));
        PaletteCommand::new("run-cancel", "Cancel this run", cancel).icon(icons::SQUARE)
    } else {
        let again = hand.act(move |app, window, cx| app.run_again(&ran, window, cx));
        known(PaletteCommand::new("run-again", "Run the pipeline again", again).icon(icons::PLAY))
    };
    let open = hand.act(move |app, _, _| app.open(&opened));
    let open = PaletteCommand::new("run-file", "Open the pipeline", open).icon(icons::FILE_CODE);
    PaletteGroup::new(format!("Run {}", run.number), [act, known(open)])
}

/// One run: how it stands, its steps as a graph and its log.
pub fn one(app: &Studio, id: &str, hand: &Hand, cx: &Context<Studio>) -> impl IntoElement + use<> {
    let Some(run) = app.backend.runs.iter().find(|run| run.id == id) else {
        let all = Button::new("all", "All runs")
            .icon(icons::HISTORY)
            .outline()
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, _| app.go("runs")));
        return ShellPage::new().fill().child(
            Empty::new("no-run", "No such run")
                .description("It may be from before the demo data was reset.")
                .action(all),
        );
    };
    let file = app.backend.file(&run.file).map(|file| file.id.clone());
    let reason = file.is_none().then(|| SharedString::from(DELETED));
    let (going, opened) = (run.is_going(), file.clone().unwrap_or_default());
    let again = opened.clone();
    let act = if going {
        let id = run.id.clone();
        Button::new("cancel", "Cancel")
            .icon(icons::SQUARE)
            .outline()
            .on_click(hand.press(move |app, _, cx| app.cancel(&id, cx)))
    } else {
        Button::new("again", "Run again")
            .icon(icons::PLAY)
            .reason(reason.clone())
            .on_click(hand.press(move |app, window, cx| app.run_again(&again, window, cx)))
    };
    let from = if run.draft {
        "from unsaved changes"
    } else {
        "from the saved file"
    };
    let started = format!("started {} by {}", clock(run.started, &zone(cx)), run.by);
    let header = PageHeader::new("header", run.pipeline.clone())
        .code(format!("run {}", run.number))
        .meta(
            MetaLine::new()
                .item(Chip::status("state", run.state.name(), cx).no_dot())
                .item(run.project.name())
                .item(started)
                .item(took(run))
                .item(from),
        )
        .action(
            Button::new("open", "Open pipeline")
                .icon(icons::FILE_CODE)
                .outline()
                .size(ControlSize::Sm)
                .reason(reason)
                .on_click(hand.press(move |app, _, _| app.open(&opened))),
        )
        .action(act.size(ControlSize::Sm));
    let failed = run.failed.as_ref().map(|failed| {
        Problem::new("failed", format!("{} failed", failed.step))
            .detail("The steps after it were skipped; notify steps still ran.")
            .technical(failed.reason.clone())
    });
    let steps = PaneHeader::new().title("Steps").meta(Some(if going {
        "live".into()
    } else {
        counted(run.steps.len() as f64, "step", None).into()
    }));
    let graph = run_graph(run, app.chosen.clone())
        .label(format!("{} run {}", run.pipeline, run.number))
        .on_select(hand.hear(|app, step: &Option<SharedString>, _, _| app.chosen.clone_from(step)));
    let log = PaneHeader::new()
        .title("Log")
        .meta(Some(counted(run.log.len() as f64, "line", None).into()));
    let lines =
        run_log(app, run, hand).on_source(hand.hear(|app, line: &LogLine, _, _| app.chosen.clone_from(&line.source)));
    let split = SplitPane::new("studio-run", pane(steps, graph), pane(log, lines))
        .down()
        .default_share(0.45);
    ShellPage::new()
        .fill()
        .child(ShellCommands(vec![commands(run, file, hand)]))
        .child(header)
        .children(failed)
        .child(div().flex_1().min_h_0().child(split))
}

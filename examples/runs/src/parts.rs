//! What several pages draw a run with: its time, its columns, its menu, its facts and its steps.

use gpui::{AnyElement, App, ClipboardItem, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ControlSize, DescriptionList, Fact, ProgressCell, RelativeTime, RowAction, Section,
    TermWidth, TextExt, Timeline, TimelineEvent, Toast, col, icons, progress_share, row, tokens,
};

use crate::console::{Hand, LiveRun};
use crate::model::{Status, Times, js_round, say_by, stamp, thousands, took};

/// A moment as the person prefers to read it: how long ago, or on the UTC clock.
pub fn when(run: &LiveRun, times: Times) -> AnyElement {
    let at = run.run.created;
    match times {
        Times::Clock => div().tabular().child(stamp(at)).into_any_element(),
        Times::Relative => RelativeTime::new(SharedString::from(format!("when-{}", run.run.id)), at)
            .short()
            .into_any_element(),
    }
}

/// A state's chip in a cell of `id`'s row.
pub fn state(id: &str, status: Status, cx: &App) -> Cell {
    let id = SharedString::from(format!("state-{id}"));
    Cell::element(Chip::status(id, status.word(), cx).no_dot())
}

/// A name over a code, or beside it.
pub fn named(name: &str, code: &str, beside: bool) -> Cell {
    let name = name.to_owned();
    let code = code.to_owned();
    let words = move |window: &mut gpui::Window, cx: &mut App| {
        let t = tokens(window, cx);
        let name = div().truncate().child(name);
        let code = div()
            .truncate()
            .code_role(&t, sokkel_gpui::TextRole::Help)
            .text_color(t.color("muted-foreground"))
            .child(code);
        if beside {
            row().items_baseline().min_w_0().gap(px(8.0)).child(name).child(code)
        } else {
            col().min_w_0().child(name).child(code)
        }
    };
    Cell::element(Drawn(Box::new(words)))
}

/// Words that read the tokens where they are drawn.
#[derive(IntoElement)]
struct Drawn(Box<dyn FnOnce(&mut gpui::Window, &mut App) -> gpui::Div>);

impl RenderOnce for Drawn {
    fn render(self, window: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

/// The columns of a listing of runs; a job's own page leaves out the job's.
pub fn run_columns(times: Times, of_job: bool) -> Vec<Column<LiveRun>> {
    let done = |run: &LiveRun| {
        let steps = run.at.steps.iter();
        steps.filter(|step| step.status == Status::Succeeded).count()
    };
    let step = |run: &LiveRun| run.at.step.clone().unwrap_or_default();
    let mut columns = vec![
        Column::new("id", "Run", |run: &LiveRun| Cell::code(run.run.id.clone()))
            .width(px(136.0))
            .sort(|run| run.run.id.clone()),
    ];
    if !of_job {
        columns.extend([
            Column::new("job", "Job", |run: &LiveRun| Cell::code(run.run.job.clone()))
                .share(px(160.0), 1.0)
                .sort(|run| run.run.job.clone()),
            Column::new("project", "Project", |run: &LiveRun| Cell::text(run.run.project.word()))
                .width(px(104.0))
                .sort(|run| run.run.project.word().to_owned()),
        ]);
    }
    columns.extend([
        Column::drawn("state", "State", |run: &LiveRun, _, cx| {
            state(&run.run.id, run.at.state, cx)
        })
        .width(px(120.0))
        .sort(|run| run.at.state.word().to_owned()),
        Column::new("step", "Step", move |run: &LiveRun| match &run.at.step {
            Some(step) => Cell::code(step.clone()).muted(),
            None => Cell::missing(),
        })
        .width(px(128.0))
        .sort(step),
        Column::new("progress", "Progress", move |run: &LiveRun| {
            let id = SharedString::from(format!("progress-{}", run.run.id));
            let quiet = matches!(run.at.state, Status::Cancelled | Status::Skipped);
            Cell::element(
                ProgressCell::new(id, done(run), run.at.steps.len())
                    .failed(run.at.state == Status::Failed)
                    .quiet(quiet),
            )
        })
        .width(px(144.0))
        .sort(move |run| progress_share(done(run), run.at.steps.len())),
        Column::new("by", "Started by", |run: &LiveRun| {
            Cell::text(say_by(run.run.by, run.run.trigger)).muted()
        })
        .width(px(120.0))
        .sort(|run| run.run.by.word().to_owned()),
        Column::new("started", "Started", move |run: &LiveRun| {
            Cell::element(when(run, times))
        })
        .width(px(120.0))
        .sort(|run| run.run.created),
        Column::new("duration", "Duration", |run: &LiveRun| match run.at.state {
            Status::Skipped => Cell::missing(),
            _ => Cell::text(took(run.at.duration as f64)),
        })
        .width(px(96.0))
        .end()
        .sort(|run| run.at.duration),
    ]);
    columns
}

/// What a run's menu offers, from its row.
pub fn run_menu(run: &LiveRun, hand: &Hand) -> Vec<RowAction> {
    let id = || run.run.id.clone();
    let (open, retry, cancel, copy) = (id(), id(), id(), id());
    let live = run.live();
    vec![
        RowAction::new("Open", hand.act(move |console, _, _| console.open(&open))).icon(icons::PANEL_RIGHT_OPEN),
        RowAction::new("Open page", hand.go(format!("runs/{}", run.run.id))).icon(icons::EXTERNAL_LINK),
        RowAction::new(
            "Retry",
            hand.act(move |console, window, cx| console.retry(&retry, window, cx)),
        )
        .icon(icons::ROTATE_CCW)
        .reason(live.then(|| UNFINISHED.into())),
        RowAction::new("Copy run ID", move |window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            Toast::new("Copied").description(copy.clone()).show(window, cx);
        })
        .icon(icons::COPY),
        RowAction::new(
            "Cancel run",
            hand.act(move |console, window, cx| console.cancel(std::slice::from_ref(&cancel), window, cx)),
        )
        .icon(icons::X)
        .destructive()
        .apart()
        .reason((!live).then(|| SETTLED.into())),
    ]
}

const UNFINISHED: &str = "The run has not finished yet.";
const SETTLED: &str = "Only a run going can be cancelled.";

/// What can be done with a run, as buttons.
pub fn run_buttons(run: &LiveRun, hand: &Hand) -> [Button; 2] {
    let (retry, cancel) = (run.run.id.clone(), run.run.id.clone());
    let live = run.live();
    [
        Button::new("retry", "Retry")
            .icon(icons::ROTATE_CCW)
            .outline()
            .size(ControlSize::Sm)
            .reason(live.then(|| UNFINISHED.into()))
            .on_click(hand.press(move |console, window, cx| console.retry(&retry, window, cx))),
        Button::new("cancel", "Cancel")
            .icon(icons::X)
            .ghost()
            .size(ControlSize::Sm)
            .reason((!live).then(|| SETTLED.into()))
            .on_click(hand.press(move |console, window, cx| console.cancel(std::slice::from_ref(&cancel), window, cx))),
    ]
}

/// The run's facts: its job, state, step, who started it, when, and how long it took.
pub fn run_facts(run: &LiveRun, name: Option<&str>, cx: &App) -> Vec<Fact> {
    let (own, at) = (&run.run, &run.at);
    let job = name.map_or(own.job.clone(), |name| format!("{name} ({})", own.job));
    let mut facts = vec![
        Fact::new("Run", own.id.clone()).code(),
        Fact::new("Job", job),
        Fact::new("Project", own.project.word()),
        Fact::element("State", Chip::status("state", at.state.word(), cx).no_dot()),
        match &at.step {
            Some(step) => Fact::new("Step", step.clone()).code(),
            None => Fact::missing("Step"),
        },
        Fact::new("Started by", say_by(own.by, own.trigger)),
        Fact::new("Asked for", stamp(own.created)),
        match at.state {
            Status::Skipped => Fact::missing("Duration"),
            _ => Fact::new("Duration", took(at.duration as f64)).numeric(),
        },
        Fact::new("Records", thousands(own.records)).numeric(),
    ];
    facts.extend(own.retry_of.clone().map(|of| Fact::new("Retries", of).code()));
    facts
}

/// A run's steps as a timeline: each step's state, how long it took, and what it is or said.
pub fn step_events(run: &LiveRun) -> Timeline {
    let events = run.at.steps.iter().map(|step| {
        let detail = match step.status {
            Status::Failed => run.run.error.clone().unwrap_or_default(),
            Status::Running => format!("{}% done", js_round(step.progress.unwrap_or(0.0) * 100.0)),
            _ => step.kind.clone(),
        };
        let at = step
            .duration_ms
            .map_or(step.status.word().to_owned(), |ms| took(ms as f64));
        TimelineEvent::new(SharedString::from(step.code.clone()), code(&step.code))
            .detail(detail)
            .at(at)
            .tone(step.status.word())
    });
    Timeline::new("steps", events)
}

/// Words in the code face, at the size around them.
pub fn code(words: &str) -> impl IntoElement + use<> {
    let words = words.to_owned();
    Drawn(Box::new(move |window, cx| {
        let t = tokens(window, cx);
        div().code_role(&t, sokkel_gpui::TextRole::Body).child(words)
    }))
}

/// A quiet line where there is nothing to show yet.
#[derive(IntoElement)]
pub struct Quiet(pub SharedString);

impl RenderOnce for Quiet {
    fn render(self, window: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        div()
            .text_role(&t, sokkel_gpui::TextRole::Body)
            .text_color(t.color("muted-foreground"))
            .child(self.0)
    }
}

/// What a step waits for.
pub fn needs(needs: &[String]) -> String {
    if needs.is_empty() {
        "nothing".to_owned()
    } else {
        needs.join(", ")
    }
}

/// The step chosen in a graph, in a section of its own under it.
pub fn chosen_step(code: &str, kind: &str, facts: Vec<Fact>, hand: &Hand) -> Section {
    let close = Button::new("close-step", "Close")
        .size(ControlSize::Xs)
        .ghost()
        .on_click(hand.press(|console, _, _| console.step = None));
    Section::new("step", code.to_owned())
        .mono()
        .meta(kind.to_owned())
        .action(close)
        .child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(112.0))))
}

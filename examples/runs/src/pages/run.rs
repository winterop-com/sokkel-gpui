//! A run on its own page: what it is and where it stands, its log, what it took in and gave back,
//! and its steps in time.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::{
    Button, Chip, Columns, ControlSize, DescriptionList, Empty, Fact, JsonTree, LogView, MetaLine, PageHeader,
    PaletteCommand, PaletteGroup, Problem, Section, TermWidth, icons,
};

use sokkel_gpui_graph::{GraphFrame, GraphNodeWords, GraphOptioned, RunGraph, RunStep};

use super::run_panel::outputs;
use crate::console::{Console, Hand};
use crate::logs::run_log;
use crate::model::{Status, counted, say_by, stamp, took};
use crate::parts::{chosen_step, needs, run_buttons, run_facts, step_events};
use crate::timeline::StepAt;

/// What the palette offers on the page.
pub fn commands(console: &Console, id: &str, hand: &Hand) -> Vec<PaletteGroup> {
    let Some(run) = console.run(id) else { return Vec::new() };
    let own = id.to_owned();
    let first = if run.live() {
        let cancel = hand.act(move |console, window, cx| console.cancel(std::slice::from_ref(&own), window, cx));
        PaletteCommand::new("run-cancel", "Cancel this run", cancel).icon(icons::X)
    } else {
        let retry = hand.act(move |console, window, cx| console.retry(&own, window, cx));
        PaletteCommand::new("run-retry", "Retry this run", retry).icon(icons::ROTATE_CCW)
    };
    let job = &run.run.job;
    let open = hand.go(format!("jobs/{job}"));
    let open = PaletteCommand::new("run-job", format!("Open {job}"), open).icon(icons::LIST_CHECKS);
    vec![PaletteGroup::new(format!("Run {id}"), [first, open])]
}

fn graph_step(step: &StepAt) -> RunStep {
    RunStep::new(step.code.clone(), step.status.word())
        .kind(step.kind.clone())
        .needs(step.needs.clone())
        .duration_ms(step.duration_ms.map(|ms| ms as f64))
        .progress(step.progress.map(|share| share as f32))
}

/// The step chosen in the graph.
fn step_section(step: &StepAt, error: Option<&str>, hand: &Hand, cx: &App) -> Section {
    let began = !matches!(step.status, Status::Queued | Status::Skipped);
    let mut facts = vec![
        Fact::element("State", Chip::status("step-state", step.status.word(), cx).no_dot()),
        Fact::new("Needs", needs(&step.needs)).code(),
    ];
    if began {
        facts.push(Fact::new("Started", stamp(step.start)));
    }
    if let Some(ms) = step.duration_ms {
        facts.push(Fact::new("Took", took(ms as f64)).numeric());
    }
    if let Some(error) = error.filter(|_| step.status == Status::Failed) {
        facts.push(Fact::new("Says", error.to_owned()));
    }
    chosen_step(&step.code, &step.kind, facts, hand)
}

pub fn draw(console: &Console, id: &str, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let Some(run) = console.run(id) else {
        let back = hand.go("runs");
        let back = Button::new("back", "All runs")
            .size(ControlSize::Sm)
            .outline()
            .icon(icons::SEARCH)
            .on_click(move |_, window, cx| back(window, cx));
        let empty = Empty::new("no-run", format!("No run {id}"))
            .description("It may be from before the demo data was reset.")
            .action(back);
        return vec![empty.into_any_element()];
    };
    let prefs = console.prefs();
    let (own, at, live) = (&run.run, &run.at, run.live());
    let job = console.backend.job(&own.job);
    let name = job.map_or(&own.job, |job| &job.name);

    let open = hand.go(format!("jobs/{}", own.job));
    let facts = MetaLine::new()
        .item(Chip::status("state", at.state.word(), cx).no_dot())
        .item_if(at.step.as_ref().map(|step| format!("at {step}")))
        .item_if((at.state != Status::Skipped).then(|| took(at.duration as f64)))
        .item(format!("by {}", say_by(own.by, own.trigger)))
        .item(stamp(own.created));
    let mut header = PageHeader::new("header", name.clone())
        .code(own.id.clone())
        .meta(facts)
        .action(
            Button::new("job", "Open job")
                .size(ControlSize::Sm)
                .outline()
                .icon(icons::LIST_CHECKS)
                .reason(job.is_none().then(|| "The job was deleted.".into()))
                .on_click(move |_, window, cx| open(window, cx)),
        );
    for button in run_buttons(run, hand) {
        header = header.action(button);
    }
    let mut page = vec![header.into_any_element()];
    if at.state == Status::Failed {
        let step = at.step.as_deref().unwrap_or("A step");
        let problem = Problem::new("failed", format!("{step} failed"))
            .detail("The steps after it were skipped. Retry runs the job again with the same inputs.");
        page.push(match &own.error {
            Some(error) => problem.technical(error.clone()).into_any_element(),
            None => problem.into_any_element(),
        });
    }
    if let Some(why) = &own.skipped {
        let problem = Problem::new("skipped", "The scheduler skipped this run").warning();
        page.push(problem.detail(why.clone()).into_any_element());
    }
    let steps = if live {
        "live".to_owned()
    } else {
        counted(at.steps.len() as i64, "step")
    };
    let graph = RunGraph::new("graph", at.steps.iter().map(graph_step))
        .selected(console.step.clone().map(SharedString::from))
        .frame(GraphFrame::Fitted)
        .label(format!("{} run {}", own.job, own.id))
        .format_duration(took)
        .on_select(hand.hear(|console, step: &Option<SharedString>, _, _| {
            console.step = step.as_ref().map(ToString::to_string);
        }));
    page.push(
        Section::new("steps", "Steps")
            .meta(steps)
            .flush()
            .child(graph)
            .into_any_element(),
    );
    let chosen = at.steps.iter().find(|step| Some(&step.code) == console.step.as_ref());
    if let Some(step) = chosen {
        page.push(step_section(step, own.error.as_deref(), hand, cx).into_any_element());
    }

    let lines = Rc::new(run_log(own, at, console.now()));
    let log = LogView::new(SharedString::from(format!("log-{id}")), lines)
        .follow(prefs.follow_log)
        .search(&console.log_search)
        .filter()
        .unframed();
    let log = if prefs.wrap_log { log.wrap() } else { log };
    let section = Section::new("log", "Log").flush();
    let section = if live { section.meta("following") } else { section };
    page.push(section.child(log).into_any_element());

    let facts = run_facts(run, job.map(|job| job.name.as_str()), cx);
    page.push(
        Columns::new(3)
            .from(px(640.0))
            .child(Section::new("run", "Run").child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(96.0)))))
            .child(Section::new("inputs", "Inputs").child(JsonTree::new("inputs", Value::Object(own.inputs.clone()))))
            .child(
                Section::new("outputs", "Outputs").child(outputs(run, "What the run gives back shows once it ends.")),
            )
            .into_any_element(),
    );
    page.push(
        Section::new("timeline", "Timeline")
            .child(step_events(run))
            .into_any_element(),
    );
    page
}

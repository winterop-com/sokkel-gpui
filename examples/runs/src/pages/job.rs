//! A job's page: its name and settings edited in place, its steps, its schedule and its recent runs.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, prelude::*, px};
use sokkel_gpui::{
    Button, Chip, Columns, ControlSize, Day, DescriptionList, Edited, Empty, Fact, InlineEdit, InlineValue, MetaLine,
    PageHeader, PaletteCommand, PaletteGroup, Section, Table, TermWidth, icons,
};

use sokkel_gpui_graph::{GraphFrame, GraphNodeWords, GraphOptioned, PipelineGraph, PipelineStep};

use super::new_job::{MANUAL, cadence_of, cadences};
use crate::console::{Console, Hand, LiveRun};
use crate::model::{Cadence, Job, PEOPLE, PROJECTS, Person, Schedule, Status, counted, day_of, stamp, took};
use crate::parts::{chosen_step, needs, run_columns, run_menu};
use crate::schedule::{next_fire, say_schedule};

pub const NO_SCHEDULE: &str = "The job has no schedule to pause.";

/// What the palette offers on the page.
pub fn commands(console: &Console, id: &str, hand: &Hand) -> Vec<PaletteGroup> {
    let Some(job) = console.backend.job(id) else {
        return Vec::new();
    };
    let (run, pause, delete) = (job.id.clone(), job.id.clone(), job.id.clone());
    let start = hand.act(move |console, window, cx| console.run_now(&run, window, cx));
    let mut commands = vec![PaletteCommand::new("job-run", format!("Run {id} now"), start).icon(icons::PLAY)];
    if job.schedule.is_some() {
        let (words, icon) = if job.paused {
            ("Resume", icons::PLAY)
        } else {
            ("Pause", icons::PAUSE)
        };
        let turn = hand.act(move |console, window, cx| console.toggle_pause(&pause, window, cx));
        commands.push(PaletteCommand::new("job-pause", format!("{words} {id}"), turn).icon(icon));
    }
    let delete = hand.act(move |console, _, _| console.deleting = Some(delete.clone()));
    commands.push(PaletteCommand::new("job-delete", format!("Delete {id}"), delete).icon(icons::TRASH_2));
    vec![PaletteGroup::new(job.name.clone(), commands)]
}

/// Saves what an editor on the page gives into the job.
fn save<V: Edited>(
    id: &str,
    hand: &Hand,
    put: impl Fn(&mut Job, &V, i64) + 'static,
) -> impl Fn(&V, &mut gpui::Window, &mut App) + 'static {
    let id = id.to_owned();
    hand.hear(move |console, value: &V, _, _| {
        let now = console.now();
        console.backend.save_job(&id, |job| put(job, value, now));
    })
}

fn header(job: &Job, runs: usize, hand: &Hand, cx: &App) -> PageHeader {
    let name = InlineEdit::text("name", "Name", job.name.clone())
        .title()
        .check(|name| name.trim().is_empty().then_some("A job needs a name."))
        .on_save(save(&job.id, hand, |job, name: &SharedString, _| {
            job.name = name.trim().to_owned();
        }));
    let schedule = job.schedule.as_ref();
    let facts = MetaLine::new();
    let facts = if job.paused {
        facts.item(Chip::status("paused", "paused", cx).no_dot())
    } else {
        facts.item(say_schedule(schedule))
    };
    let header = PageHeader::new("header", job.name.clone())
        .title_element(name)
        .code(job.id.clone())
        .meta(
            facts
                .item(format!("Owned by {}", job.owner.word()))
                .item(format!("Project {}", job.project.word()))
                .item(counted(runs as i64, "run")),
        );
    let (delete, pause, run) = (job.id.clone(), job.id.clone(), job.id.clone());
    let button = |id: &'static str, words: &'static str, icon| Button::new(id, words).size(ControlSize::Sm).icon(icon);
    let (words, icon) = if job.paused {
        ("Resume", icons::PLAY)
    } else {
        ("Pause", icons::PAUSE)
    };
    header
        .action(
            button("delete", "Delete", icons::TRASH_2)
                .ghost()
                .on_click(hand.press(move |console, _, _| console.deleting = Some(delete.clone()))),
        )
        .action(
            button("pause", words, icon)
                .outline()
                .reason(schedule.is_none().then(|| NO_SCHEDULE.into()))
                .on_click(hand.press(move |console, window, cx| console.toggle_pause(&pause, window, cx))),
        )
        .action(
            button("run", "Run now", icons::PLAY)
                .on_click(hand.press(move |console, window, cx| console.run_now(&run, window, cx))),
        )
}

fn schedule_section(console: &Console, job: &Job, hand: &Hand) -> Section {
    let schedule = job.schedule.as_ref();
    let still = schedule.is_none();
    let next = match schedule
        .filter(|_| !job.paused)
        .map(|one| next_fire(one, console.now()))
    {
        _ if job.paused => "Paused".to_owned(),
        Some(Some(at)) => stamp(at),
        _ => "Only when started".to_owned(),
    };
    let runs = InlineEdit::choice(
        "cadence",
        "Runs",
        schedule.map_or(MANUAL, |schedule| schedule.cadence.value()),
        cadences(),
    )
    .on_save(save(&job.id, hand, |job, value: &SharedString, now| {
        let held = job.schedule.take();
        job.schedule = cadence_of(value).map(|cadence: Cadence| match held {
            Some(held) => Schedule { cadence, ..held },
            None => Schedule::new(cadence, "03:00", &day_of(now)),
        });
    }));
    let at = InlineEdit::time("at", "At", schedule.map(|one| one.at.clone().into()))
        .read_only(still)
        .placeholder("No schedule")
        .display(|at| at.as_ref().map(|at| format!("{at} UTC")).unwrap_or_default().into())
        .check(|at| at.is_none().then_some("A schedule needs a time."))
        .on_save(save(&job.id, hand, |job, at: &Option<SharedString>, _| {
            if let (Some(schedule), Some(at)) = (&mut job.schedule, at) {
                schedule.at = at.to_string();
            }
        }));
    let starts = schedule.and_then(|one| Day::parse(&one.starts));
    let from = InlineEdit::date("from", "From", starts)
        .read_only(still)
        .placeholder("No schedule")
        .check(|day| day.is_none().then_some("A schedule needs a first day."))
        .on_save(save(&job.id, hand, |job, day: &Option<Day>, _| {
            if let (Some(schedule), Some(day)) = (&mut job.schedule, day) {
                schedule.starts = day.to_string();
            }
        }));
    let facts = [
        Fact::edit("Runs", runs),
        Fact::edit("At", at),
        Fact::edit("From", from),
        Fact::edit("Next run", InlineValue::new(next)),
    ];
    Section::new("schedule", "Schedule")
        .description("On the UTC clock. Each saves as it is changed.")
        .child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(96.0))))
}

fn settings_section(job: &Job, hand: &Hand) -> Section {
    let named = |word: &'static str| (word, word);
    let owner = InlineEdit::choice(
        "owner",
        "Owner",
        job.owner.word(),
        PEOPLE.map(|person| named(person.word())),
    )
    .on_save(save(&job.id, hand, |job, owner: &SharedString, _| {
        job.owner = Person::from_word(owner).unwrap_or(job.owner);
    }));
    let project = InlineEdit::choice(
        "project",
        "Project",
        job.project.word(),
        PROJECTS.map(|project| named(project.word())),
    )
    .on_save(save(&job.id, hand, |job, word: &SharedString, _| {
        let picked = PROJECTS.into_iter().find(|project| project.word() == word.as_ref());
        job.project = picked.unwrap_or(job.project);
    }));
    let retries = InlineEdit::number("retries", "Retries", Some(job.retries as f64))
        .check(|retries| {
            let fits = retries.is_some_and(|count| (0.0..=10.0).contains(&count) && count.fract() == 0.0);
            (!fits).then_some("Retries are a whole number from 0 to 10.")
        })
        .on_save(save(&job.id, hand, |job, retries: &Option<f64>, _| {
            job.retries = retries.unwrap_or(0.0) as _;
        }));
    let timeout = InlineEdit::number("timeout", "Timeout", job.timeout.map(|minutes| minutes as f64))
        .placeholder("None")
        .display(|minutes| minutes.map_or("None".into(), |minutes| format!("{minutes} min").into()))
        .check(|minutes| {
            let out = minutes.is_some_and(|minutes| !(1.0..=1440.0).contains(&minutes));
            out.then_some("A timeout is from 1 to 1,440 minutes, or empty for none.")
        })
        .on_save(save(&job.id, hand, |job, minutes: &Option<f64>, _| {
            job.timeout = minutes.map(|minutes| minutes as _);
        }));
    let description = InlineEdit::lines("description", "Description", job.description.clone())
        .placeholder("None")
        .on_save(save(&job.id, hand, |job, words: &SharedString, _| {
            job.description = words.to_string();
        }));
    let facts = [
        Fact::edit("Owner", owner),
        Fact::edit("Project", project),
        Fact::edit("Retries", retries),
        Fact::edit("Timeout", timeout),
        Fact::edit("Description", description),
    ];
    Section::new("settings", "Settings")
        .description("Each saves as it is changed.")
        .child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(96.0))))
}

pub fn draw(console: &Console, id: &str, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let Some(job) = console.backend.job(id) else {
        let back = hand.go("jobs");
        let back = Button::new("back", "All jobs")
            .size(ControlSize::Sm)
            .outline()
            .icon(icons::LIST_CHECKS)
            .on_click(move |_, window, cx| back(window, cx));
        let empty = Empty::new("no-job", format!("No job {id}"))
            .description("It may have been deleted, or the demo data reset.")
            .action(back);
        return vec![empty.into_any_element()];
    };
    let own: Vec<LiveRun> = console
        .runs
        .iter()
        .filter(|run| run.run.job == job.id)
        .cloned()
        .collect();
    let chosen = job.steps.iter().find(|step| Some(&step.code) == console.step.as_ref());
    let step = chosen.map(|step| {
        let failed = own
            .iter()
            .filter(|run| run.at.state == Status::Failed && run.at.step.as_ref() == Some(&step.code))
            .count();
        let facts = vec![
            Fact::new("Runs on", step.kind.clone()).code(),
            Fact::new("Needs", needs(&step.needs)).code(),
            Fact::new("Usual time", took(job.pace * 1000.0)),
            Fact::new("Failed", counted(failed as i64, "time")),
        ];
        chosen_step(&step.code, &step.kind, facts, hand).into_any_element()
    });
    let steps = job.steps.iter().map(|step| {
        PipelineStep::new(step.code.clone())
            .kind(step.kind.clone())
            .needs(step.needs.clone())
    });
    let graph = PipelineGraph::new("graph", steps)
        .selected(console.step.clone())
        .frame(GraphFrame::Fitted)
        .label(format!("{} steps", job.id))
        .on_select(hand.hear(|console, step: &Option<SharedString>, _, _| {
            console.step = step.as_ref().map(ToString::to_string);
        }));
    let count = own.len();
    let recent: Rc<Vec<LiveRun>> = Rc::new(own.into_iter().take(50).collect());
    let meta = if count > recent.len() {
        format!("the last {}", recent.len())
    } else {
        counted(count as i64, "run")
    };
    let (menus, opens) = (hand.clone(), hand.clone());
    let runs = Table::new(
        "recent",
        "Recent runs",
        recent,
        |run: &LiveRun| run.run.id.clone().into(),
        run_columns(console.prefs().times, true),
    )
    .list()
    .unframed()
    .actions(move |run| run_menu(run, &menus))
    .on_open(move |run, window, cx| {
        let id = run.run.id.clone();
        opens.act(move |console, _, _| console.open(&id))(window, cx);
    })
    .opened(console.opened().map(|id| SharedString::from(id.clone())))
    .empty("No runs yet. Run now starts one.");
    let mut page = vec![
        header(job, count, hand, cx).into_any_element(),
        Section::new("steps", "Steps")
            .meta(counted(job.steps.len() as i64, "step"))
            .flush()
            .child(graph)
            .into_any_element(),
    ];
    page.extend(step);
    page.push(
        Columns::new(2)
            .child(schedule_section(console, job, hand))
            .child(settings_section(job, hand))
            .into_any_element(),
    );
    page.push(
        Section::new("recent-runs", "Recent runs")
            .meta(meta)
            .flush()
            .child(runs)
            .into_any_element(),
    );
    page
}

//! Every job: its schedule and next run, its last run and how the last two days went; a job opens on
//! its page.

use gpui::{AnyElement, App, Entity, SharedString, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ControlSize, FilterChip, InputState, PageHeader, RowAction, SearchField, SelectOption,
    Table, icons, row,
};
use sokkel_gpui_charts::Sparkline;

use super::new_job::NewJobForm;
use crate::console::{Console, Hand, LiveRun};
use crate::model::{HOUR, Job, PROJECTS, Status, clock, counted, js_round};
use crate::parts::{named, when};
use crate::schedule::{next_fire, say_schedule};

/// The listing's search, and the projects it keeps to.
pub struct Listing {
    pub search: Entity<InputState>,
    pub projects: Vec<SharedString>,
}

impl Listing {
    pub fn new(search: Entity<InputState>) -> Self {
        Self {
            search,
            projects: Vec::new(),
        }
    }
}

/// How long each figure of a job's last two days stands for.
const STEP: i64 = 4 * HOUR;

struct JobRow {
    job: Job,
    last: Option<LiveRun>,
    next: Option<i64>,
    /// Its runs every four hours over the last two days, oldest first.
    recent: Vec<f64>,
    success: Option<f64>,
}

fn rows(console: &Console) -> impl Iterator<Item = JobRow> {
    let now = console.now();
    console.backend.jobs.iter().map(move |job| {
        let own: Vec<&LiveRun> = console.runs.iter().filter(|run| run.run.job == job.id).collect();
        let count = |state| own.iter().filter(|run| run.at.state == state).count() as f64;
        let (good, bad) = (count(Status::Succeeded), count(Status::Failed));
        let schedule = job.schedule.as_ref().filter(|_| !job.paused);
        JobRow {
            job: job.clone(),
            last: own.first().map(|run| (*run).clone()),
            next: schedule.and_then(|schedule| next_fire(schedule, now)),
            recent: (0..12)
                .map(|index| {
                    let from = now - (12 - index) * STEP;
                    let within = |run: &&&LiveRun| run.run.created > from && run.run.created <= from + STEP;
                    own.iter().filter(within).count() as f64
                })
                .collect(),
            success: (good + bad > 0.0).then_some(good / (good + bad)),
        }
    })
}

fn columns(console: &Console) -> Vec<Column<JobRow>> {
    let times = console.prefs().times;
    let schedule = |row: &JobRow| say_schedule(row.job.schedule.as_ref());
    vec![
        Column::new("job", "Job", |row: &JobRow| named(&row.job.name, &row.job.id, false))
            .share(px(208.0), 1.4)
            .sort(|row| row.job.name.clone()),
        Column::new("project", "Project", |row: &JobRow| Cell::text(row.job.project.word()))
            .width(px(104.0))
            .sort(|row| row.job.project.word().to_owned()),
        Column::new("owner", "Owner", |row: &JobRow| Cell::text(row.job.owner.word()))
            .width(px(104.0))
            .sort(|row| row.job.owner.word().to_owned()),
        Column::drawn("schedule", "Schedule", move |row: &JobRow, _, cx| {
            if row.job.paused {
                let id = SharedString::from(format!("paused-{}", row.job.id));
                Cell::element(Chip::status(id, "paused", cx).no_dot())
            } else {
                Cell::text(schedule(row)).muted()
            }
        })
        .share(px(160.0), 1.0)
        .sort(move |row| if row.job.paused { "zz".to_owned() } else { schedule(row) }),
        Column::new("next", "Next run", |row: &JobRow| match row.next {
            Some(at) => Cell::text(clock(at, false)),
            None => Cell::missing(),
        })
        .width(px(104.0))
        .sort(|row| row.next),
        Column::drawn("last", "Last run", move |job: &JobRow, _, cx| match &job.last {
            Some(last) => {
                let id = SharedString::from(format!("last-{}", job.job.id));
                let state = Chip::status(id, last.at.state.word(), cx).no_dot();
                Cell::element(row().gap(px(8.0)).child(state).child(when(last, times))).muted()
            }
            None => Cell::text("Never").muted(),
        })
        .width(px(176.0))
        .sort(|row| row.last.as_ref().map_or(0.0, |last| last.run.created as f64)),
        Column::new("recent", "2 days", |row: &JobRow| {
            Cell::element(
                Sparkline::new(row.recent.clone())
                    .size(px(72.0), px(16.0))
                    .label(format!("{}, runs every four hours over two days", row.job.name)),
            )
        })
        .width(px(96.0)),
        Column::new("success", "Succeeded", |row: &JobRow| match row.success {
            Some(share) => Cell::text(format!("{}%", js_round(share * 100.0))),
            None => Cell::missing(),
        })
        .width(px(96.0))
        .end()
        .sort(|row| row.success.unwrap_or(-1.0)),
    ]
}

fn menu(row: &JobRow, hand: &Hand) -> Vec<RowAction> {
    let job = &row.job;
    let (run, pause, delete) = (job.id.clone(), job.id.clone(), job.id.clone());
    let (words, icon) = if job.paused {
        ("Resume", icons::PLAY)
    } else {
        ("Pause", icons::PAUSE)
    };
    vec![
        RowAction::new("Open", hand.go(format!("jobs/{}", job.id))).icon(icons::EXTERNAL_LINK),
        RowAction::new(
            "Run now",
            hand.act(move |console, window, cx| console.run_now(&run, window, cx)),
        )
        .icon(icons::PLAY),
        RowAction::new(
            words,
            hand.act(move |console, window, cx| console.toggle_pause(&pause, window, cx)),
        )
        .icon(icon)
        .reason(job.schedule.is_none().then(|| super::job::NO_SCHEDULE.into())),
        RowAction::new(
            "Delete",
            hand.act(move |console, _, _| console.deleting = Some(delete.clone())),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .apart(),
    ]
}

pub fn draw(console: &Console, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let listing = &console.jobs;
    let header = PageHeader::new("header", "Jobs")
        .count(counted(console.backend.jobs.len() as i64, "job"))
        .action(
            Button::new("new", "New")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .on_click(hand.press(|console, window, cx| {
                    console.new_job = Some(NewJobForm::new(console.me(), window, cx));
                })),
        );
    let query = listing.search.read(cx).value().trim().to_lowercase();
    let shown = rows(console).filter(|row| {
        let words = format!("{} {} {}", row.job.id, row.job.name, row.job.owner.word()).to_lowercase();
        let kept = listing.projects.is_empty() || listing.projects.iter().any(|one| *one == row.job.project.word());
        kept && words.contains(&query)
    });
    let projects = FilterChip::new("projects", "Project")
        .options(PROJECTS.map(|project| SelectOption::new(project.word(), project.word())))
        .multiple()
        .selected(listing.projects.clone())
        .on_select(hand.hear(|console, picked: &[SharedString], _, _| console.jobs.projects = picked.to_vec()));
    let (menus, opens) = (hand.clone(), hand.clone());
    let table = Table::new(
        "jobs",
        "Jobs",
        shown.collect::<Vec<_>>(),
        |row: &JobRow| row.job.id.clone().into(),
        columns(console),
    )
    .auto_rows()
    .fill()
    .row_words(|rows| counted(rows as i64, "job"))
    .min_width(px(896.0))
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .toolbar(projects)
    .actions(move |row| menu(row, &menus))
    .on_open(move |row, window, cx| opens.go(format!("jobs/{}", row.job.id))(window, cx));
    [header.into_any_element(), table.into_any_element()]
}

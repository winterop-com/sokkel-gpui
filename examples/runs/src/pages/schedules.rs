//! The runs the schedules will start, by day, and the jobs whose schedules are paused.

use std::time::Duration;

use gpui::{AnyElement, SharedString, prelude::*, px};
use sokkel_gpui::{
    Banner, BannerTone, Button, Cell, Column, ControlSize, FilterChip, PageHeader, RelativeTime, RowAction,
    RunTimeline, Section, Segment, Segmented, SelectOption, Table, TableGroup, TimelineLane, TimelineRun,
    TimelineShift, Toast, Zone, icons,
};

use crate::console::{Console, Hand};
use crate::model::{HOUR, Job, MINUTE, Status, clock, counted, day_of, say_day};
use crate::parts::named;
use crate::schedule::{FIRES, fires_between, say_schedule, shift_schedule};

/// How far ahead the page looks, the jobs it keeps to, and the timeline's chosen lane.
pub struct Ahead {
    hours: i64,
    picked: Vec<SharedString>,
    lane: Option<SharedString>,
}

impl Default for Ahead {
    fn default() -> Self {
        Self {
            hours: 24,
            picked: Vec::new(),
            lane: None,
        }
    }
}

impl Ahead {
    fn keeps(&self, job: &Job) -> bool {
        self.picked.is_empty() || self.picked.iter().any(|one| *one == job.id)
    }
}

struct Fire {
    job: Job,
    at: i64,
}

/// The timeline of the jobs on a schedule; it looks back half as far as it looks ahead, so the last
/// runs stand beside the next.
fn timeline(console: &Console, at: i64, hand: &Hand) -> RunTimeline {
    let ahead = &console.schedules;
    let (from, to) = (at - ahead.hours * HOUR / 2, at + ahead.hours * HOUR);
    let jobs = console.backend.jobs.iter().filter(|job| ahead.keeps(job));
    let lanes = jobs.filter_map(|job| {
        let schedule = job.schedule.as_ref()?;
        let past = console
            .runs
            .iter()
            .map(|run| &run.run)
            .filter(|run| run.job == job.id && run.ended.unwrap_or(at) >= from)
            .map(|run| {
                let mark = TimelineRun::new(run.id.clone(), run.created).status(run.state.word());
                match run.ended.or((run.state == Status::Running).then_some(at)) {
                    Some(end) => mark.end(end),
                    None => mark,
                }
            });
        let next = if job.paused {
            Vec::new()
        } else {
            fires_between(schedule, at, to, FIRES)
        };
        let next = next
            .into_iter()
            .map(|fire| TimelineRun::new(format!("{}-{fire}", job.id), fire));
        let detail = if job.paused {
            "Paused".to_owned()
        } else {
            say_schedule(Some(schedule))
        };
        Some(TimelineLane::new(job.id.clone(), job.id.clone(), past.chain(next).collect::<Vec<_>>()).detail(detail))
    });
    let shift = {
        let hand = hand.clone();
        move |to: &TimelineShift, window: &mut gpui::Window, cx: &mut gpui::App| {
            let TimelineShift { lane, by } = to.clone();
            hand.act(move |console, window, cx| shift(console, &lane, by, window, cx))(window, cx);
        }
    };
    RunTimeline::new("timeline", from, to, lanes.collect::<Vec<_>>())
        .now(at)
        .zone(Zone::utc())
        .selected(ahead.lane.clone())
        .on_select(hand.hear(|console, lane: &SharedString, _, _| {
            let held = &mut console.schedules.lane;
            *held = Some(lane.clone()).filter(|lane| held.as_ref() != Some(lane));
        }))
        .snap(Duration::from_mins(5))
        .on_shift(shift)
}

/// Moves a job's schedule by a drag of its lane.
fn shift(console: &mut Console, job: &str, by: i64, window: &mut gpui::Window, cx: &mut gpui::App) {
    let Some(was) = console.backend.job(job).and_then(|job| job.schedule.clone()) else {
        return;
    };
    let schedule = shift_schedule(&was, by as f64);
    let said = say_schedule(Some(&schedule));
    // one that fires every hour or quarter keeps only its minute, so whole periods leave it as it was
    if schedule.at == was.at && schedule.starts == was.starts {
        Toast::new(format!("{job} stays as it is"))
            .description(format!("{said}: a shift by whole periods lands on the same times."))
            .show(window, cx);
        return;
    }
    console.backend.save_job(job, |job| job.schedule = Some(schedule));
    Toast::new(format!("{job} moved")).description(said).show(window, cx);
}

fn aside_columns(hand: &Hand) -> Vec<Column<Job>> {
    let hand = hand.clone();
    vec![
        Column::new("job", "Job", |job: &Job| Cell::code(job.id.clone())).share(px(160.0), 1.0),
        Column::new("schedule", "Schedule", |job: &Job| {
            Cell::text(say_schedule(job.schedule.as_ref())).muted()
        })
        .share(px(160.0), 1.0),
        Column::new("act", "", move |job: &Job| {
            let id = job.id.clone();
            let button = |id: String, words: &'static str| {
                Button::new(SharedString::from(format!("act-{id}")), words)
                    .size(ControlSize::Xs)
                    .outline()
                    .icon(icons::PLAY)
            };
            Cell::element(if job.schedule.is_none() {
                button(id.clone(), "Run now")
                    .on_click(hand.press(move |console, window, cx| console.run_now(&id, window, cx)))
            } else {
                button(id.clone(), "Resume")
                    .on_click(hand.press(move |console, window, cx| console.toggle_pause(&id, window, cx)))
            })
        })
        .width(px(104.0))
        .end(),
    ]
}

fn columns() -> Vec<Column<Fire>> {
    vec![
        Column::new("job", "Job", |fire: &Fire| named(&fire.job.name, &fire.job.id, true))
            .share(px(192.0), 1.0)
            .sort(|fire| fire.job.name.clone()),
        Column::new("at", "At", |fire: &Fire| Cell::text(clock(fire.at, false)))
            .width(px(80.0))
            .sort(|fire| fire.at),
        Column::new("schedule", "Schedule", |fire: &Fire| {
            Cell::text(say_schedule(fire.job.schedule.as_ref())).muted()
        })
        .share(px(160.0), 1.0),
        Column::new("project", "Project", |fire: &Fire| Cell::text(fire.job.project.word()))
            .width(px(104.0))
            .sort(|fire| fire.job.project.word().to_owned()),
        Column::new("in", "Starts", move |fire: &Fire| {
            let id = SharedString::from(format!("in-{}-{}", fire.job.id, fire.at));
            Cell::element(RelativeTime::new(id, fire.at).short()).muted()
        })
        .width(px(112.0))
        .end()
        .sort(|fire| fire.at),
    ]
}

fn menu(fire: &Fire, hand: &Hand) -> Vec<RowAction> {
    let (run, pause) = (fire.job.id.clone(), fire.job.id.clone());
    vec![
        RowAction::new("Open job", hand.go(format!("jobs/{}", fire.job.id))).icon(icons::EXTERNAL_LINK),
        RowAction::new(
            "Run now",
            hand.act(move |console, window, cx| console.run_now(&run, window, cx)),
        )
        .icon(icons::PLAY),
        RowAction::new(
            "Pause the schedule",
            hand.act(move |console, window, cx| console.toggle_pause(&pause, window, cx)),
        )
        .icon(icons::PAUSE),
    ]
}

pub fn draw(console: &Console, hand: &Hand) -> Vec<AnyElement> {
    let ahead = &console.schedules;
    let now = console.now();
    let minute = now.div_euclid(MINUTE) * MINUTE;
    let on = |job: &&Job| job.schedule.is_some() && !job.paused && ahead.keeps(job);
    let mut fires: Vec<Fire> = Vec::new();
    for job in console.backend.jobs.iter().filter(on) {
        let times = job.schedule.iter();
        let times = times.flat_map(|schedule| fires_between(schedule, minute, minute + ahead.hours * HOUR, FIRES));
        fires.extend(times.map(|at| Fire { job: job.clone(), at }));
    }
    fires.sort_by_key(|fire| fire.at);

    let spans = [("24", "24 hours"), ("72", "3 days"), ("168", "Week")];
    let span = Segmented::new("ahead", "Ahead", spans.map(|(value, label)| Segment::new(value, label)))
        .value(SharedString::from(ahead.hours.to_string()))
        .on_change(hand.hear(|console, hours: &SharedString, _, _| {
            console.schedules.hours = hours.parse().unwrap_or(24);
        }));
    let header = PageHeader::new("header", "Schedules")
        .count(format!("{} ahead", counted(fires.len() as i64, "run")))
        .description("What the schedules will start, on the UTC clock.")
        .action(span);
    let mut page = vec![header.into_any_element()];
    if !console.prefs().scheduler {
        let on = Button::new("turn-on", "Turn on")
            .size(ControlSize::Sm)
            .outline()
            .on_click(hand.press(|console, _, _| console.set_prefs(|prefs| prefs.scheduler = true)));
        page.push(
            Banner::new(
                "off",
                "The scheduler is off, so none of these will start until it is on again.",
            )
            .tone(BannerTone::Warning)
            .action(on)
            .into_any_element(),
        );
    }
    page.push(timeline(console, minute, hand).into_any_element());

    let (paused, manual): (Vec<&Job>, Vec<&Job>) = console
        .backend
        .jobs
        .iter()
        .filter(|job| job.paused || job.schedule.is_none())
        .partition(|job| job.schedule.is_some());
    let aside: Vec<Job> = paused.into_iter().chain(manual).cloned().collect();
    if !aside.is_empty() {
        let opens = hand.clone();
        page.push(
            Section::new("aside", "Not on a schedule")
                .meta(counted(aside.len() as i64, "job"))
                .flush()
                .child(
                    Table::new(
                        "aside",
                        "Not on a schedule",
                        aside,
                        |job: &Job| job.id.clone().into(),
                        aside_columns(hand),
                    )
                    .list()
                    .unframed()
                    .on_open(move |job, window, cx| opens.go(format!("jobs/{}", job.id))(window, cx)),
                )
                .into_any_element(),
        );
    }

    let today = day_of(now);
    let mut days: Vec<String> = fires.iter().map(|fire| day_of(fire.at)).collect();
    days.dedup();
    let days = days
        .into_iter()
        .map(|day| TableGroup::new(day.clone(), say_day(&day, &today)));
    let scheduled = console.backend.jobs.iter().filter(|job| job.schedule.is_some());
    let jobs = FilterChip::new("jobs", "Job")
        .options(scheduled.map(|job| SelectOption::new(job.id.clone(), job.id.clone())))
        .multiple()
        .selected(ahead.picked.clone())
        .on_select(hand.hear(|console, picked: &[SharedString], _, _| console.schedules.picked = picked.to_vec()));
    let (menus, opens) = (hand.clone(), hand.clone());
    page.push(
        Table::new(
            "fires",
            "Runs ahead",
            fires,
            |fire: &Fire| format!("{}-{}", fire.job.id, fire.at).into(),
            columns(),
        )
        .group_by(|fire| day_of(fire.at))
        .groups(days)
        .min_width(px(640.0))
        .fill()
        .row_words(|rows| counted(rows as i64, "run"))
        .toolbar(jobs)
        .actions(move |fire| menu(fire, &menus))
        .on_open(move |fire, window, cx| opens.go(format!("jobs/{}", fire.job.id))(window, cx))
        .empty("No schedule fires in this span.")
        .into_any_element(),
    );
    page
}

//! The simulated source the widgets read, as the web's `live.ts`: every tick it takes a reading of
//! the figures, starts and finishes runs of Tidevann's jobs, writes the services' logs, says what
//! happened, and now and then a site slows down and comes back. It rolls the web's own numbers, so
//! both open on the same page.

use std::rc::Rc;

use sokkel_gpui::dates::on_clock;
use sokkel_gpui::{Day, LogLevel, LogLine, UptimeDay, Zone};

use crate::model::{Group, JOBS, Metric, PEOPLE, PROJECTS, STEPS, Service};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// A random source that gives the same numbers for a seed, the web's `seeded` (mulberry32).
#[derive(Clone, Debug)]
struct Random(u32);

impl Random {
    /// A number from 0 up to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    fn at(&mut self, count: usize) -> usize {
        ((self.roll() * count as f64) as usize).min(count - 1)
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.at(list.len())]
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.roll() * (high - low)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Succeeded,
    Failed,
    Running,
    Queued,
}

impl RunState {
    /// The state as the library's status map knows it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Running => "running",
            Self::Queued => "queued",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub id: String,
    pub job: &'static str,
    pub project: &'static str,
    pub by: &'static str,
    pub state: RunState,
    pub step: &'static str,
    pub started: i64,
}

/// How a happening reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Critical,
    Warning,
    Info,
    Good,
    Quiet,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Happening {
    pub id: String,
    pub at: i64,
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Operational,
    Degraded,
    Outage,
}

impl Health {
    pub const ALL: [Self; 3] = [Self::Operational, Self::Degraded, Self::Outage];

    pub fn key(self) -> &'static str {
        match self {
            Self::Operational => "operational",
            Self::Degraded => "degraded",
            Self::Outage => "outage",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Operational => "Operational",
            Self::Degraded => "Slow",
            Self::Outage => "Down",
        }
    }
}

/// Where one of Tidevann's sites is, and its round trip at rest in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub id: &'static str,
    pub city: &'static str,
    pub country: &'static str,
    /// Latitude and longitude.
    pub at: (f64, f64),
    rest: f64,
}

const fn place(id: &'static str, city: &'static str, country: &'static str, at: (f64, f64), rest: f64) -> Place {
    Place {
        id,
        city,
        country,
        at,
        rest,
    }
}

pub const PLACES: [Place; 11] = [
    place("oslo", "Oslo", "Norway", (59.91, 10.75), 18.0),
    place("dublin", "Dublin", "Ireland", (53.35, -6.26), 24.0),
    place("frankfurt", "Frankfurt", "Germany", (50.11, 8.68), 16.0),
    place("virginia", "Ashburn", "United States", (39.04, -77.49), 92.0),
    place("oregon", "Portland", "United States", (45.52, -122.68), 140.0),
    place("saopaulo", "Sao Paulo", "Brazil", (-23.55, -46.63), 190.0),
    place("mumbai", "Mumbai", "India", (19.08, 72.88), 150.0),
    place("singapore", "Singapore", "Singapore", (1.35, 103.82), 170.0),
    place("tokyo", "Tokyo", "Japan", (35.69, 139.69), 210.0),
    place("sydney", "Sydney", "Australia", (-33.87, 151.21), 260.0),
    place("capetown", "Cape Town", "South Africa", (-33.92, 18.42), 180.0),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub place: Place,
    pub state: Health,
    /// Round trip now, in milliseconds.
    pub latency: f64,
}

/// A reading of every figure, in the order of `Metric::ALL`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub at: i64,
    values: [f64; 7],
}

impl Reading {
    pub fn of(&self, metric: Metric) -> f64 {
        self.values[metric as usize]
    }
}

/// How many readings the charts keep.
pub const KEEP: usize = 60;

fn log_texts(service: Service) -> &'static [&'static str] {
    match service {
        Service::Api => &[
            "GET /v1/runs 200",
            "POST /v1/runs 201",
            "GET /v1/jobs 200",
            "GET /v1/projects/harbor 200",
            "PATCH /v1/schedules 204",
        ],
        Service::Worker => &[
            "picked up run",
            "step finished",
            "wrote 1,204 rows",
            "uploaded the archive",
            "heartbeat",
        ],
        Service::Scheduler => &[
            "tick",
            "queued run",
            "next fire computed",
            "lease renewed",
            "schedule loaded",
        ],
    }
}

/// Runs started per job, project and person, each in the order of the model's list.
#[derive(Clone, Debug, Default, PartialEq)]
struct Counts {
    job: [u32; JOBS.len()],
    project: [u32; PROJECTS.len()],
    person: [u32; PEOPLE.len()],
}

/// The live world.
#[derive(Clone)]
pub struct Live {
    /// When it was last read.
    pub at: i64,
    pub readings: Vec<Reading>,
    /// The newest first, as the happenings are.
    pub runs: Vec<Run>,
    pub happenings: Vec<Happening>,
    pub sites: [Site; PLACES.len()],
    logs: [Rc<Vec<LogLine>>; Service::ALL.len()],
    uptime: [Rc<[UptimeDay]>; Service::ALL.len()],
    counts: Counts,
    zone: Zone,
    random: Random,
    run_number: u32,
    happening_number: u32,
}

impl Live {
    /// The world as the app opens on it at `now`, with the last ninety days of uptime. The logs
    /// write their times on `zone`'s clock.
    pub fn begin(now: i64, zone: Zone) -> Self {
        let mut live = Self {
            at: now,
            readings: Vec::new(),
            runs: Vec::new(),
            happenings: Vec::new(),
            sites: PLACES.map(|place| Site {
                place,
                state: Health::Operational,
                latency: place.rest,
            }),
            logs: Default::default(),
            uptime: std::array::from_fn(|_| Rc::from([])),
            counts: Counts::default(),
            zone,
            random: Random(20_261_113),
            run_number: 4200,
            happening_number: 0,
        };
        for back in (0..KEEP as i64).rev() {
            let values = live.next_values(0.0);
            live.readings.push(Reading {
                at: now - back * 3 * SECOND,
                values,
            });
        }
        for _ in 0..240 {
            live.counts.job[live.random.at(JOBS.len())] += 1;
            live.counts.project[live.random.at(PROJECTS.len())] += 1;
            live.counts.person[live.random.at(PEOPLE.len())] += 1;
        }
        for back in (1..=14).rev() {
            let at = now - back * 95 * SECOND;
            let mut run = live.new_run(at, RunState::Queued);
            let failed = live.random.roll() < 0.15;
            run.step = if failed { live.random.pick(&STEPS) } else { "notify" };
            run.state = if failed { RunState::Failed } else { RunState::Succeeded };
            live.ends(at + MINUTE, &run);
            live.runs.insert(0, run);
        }
        let running = live.new_run(now - 40 * SECOND, RunState::Running);
        live.runs.insert(
            0,
            Run {
                step: "transform",
                ..running
            },
        );
        let queued = live.new_run(now - 5 * SECOND, RunState::Queued);
        live.runs.insert(0, queued);
        live.happens(now - 10 * MINUTE, "grace deployed worker 2.14.0", Tone::Info);
        live.happenings.sort_by_key(|one| std::cmp::Reverse(one.at));
        for service in Service::ALL {
            let lines = (0..40).map(|line| live.log_line(service, now - (40 - line) * 1500));
            live.logs[service as usize] = Rc::new(lines.collect());
        }
        for service in Service::ALL {
            live.uptime[service as usize] = live.uptime_until(now);
        }
        live
    }

    fn new_run(&mut self, at: i64, state: RunState) -> Run {
        self.run_number += 1;
        Run {
            id: format!("run-{}", self.run_number),
            job: self.random.pick(&JOBS),
            project: self.random.pick(&PROJECTS),
            by: self.random.pick(&PEOPLE),
            state,
            step: STEPS[0],
            started: at,
        }
    }

    fn happens(&mut self, at: i64, text: impl Into<String>, tone: Tone) {
        self.happening_number += 1;
        let happening = Happening {
            id: format!("h-{}", self.happening_number),
            at,
            text: text.into(),
            tone,
        };
        self.happenings.insert(0, happening);
    }

    /// Says how a run ended.
    fn ends(&mut self, at: i64, run: &Run) {
        let Run { job, step, project, .. } = run;
        if run.state == RunState::Failed {
            self.happens(at, format!("{job} failed at {step} in {project}"), Tone::Critical);
        } else {
            self.happens(at, format!("{job} succeeded in {project}"), Tone::Good);
        }
    }

    fn log_line(&mut self, service: Service, at: i64) -> LogLine {
        let random = &mut self.random;
        let level = match random.roll() {
            roll if roll < 0.04 => LogLevel::Error,
            roll if roll < 0.12 => LogLevel::Warning,
            roll if roll < 0.3 => LogLevel::Debug,
            _ => LogLevel::Info,
        };
        let text = match level {
            LogLevel::Error => {
                let (job, step) = (random.pick(&JOBS), random.pick(&STEPS));
                format!("{job} failed at {step}: connection reset")
            }
            LogLevel::Warning => {
                let (step, job) = (random.pick(&STEPS), random.pick(&JOBS));
                format!("slow {step} for {job}, {}s", random.between(2.0, 9.0).round())
            }
            _ => random.pick(log_texts(service)).to_owned(),
        };
        let project = random.pick(&PROJECTS);
        let took = random.between(4.0, 180.0).round();
        LogLine::new(text)
            .at(clock_of(at, false, true, &self.zone))
            .level(level)
            .source(service.word())
            .field("project", project)
            .field("ms", took.to_string())
    }

    /// The last ninety days of a service, a few bad ones among them.
    fn uptime_until(&mut self, now: i64) -> Rc<[UptimeDay]> {
        let today = Day(now.div_euclid(DAY) as i32);
        let random = &mut self.random;
        let day = |back| {
            let uptime = match random.roll() {
                roll if roll < 0.03 => random.between(0.9, 0.97),
                roll if roll < 0.1 => random.between(0.985, 0.999),
                _ => 1.0,
            };
            UptimeDay::new(Day(today.0 - back), uptime)
        };
        (0..90).rev().map(day).collect()
    }

    /// The figures after the last ones, worse the more sites are in trouble.
    fn next_values(&mut self, troubled: f64) -> [f64; 7] {
        let first = [42.0, 1.0, 98.0, 12.0, 140.0, 48.0, 61.0];
        let [runs, failures, _, queue, latency, cpu, memory] = self.readings.last().map_or(first, |last| last.values);
        let mut step = |from: f64, down: f64, up: f64, worse: f64, least: f64, most: f64| {
            (from + self.random.between(down, up) + troubled * worse).clamp(least, most)
        };
        let runs = step(runs, -4.0, 4.0, 0.0, 18.0, 80.0);
        let failures = step(failures, -0.8, 0.7, 0.6, 0.0, 9.0);
        let queue = step(queue, -3.0, 3.0, 1.0, 0.0, 60.0);
        let latency = step(latency, -12.0, 12.0, 15.0, 70.0, 420.0);
        let cpu = step(cpu, -5.0, 5.0, 2.0, 12.0, 98.0);
        let memory = step(memory, -2.0, 2.0, 0.0, 40.0, 92.0);
        let success = (100.0 - failures / runs.max(1.0) * 100.0).clamp(80.0, 100.0);
        // the share is of the figures before they are rounded, as the web takes it
        let [runs, failures, queue, latency, cpu, memory] =
            [runs, failures, queue, latency, cpu, memory].map(f64::round);
        [runs, failures, success, queue, latency, cpu, memory]
    }

    /// One tick of the world, read at `at`.
    pub fn tick(&mut self, at: i64) {
        let troubled = self.troubled();
        let values = self.next_values(troubled as f64);
        self.readings.push(Reading { at, values });
        self.readings.drain(..self.readings.len().saturating_sub(KEEP));
        self.move_runs(at, troubled);
        self.say_more(at);
        self.move_sites(at);
        // today's uptime of each service falls a little while a site is in trouble
        if troubled > 0 {
            for days in &mut self.uptime {
                let mut fallen = days.to_vec();
                if let Some(today) = fallen.last_mut() {
                    let was = today.uptime.unwrap_or(1.0);
                    today.uptime = Some((was - 0.0004 * troubled as f64).max(0.9));
                }
                *days = fallen.into();
            }
        }
        for service in Service::ALL {
            let count = self.random.between(0.0, 3.0) as usize;
            let new: Vec<LogLine> = (0..count).map(|_| self.log_line(service, at)).collect();
            let lines = Rc::make_mut(&mut self.logs[service as usize]);
            lines.extend(new);
            lines.drain(..lines.len().saturating_sub(200));
        }
        self.runs.truncate(40);
        self.happenings.truncate(60);
        self.at = at;
    }

    /// The queued runs start, the running pass a step or finish, and new ones are queued.
    fn move_runs(&mut self, at: i64, troubled: usize) {
        let mut runs = std::mem::take(&mut self.runs);
        for run in &mut runs {
            if run.state == RunState::Queued && self.random.roll() < 0.6 {
                run.state = RunState::Running;
                continue;
            }
            if run.state != RunState::Running {
                continue;
            }
            let step = STEPS.iter().position(|step| *step == run.step).unwrap_or(0);
            if self.random.roll() < 0.08 + troubled as f64 * 0.05 {
                run.state = RunState::Failed;
                self.ends(at, run);
            } else if step == STEPS.len() - 1 {
                run.state = RunState::Succeeded;
                self.ends(at, run);
            } else if self.random.roll() < 0.55 {
                run.step = STEPS[step + 1];
            }
        }
        self.runs = runs;
        let started = if self.random.roll() < 0.5 {
            1
        } else if self.random.roll() < 0.2 {
            2
        } else {
            0
        };
        let place = |list: &[&str], one: &str| list.iter().position(|each| *each == one).unwrap_or(0);
        for _ in 0..started {
            let run = self.new_run(at, RunState::Queued);
            self.counts.job[place(&JOBS, run.job)] += 1;
            self.counts.project[place(&PROJECTS, run.project)] += 1;
            self.counts.person[place(&PEOPLE, run.by)] += 1;
            self.runs.insert(0, run);
        }
    }

    /// Now and then somebody deploys a service or comments on a job.
    fn say_more(&mut self, at: i64) {
        if self.random.roll() < 0.03 {
            let (person, service) = (self.random.pick(&PEOPLE), self.random.pick(&Service::ALL).word());
            let (minor, patch) = (14 + self.random.at(4), self.random.at(9));
            self.happens(at, format!("{person} deployed {service} 2.{minor}.{patch}"), Tone::Info);
        }
        if self.random.roll() < 0.02 {
            let (person, job) = (self.random.pick(&PEOPLE), self.random.pick(&JOBS));
            let project = self.random.pick(&PROJECTS);
            self.happens(at, format!("{person} commented on {job} in {project}"), Tone::Quiet);
        }
    }

    /// Now and then a site slows down or goes down for a while, and comes back.
    fn move_sites(&mut self, at: i64) {
        let mut sites = self.sites;
        for site in &mut sites {
            let (city, rest) = (site.place.city, site.place.rest);
            let well = site.state == Health::Operational;
            if well && self.random.roll() < 0.006 {
                site.latency = rest * 3.0;
                if self.random.roll() < 0.25 {
                    site.state = Health::Outage;
                    self.happens(at, format!("{city} is down"), Tone::Critical);
                } else {
                    site.state = Health::Degraded;
                    self.happens(at, format!("{city} is slow"), Tone::Warning);
                }
            } else if !well && self.random.roll() < 0.06 {
                (site.state, site.latency) = (Health::Operational, rest);
                self.happens(at, format!("{city} is operational again"), Tone::Good);
            } else {
                let usual = if well { rest } else { rest * 3.0 };
                site.latency = (usual * self.random.between(0.9, 1.15)).round();
            }
        }
        self.sites = sites;
    }

    /// How many sites are slow or down.
    pub fn troubled(&self) -> usize {
        self.sites
            .iter()
            .filter(|site| site.state != Health::Operational)
            .count()
    }

    pub fn running(&self) -> usize {
        self.runs.iter().filter(|run| run.state == RunState::Running).count()
    }

    /// A figure's readings so far, the latest last.
    pub fn values(&self, metric: Metric) -> Vec<f64> {
        self.readings.iter().map(|reading| reading.of(metric)).collect()
    }

    pub fn log(&self, service: Service) -> Rc<Vec<LogLine>> {
        self.logs[service as usize].clone()
    }

    /// A service's last ninety days.
    pub fn uptime(&self, service: Service) -> Rc<[UptimeDay]> {
        self.uptime[service as usize].clone()
    }

    /// The runs started today by each job, project or person.
    pub fn counts(&self, by: Group) -> Vec<(&'static str, u32)> {
        let (names, counts): (&[&'static str], &[u32]) = match by {
            Group::Job => (&JOBS, &self.counts.job),
            Group::Project => (&PROJECTS, &self.counts.project),
            Group::Person => (&PEOPLE, &self.counts.person),
        };
        names.iter().copied().zip(counts.iter().copied()).collect()
    }
}

/// The time of day at a moment as the settings write it: `14:02`, `2:02 pm`, with `seconds` `14:02:11`.
pub fn clock_of(at: i64, twelve_hour: bool, seconds: bool, zone: &Zone) -> String {
    let (_, minutes) = on_clock(at, zone);
    let (hour, minute) = (minutes / 60, minutes % 60);
    let seconds = if seconds {
        format!(":{:02}", at.div_euclid(SECOND).rem_euclid(60))
    } else {
        String::new()
    };
    if !twelve_hour {
        return format!("{hour:02}:{minute:02}{seconds}");
    }
    let half = if hour < 12 { "am" } else { "pm" };
    format!("{}:{minute:02}{seconds} {half}", (hour + 11) % 12 + 1)
}

/// `value / by` to the nearest whole, a half up.
fn round(value: i64, by: i64) -> i64 {
    (value + by / 2).div_euclid(by)
}

/// How long ago, said shortly.
pub fn ago(at: i64, now: i64) -> String {
    let seconds = round(now - at, SECOND).max(0);
    let minutes = round(seconds, 60);
    match () {
        () if seconds < 10 => "just now".into(),
        () if seconds < 60 => format!("{seconds} s ago"),
        () if minutes < 60 => format!("{minutes} min ago"),
        () => format!("{} h ago", round(minutes, 60)),
    }
}

/// How long until, said shortly.
pub fn within(at: i64, now: i64) -> String {
    let minutes = round(at - now, MINUTE).max(0);
    match (minutes / 60, minutes % 60) {
        (0, 0) => "now".into(),
        (0, minutes) => format!("in {minutes} min"),
        (hours, 0) => format!("in {hours} h"),
        (hours, minutes) => format!("in {hours} h {minutes} min"),
    }
}

/// One fire of a job's schedule.
#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    pub job: &'static str,
    pub project: &'static str,
    pub at: i64,
    pub what: &'static str,
}

/// The next fires of the jobs' schedules after `at`, soonest first. Each schedule's next fire comes
/// before any schedule's second, so a frequent job does not fill the list.
pub fn upcoming(at: i64, count: usize) -> Vec<Fire> {
    let schedules = [
        ("sync-inventory", "harbor", 15 * MINUTE, 2 * MINUTE, "every 15 minutes"),
        ("import-orders", "juniper", HOUR, 10 * MINUTE, "hourly"),
        ("send-digest", "larkspur", 6 * HOUR, 30 * MINUTE, "every 6 hours"),
        ("rebuild-index", "harbor", 12 * HOUR, 3 * HOUR, "twice a day"),
        ("nightly-export", "juniper", DAY, 2 * HOUR, "nightly at 02:00"),
    ];
    let mut fires = Vec::new();
    for step in 0..3 {
        for (job, project, every, offset, what) in schedules {
            let since = (at - offset).rem_euclid(every);
            let first = if since == 0 { at } else { at - since + every };
            let at = first + step * every;
            fires.push(Fire { job, project, at, what });
        }
    }
    let (firsts, later) = fires.split_at_mut(schedules.len());
    firsts.sort_by_key(|fire| fire.at);
    later.sort_by_key(|fire| fire.at);
    fires.truncate(count);
    fires.sort_by_key(|fire| fire.at);
    fires
}

/// Who is on call now and next, and until when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rota {
    pub now: &'static str,
    pub next: &'static str,
    pub until: i64,
}

/// The rotation hands over every day at 09:00 on `zone`'s clock, through the people in order.
pub fn on_call(at: i64, zone: &Zone) -> Rota {
    let offset = zone.offset_at(at);
    let handover = (at + offset).div_euclid(DAY) * DAY + 9 * HOUR - offset;
    let since = if at >= handover { handover } else { handover - DAY };
    let turn = since.div_euclid(DAY) as usize % PEOPLE.len();
    Rota {
        now: PEOPLE[turn],
        next: PEOPLE[(turn + 1) % PEOPLE.len()],
        until: since + DAY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-18 09:00 UTC.
    const NOW: i64 = 1_794_992_400_000;

    fn values(reading: &Reading) -> [f64; 7] {
        Metric::ALL.map(|metric| (reading.of(metric) * 1000.0).round() / 1000.0)
    }

    /// The figures here are those of the web's `live.ts`, run from the same moment.
    #[test]
    fn it_opens_as_the_web_does() {
        let live = Live::begin(NOW, Zone::utc());
        assert_eq!(live.readings.len(), KEEP);
        assert_eq!(values(&live.readings[0]), [44.0, 1.0, 98.579, 13.0, 151.0, 45.0, 62.0]);
        assert_eq!(
            values(&live.readings[KEEP - 1]),
            [27.0, 0.0, 100.0, 6.0, 132.0, 55.0, 56.0]
        );
        let runs = live.runs.iter().take(3);
        let runs: Vec<_> = runs
            .map(|run| (run.id.as_str(), run.job, run.project, run.by, run.state, run.step))
            .collect();
        assert_eq!(
            runs,
            [
                ("run-4216", "sync-inventory", "harbor", "ada", RunState::Queued, "fetch"),
                (
                    "run-4215",
                    "sync-inventory",
                    "harbor",
                    "grace",
                    RunState::Running,
                    "transform"
                ),
                (
                    "run-4214",
                    "nightly-export",
                    "harbor",
                    "margaret",
                    RunState::Succeeded,
                    "notify"
                ),
            ]
        );
        assert_eq!(live.runs.len(), 16);
        assert_eq!(live.happenings[0].text, "nightly-export succeeded in harbor");
        assert_eq!(live.happenings.len(), 15);
        let log = live.log(Service::Worker);
        assert_eq!(log.len(), 40);
        assert_eq!(log[39].text, "slow notify for import-orders, 6s");
        assert_eq!(log[39].at.as_deref(), Some("08:59:58"));
        let bad = |day: &&UptimeDay| day.uptime.is_some_and(|share| share < 1.0);
        assert_eq!(live.uptime(Service::Api).iter().filter(bad).count(), 9);
        assert_eq!(
            live.counts(Group::Project),
            [("harbor", 75), ("juniper", 86), ("larkspur", 79)]
        );
    }

    #[test]
    fn two_hundred_ticks_go_as_the_web_s_do() {
        let mut live = Live::begin(NOW, Zone::utc());
        for tick in 1..=200 {
            live.tick(NOW + tick * 3 * SECOND);
        }
        assert_eq!(live.readings.len(), KEEP);
        assert_eq!(
            values(&live.readings[KEEP - 1]),
            [67.0, 9.0, 86.584, 60.0, 420.0, 98.0, 56.0]
        );
        assert_eq!((live.runs.len(), live.happenings.len()), (40, 60));
        assert_eq!((live.runs[0].id.as_str(), live.runs[0].step), ("run-4361", "fetch"));
        assert_eq!(live.runs.iter().filter(|run| run.state == RunState::Failed).count(), 25);
        assert_eq!(live.happenings[0].text, "Sydney is down");
        assert_eq!(live.log(Service::Worker).len(), 200);
        let troubled = live.sites.iter().filter(|site| site.state != Health::Operational);
        let troubled: Vec<_> = troubled
            .map(|site| (site.place.city, site.state, site.latency))
            .collect();
        assert_eq!(
            troubled,
            [
                ("Dublin", Health::Degraded, 66.0),
                ("Tokyo", Health::Degraded, 662.0),
                ("Sydney", Health::Outage, 780.0),
            ]
        );
        assert_eq!(
            live.counts(Group::Job)
                .iter()
                .map(|(_, runs)| *runs)
                .collect::<Vec<_>>(),
            [82, 79, 70, 78, 76]
        );
        let today = live.uptime(Service::Api)[89].uptime.unwrap_or_default();
        assert!((today - 0.952).abs() < 1e-9);
    }

    #[test]
    fn the_schedules_fire_in_turn() {
        let fires = upcoming(NOW, 6);
        let fires: Vec<_> = fires
            .iter()
            .map(|fire| (fire.job, clock_of(fire.at, false, false, &Zone::utc())))
            .collect();
        let fires: Vec<_> = fires.iter().map(|(job, at)| (*job, at.as_str())).collect();
        assert_eq!(
            fires,
            [
                ("sync-inventory", "09:02"),
                ("import-orders", "09:10"),
                ("sync-inventory", "09:17"),
                ("send-digest", "12:30"),
                ("rebuild-index", "15:00"),
                ("nightly-export", "02:00"),
            ]
        );
        assert_eq!(upcoming(NOW + 2 * MINUTE, 1)[0].at, NOW + 2 * MINUTE);
    }

    #[test]
    fn the_rotation_hands_over_at_nine_where_the_person_is() {
        let utc = Zone::utc();
        let rota = on_call(NOW, &utc);
        assert_eq!((rota.now, rota.next, rota.until), ("margaret", "ada", NOW + DAY));
        assert_eq!(on_call(NOW - 1, &utc).next, "margaret");
        let hour_ahead = Zone::fixed("Oslo", 60);
        let rota = on_call(NOW, &hour_ahead);
        assert_eq!(rota.until, NOW - HOUR + DAY);
    }

    #[test]
    fn times_are_said_shortly() {
        let utc = Zone::utc();
        assert_eq!(clock_of(NOW + 11 * SECOND, false, true, &utc), "09:00:11");
        assert_eq!(clock_of(NOW + 11 * SECOND, true, true, &utc), "9:00:11 am");
        assert_eq!(clock_of(NOW + 13 * HOUR, true, false, &utc), "10:00 pm");
        assert_eq!(clock_of(NOW - 9 * HOUR, true, false, &utc), "12:00 am");
        let since = |seconds: i64| ago(NOW - seconds * SECOND, NOW);
        assert_eq!(
            [since(9), since(40), since(95), since(5400)],
            ["just now", "40 s ago", "2 min ago", "2 h ago"]
        );
        let until = |minutes: i64| within(NOW + minutes * MINUTE, NOW);
        assert_eq!(
            [until(0), until(42), until(120), until(210)],
            ["now", "in 42 min", "in 2 h", "in 3 h 30 min"]
        );
    }
}

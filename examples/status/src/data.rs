//! Tidevann's services and sites, and the rows the board keeps of them: incidents, maintenance,
//! deploys, the rotation and the subscribers, each with those the demo starts with.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Day, Zone, dates::at_clock};
use tidevann_shared::backend::Row;

use crate::live::ScenarioKind;

/// The people who answer, and who are signed in.
pub const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];

/// One of Tidevann's services: what it is, where it answers and what it needs.
#[derive(Clone, Copy, Debug)]
pub struct Service {
    pub id: &'static str,
    pub description: &'static str,
    pub host: &'static str,
    pub group: &'static str,
    /// Whether it holds data rather than answers requests.
    pub store: bool,
    /// What it calls on to answer.
    pub depends_on: &'static [&'static str],
    /// Its 95th percentile latency on a good day, in milliseconds.
    pub latency: f64,
    /// Its share of failed requests on a good day, in percent.
    pub errors: f64,
    /// The requests it answers on a good day, per second.
    pub load: f64,
    /// The version running before any deploy from the board.
    pub version: &'static str,
}

/// The board's own order of its services, until the person drags them.
pub const SERVICE_IDS: [&str; 8] = [
    "web",
    "api",
    "worker",
    "scheduler",
    "queue",
    "storage",
    "search",
    "mail",
];

/// A service's place in [`SERVICES`].
pub fn service_at(id: &str) -> Option<usize> {
    SERVICES.iter().position(|service| service.id == id)
}

/// The services that call on one.
pub fn dependents(id: &str) -> impl Iterator<Item = &'static Service> {
    SERVICES.iter().filter(move |service| service.depends_on.contains(&id))
}

/// A site's place in [`SITES`].
pub fn site_at(id: &str) -> Option<usize> {
    SITES.iter().position(|site| site.id == id)
}

/// A site's city, or its id where the board knows no such site.
pub fn city(id: &str) -> &str {
    site_at(id).map_or(id, |at| SITES[at].city)
}

pub static SERVICES: [Service; 8] = [
    Service {
        id: "web",
        description: "The app people sign in to",
        host: "tidevann.example.org",
        group: "Product",
        store: false,
        depends_on: &["api"],
        latency: 140.0,
        errors: 0.08,
        load: 820.0,
        version: "v4.12.2",
    },
    Service {
        id: "api",
        description: "The public API and the app behind it",
        host: "api.example.org",
        group: "Product",
        store: false,
        depends_on: &["queue", "storage", "search"],
        latency: 180.0,
        errors: 0.12,
        load: 1240.0,
        version: "v2.41.2",
    },
    Service {
        id: "worker",
        description: "Runs the jobs: nightly-export, sync-inventory, rebuild-index",
        host: "worker.example.org",
        group: "Processing",
        store: false,
        depends_on: &["queue", "storage"],
        latency: 420.0,
        errors: 0.2,
        load: 160.0,
        version: "v1.18.3",
    },
    Service {
        id: "scheduler",
        description: "Starts the jobs on their schedules",
        host: "scheduler.example.org",
        group: "Processing",
        store: false,
        depends_on: &["queue"],
        latency: 60.0,
        errors: 0.02,
        load: 40.0,
        version: "v0.9.7",
    },
    Service {
        id: "mail",
        description: "Sends send-digest and every notice",
        host: "mail.example.org",
        group: "Processing",
        store: false,
        depends_on: &["queue"],
        latency: 310.0,
        errors: 0.15,
        load: 55.0,
        version: "v1.4.2",
    },
    Service {
        id: "queue",
        description: "Carries work between the services",
        host: "queue.example.org",
        group: "Data",
        store: true,
        depends_on: &[],
        latency: 12.0,
        errors: 0.01,
        load: 2600.0,
        version: "v3.2.4",
    },
    Service {
        id: "storage",
        description: "Keeps the files, the exports and the backups",
        host: "storage.example.org",
        group: "Data",
        store: true,
        depends_on: &[],
        latency: 45.0,
        errors: 0.03,
        load: 1900.0,
        version: "v5.0.4",
    },
    Service {
        id: "search",
        description: "Answers searches from the index rebuild-index writes",
        host: "search.example.org",
        group: "Data",
        store: true,
        depends_on: &["storage"],
        latency: 95.0,
        errors: 0.05,
        load: 430.0,
        version: "v2.7.3",
    },
];

/// A place the services answer from, with where it is and its round trip on a good day.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub id: &'static str,
    pub city: &'static str,
    pub country: &'static str,
    pub region: &'static str,
    /// Longitude and latitude.
    pub at: [f64; 2],
    /// Its round trip on a good day, in milliseconds.
    pub latency: f64,
}

pub static SITES: [Site; 11] = [
    Site {
        id: "oslo",
        city: "Oslo",
        country: "Norway",
        region: "Europe",
        at: [10.75, 59.91],
        latency: 18.0,
    },
    Site {
        id: "frankfurt",
        city: "Frankfurt",
        country: "Germany",
        region: "Europe",
        at: [8.68, 50.11],
        latency: 14.0,
    },
    Site {
        id: "dublin",
        city: "Dublin",
        country: "Ireland",
        region: "Europe",
        at: [-6.26, 53.35],
        latency: 21.0,
    },
    Site {
        id: "new-york",
        city: "New York",
        country: "United States",
        region: "North America",
        at: [-74.01, 40.71],
        latency: 24.0,
    },
    Site {
        id: "toronto",
        city: "Toronto",
        country: "Canada",
        region: "North America",
        at: [-79.38, 43.65],
        latency: 27.0,
    },
    Site {
        id: "sao-paulo",
        city: "São Paulo",
        country: "Brazil",
        region: "South America",
        at: [-46.63, -23.55],
        latency: 38.0,
    },
    Site {
        id: "johannesburg",
        city: "Johannesburg",
        country: "South Africa",
        region: "Africa",
        at: [28.05, -26.2],
        latency: 44.0,
    },
    Site {
        id: "mumbai",
        city: "Mumbai",
        country: "India",
        region: "Asia",
        at: [72.88, 19.08],
        latency: 35.0,
    },
    Site {
        id: "singapore",
        city: "Singapore",
        country: "Singapore",
        region: "Asia",
        at: [103.82, 1.35],
        latency: 29.0,
    },
    Site {
        id: "tokyo",
        city: "Tokyo",
        country: "Japan",
        region: "Asia",
        at: [139.69, 35.69],
        latency: 26.0,
    },
    Site {
        id: "sydney",
        city: "Sydney",
        country: "Australia",
        region: "Oceania",
        at: [151.21, -33.87],
        latency: 33.0,
    },
];

/// How bad an incident is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Minor,
    Major,
    Critical,
}

pub const SEVERITIES: [Severity; 3] = [Severity::Minor, Severity::Major, Severity::Critical];

impl Severity {
    pub fn word(self) -> &'static str {
        match self {
            Self::Minor => "minor",
            Self::Major => "major",
            Self::Critical => "critical",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Minor => "Minor",
            Self::Major => "Major",
            Self::Critical => "Critical",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        SEVERITIES.into_iter().find(|one| one.word() == word)
    }
}

/// Where an incident stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Investigating,
    Identified,
    Monitoring,
    Resolved,
}

pub const STATES: [State; 4] = [
    State::Investigating,
    State::Identified,
    State::Monitoring,
    State::Resolved,
];

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Investigating => "investigating",
            Self::Identified => "identified",
            Self::Monitoring => "monitoring",
            Self::Resolved => "resolved",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Investigating => "Investigating",
            Self::Identified => "Identified",
            Self::Monitoring => "Monitoring",
            Self::Resolved => "Resolved",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        STATES.into_iter().find(|one| one.word() == word)
    }
}

/// One of the incidents the demo starts with: resolved, days before the board's day.
struct Past {
    title: &'static str,
    severity: Severity,
    services: &'static [&'static str],
    sites: &'static [&'static str],
    days_ago: i64,
    /// How long it lasted.
    minutes: i64,
    assignee: &'static str,
    /// Its updates, oldest first, spread over how long it lasted.
    steps: &'static [(State, &'static str)],
}

const PAST: [Past; 8] = [
    Past {
        title: "Elevated error rates on the api",
        severity: Severity::Major,
        services: &["api", "web"],
        sites: &[],
        days_ago: 3,
        minutes: 42,
        assignee: "grace",
        steps: &[
            (
                State::Investigating,
                "The api is answering one request in twelve with an error. We are looking into it.",
            ),
            (
                State::Identified,
                "The errors follow the deploy of api v2.41.1. We are rolling it back.",
            ),
            (
                State::Monitoring,
                "The rollback is out and the errors have stopped. We are watching the api.",
            ),
            (
                State::Resolved,
                "The api has answered normally for half an hour. This incident is resolved.",
            ),
        ],
    },
    Past {
        title: "Slow searches in Asia",
        severity: Severity::Minor,
        services: &["search"],
        sites: &["singapore", "tokyo"],
        days_ago: 9,
        minutes: 95,
        assignee: "linus",
        steps: &[
            (
                State::Investigating,
                "Searches from Singapore and Tokyo take several seconds.",
            ),
            (
                State::Identified,
                "rebuild-index ran long and left the index half written in Asia.",
            ),
            (State::Resolved, "The index is whole again and searches are fast."),
        ],
    },
    Past {
        title: "Jobs queued behind a stuck worker",
        severity: Severity::Major,
        services: &["worker", "scheduler"],
        sites: &[],
        days_ago: 17,
        minutes: 130,
        assignee: "ada",
        steps: &[
            (
                State::Investigating,
                "nightly-export and sync-inventory have not started. We are looking into the worker.",
            ),
            (
                State::Identified,
                "One worker held the queue after a failed upload step.",
            ),
            (
                State::Monitoring,
                "The worker is restarted and the queued runs are going through.",
            ),
            (
                State::Resolved,
                "Every queued run has finished. This incident is resolved.",
            ),
        ],
    },
    Past {
        title: "Digests sent late",
        severity: Severity::Minor,
        services: &["mail"],
        sites: &[],
        days_ago: 26,
        minutes: 210,
        assignee: "margaret",
        steps: &[
            (State::Investigating, "send-digest is running two hours late."),
            (State::Resolved, "The digests are out and the next run is on time."),
        ],
    },
    Past {
        title: "Storage unreachable from São Paulo",
        severity: Severity::Critical,
        services: &["storage", "api", "worker"],
        sites: &["sao-paulo"],
        days_ago: 38,
        minutes: 64,
        assignee: "grace",
        steps: &[
            (State::Investigating, "Uploads and exports fail from São Paulo."),
            (
                State::Identified,
                "A network path into São Paulo is down. Traffic is moving to New York.",
            ),
            (
                State::Monitoring,
                "Traffic goes through New York and uploads work again.",
            ),
            (
                State::Resolved,
                "The path is back and São Paulo answers on its own. This incident is resolved.",
            ),
        ],
    },
    Past {
        title: "The app slow to sign in",
        severity: Severity::Minor,
        services: &["web"],
        sites: &[],
        days_ago: 51,
        minutes: 35,
        assignee: "linus",
        steps: &[
            (State::Investigating, "Signing in takes ten seconds or more."),
            (
                State::Resolved,
                "A slow session store is replaced. Signing in is quick again.",
            ),
        ],
    },
    Past {
        title: "Queue refusing new work",
        severity: Severity::Critical,
        services: &["queue", "worker", "scheduler", "mail"],
        sites: &[],
        days_ago: 66,
        minutes: 48,
        assignee: "ada",
        steps: &[
            (
                State::Investigating,
                "The queue refuses new work, so no job starts and no mail goes out.",
            ),
            (
                State::Identified,
                "The queue ran out of disk after a burst of import-orders runs.",
            ),
            (State::Monitoring, "The disk is grown and the queue takes work again."),
            (
                State::Resolved,
                "Every service is caught up. This incident is resolved.",
            ),
        ],
    },
    Past {
        title: "Search results out of date",
        severity: Severity::Minor,
        services: &["search"],
        sites: &[],
        days_ago: 80,
        minutes: 300,
        assignee: "margaret",
        steps: &[
            (State::Investigating, "Searches miss what was added today."),
            (State::Resolved, "rebuild-index has caught up and results are current."),
        ],
    },
];

/// One update on an incident, newest first in its incident.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub at: i64,
    pub state: State,
    pub message: String,
    pub by: String,
}

/// Something that went or is going wrong. Every time is in milliseconds since the epoch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Incident {
    pub id: String,
    /// What people call it, such as `INC-41`.
    pub code: String,
    pub title: String,
    pub severity: Severity,
    pub state: State,
    pub services: Vec<String>,
    pub sites: Vec<String>,
    pub assignee: String,
    pub opened: i64,
    pub resolved: Option<i64>,
    pub updates: Vec<Update>,
    /// Whether the status page shows it.
    pub public: bool,
    /// What the board opened it for, while the on-call responder moves it along; a person's
    /// update takes it over and clears it.
    pub cause: Option<ScenarioKind>,
}

impl Incident {
    pub fn open(&self) -> bool {
        self.state != State::Resolved
    }

    /// What it touches, by the words a person reads: its services, then its sites' cities.
    pub fn touches(&self) -> Vec<SharedString> {
        let services = self.services.iter().map(|id| id.clone().into());
        services
            .chain(self.sites.iter().map(|id| city(id).to_owned().into()))
            .collect()
    }

    /// Posts an update, moving it to `state`; resolving it stamps when.
    pub fn post(&mut self, state: State, message: &str, by: &str, at: i64) {
        let update = Update {
            at,
            state,
            message: message.to_owned(),
            by: by.to_owned(),
        };
        self.updates.insert(0, update);
        self.state = state;
        self.resolved = (state == State::Resolved).then_some(at);
    }
}

/// The code after the highest one there is.
pub fn next_code(rows: &[Incident]) -> String {
    let numbers = rows
        .iter()
        .filter_map(|row| row.code.strip_prefix("INC-")?.parse().ok());
    format!("INC-{}", numbers.max().unwrap_or(0u32) + 1)
}

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// One open for 48 minutes, and the past ones, resolved days before.
pub fn seed_incidents(now: i64) -> Vec<Incident> {
    let open = Incident {
        id: "incident-41".into(),
        code: "INC-41".into(),
        title: "Slow exports from storage".into(),
        severity: Severity::Minor,
        state: State::Monitoring,
        services: strings(&["storage", "worker"]),
        sites: strings(&["frankfurt"]),
        assignee: "grace".into(),
        opened: now - 48 * MINUTE,
        resolved: None,
        public: true,
        cause: None,
        updates: [
            (
                9,
                State::Monitoring,
                "Exports are back to their usual speed. We are watching nightly-export finish.",
            ),
            (
                31,
                State::Identified,
                "A full disk in Frankfurt slows writes to storage. We are moving exports to Oslo.",
            ),
            (
                48,
                State::Investigating,
                "nightly-export is writing to storage at a third of its usual speed.",
            ),
        ]
        .into_iter()
        .map(|(ago, state, message)| Update {
            at: now - ago * MINUTE,
            state,
            message: message.into(),
            by: "grace".into(),
        })
        .collect(),
    };
    let past = PAST.iter().enumerate().map(|(index, one)| {
        let opened = now - one.days_ago * DAY - 3 * HOUR;
        let resolved = opened + one.minutes * MINUTE;
        let span = (resolved - opened) / (one.steps.len().max(2) - 1) as i64;
        Incident {
            id: format!("incident-{}", 40 - index),
            code: format!("INC-{}", 40 - index),
            title: one.title.into(),
            severity: one.severity,
            state: State::Resolved,
            services: strings(one.services),
            sites: strings(one.sites),
            assignee: one.assignee.into(),
            opened,
            resolved: Some(resolved),
            public: true,
            cause: None,
            updates: one
                .steps
                .iter()
                .enumerate()
                .rev()
                .map(|(step, (state, message))| Update {
                    at: opened + span * step as i64,
                    state: *state,
                    message: (*message).into(),
                    by: one.assignee.into(),
                })
                .collect(),
        }
    });
    std::iter::once(open).chain(past).collect()
}

/// Who is on call now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OnCall {
    pub id: String,
    pub person: String,
    pub since: i64,
    /// What the last person left them with.
    pub note: String,
}

pub fn seed_on_call(monday_nine: i64) -> Vec<OnCall> {
    vec![OnCall {
        id: "now".into(),
        person: "grace".into(),
        since: monday_nine,
        note: "INC-41 is in monitoring; nightly-export should finish by morning.".into(),
    }]
}

/// A week on call, Monday to Monday.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shift {
    pub id: String,
    #[serde(with = "written")]
    pub starts: Day,
    pub person: String,
}

impl Shift {
    /// The Monday after it.
    pub fn ends(&self) -> Day {
        self.starts.plus(7)
    }

    pub fn holds(&self, day: Day) -> bool {
        self.starts <= day && day < self.ends()
    }
}

/// A day kept as `2026-11-18`.
mod written {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use sokkel_gpui::Day;

    pub fn serialize<S: Serializer>(day: &Day, to: S) -> Result<S::Ok, S::Error> {
        day.to_string().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Day, D::Error> {
        Day::parse(&String::deserialize(from)?).ok_or_else(|| D::Error::custom("not a day"))
    }
}

/// One who hears of everything, and one of two services.
pub fn seed_subscribers(now: i64) -> Vec<Subscriber> {
    vec![
        Subscriber {
            id: "subscriber-1".into(),
            email: "ops@example.org".into(),
            services: Vec::new(),
            at: now - 30 * DAY,
        },
        Subscriber {
            id: "subscriber-2".into(),
            email: "harbor-team@example.org".into(),
            services: vec!["api".into(), "web".into()],
            at: now - 11 * DAY,
        },
    ]
}

/// The Monday of a day's week.
pub fn monday_of(day: Day) -> Day {
    day.plus(-(day.weekday() as i32))
}

/// Eight weeks from two before the one `today` is in, the people in turn.
pub fn seed_shifts(today: Day) -> Vec<Shift> {
    (0..8)
        .map(|index| Shift {
            id: format!("shift-{}", index + 1),
            starts: monday_of(today).plus((index - 2) * 7),
            person: PEOPLE[(index as usize + 3) % PEOPLE.len()].into(),
        })
        .collect()
}

/// The pager changing hands: who gave it to whom, when, and what they said.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handover {
    pub id: String,
    pub at: i64,
    pub from: String,
    pub to: String,
    pub note: String,
}

/// This Monday at nine, and the one before.
pub fn seed_handovers(monday_nine: i64) -> Vec<Handover> {
    let handover = |id: &str, at, from: &str, to: &str, note: &str| Handover {
        id: id.into(),
        at,
        from: from.into(),
        to: to.into(),
        note: note.into(),
    };
    vec![
        handover(
            "handover-1",
            monday_nine,
            "ada",
            "grace",
            "Quiet week. The search index move is planned for the weekend.",
        ),
        handover(
            "handover-2",
            monday_nine - 7 * DAY,
            "margaret",
            "ada",
            "Watch the worker after the upload fix.",
        ),
    ]
}

/// Someone who asked to hear of incidents: of every service when none is named.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subscriber {
    pub id: String,
    pub email: String,
    pub services: Vec<String>,
    pub at: i64,
}

/// A window a service is taken down for work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Maintenance {
    pub id: String,
    pub service: String,
    pub title: String,
    pub starts: i64,
    pub ends: i64,
    pub by: String,
    pub cancelled: bool,
}

/// Where a window stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Scheduled,
    InProgress,
    Completed,
    Cancelled,
}

impl Window {
    pub fn word(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl Maintenance {
    pub fn stands(&self, now: i64) -> Window {
        if self.cancelled {
            Window::Cancelled
        } else if self.ends <= now {
            Window::Completed
        } else if self.starts <= now {
            Window::InProgress
        } else {
            Window::Scheduled
        }
    }
}

/// Two windows ahead and one behind, at night.
pub fn seed_maintenance(today: Day, zone: &Zone) -> Vec<Maintenance> {
    let window = |id: &str, service: &str, title: &str, days, hours: [i64; 2], by: &str| Maintenance {
        id: id.into(),
        service: service.into(),
        title: title.into(),
        starts: at_clock(today.plus(days), hours[0] * 60, zone),
        ends: at_clock(today.plus(days), hours[1] * 60, zone),
        by: by.into(),
        cancelled: false,
    };
    vec![
        window(
            "maintenance-1",
            "search",
            "Moving the search index to larger disks",
            2,
            [2, 4],
            "linus",
        ),
        window("maintenance-2", "queue", "Upgrading the queue", 6, [1, 2], "ada"),
        window(
            "maintenance-3",
            "mail",
            "A new sending address for send-digest",
            -12,
            [3, 4],
            "margaret",
        ),
    ]
}

/// How a deploy went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeployState {
    Running,
    Succeeded,
    Failed,
}

impl DeployState {
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }
}

/// A version of a service put out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deploy {
    pub id: String,
    pub service: String,
    pub version: String,
    pub at: i64,
    pub by: String,
    pub state: DeployState,
    pub note: String,
}

fn parts(version: &str) -> [u64; 3] {
    let mut parts = version.trim_start_matches('v').split('.');
    std::array::from_fn(|_| parts.next().and_then(|part| part.parse().ok()).unwrap_or(0))
}

/// A version one patch on: `v2.41.2` gives `v2.41.3`.
pub fn next_version(version: &str) -> String {
    let [major, minor, patch] = parts(version);
    format!("v{major}.{minor}.{}", patch + 1)
}

/// A version one patch before, never below zero.
pub fn previous_version(version: &str) -> String {
    let [major, minor, patch] = parts(version);
    format!("v{major}.{minor}.{}", patch.saturating_sub(1))
}

/// Whether a version is written as `v1.2.3`.
pub fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text
        .strip_prefix('v')
        .map(|rest| rest.split('.').collect())
        .unwrap_or_default();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

const DEPLOY_NOTES: [&str; 5] = [
    "Faster pages of results",
    "Retries on a failed upload step",
    "A fix for a slow validate step",
    "Smaller exports",
    "Logs in the new format",
];

/// Each service's last three, the middle one failed for every third service.
pub fn seed_deploys(now: i64) -> Vec<Deploy> {
    SERVICES
        .iter()
        .enumerate()
        .flat_map(|(service_index, service)| {
            (0..3usize).map(move |back| {
                let mut version = service.version.to_owned();
                for _ in 0..back {
                    version = previous_version(&version);
                }
                Deploy {
                    id: format!("deploy-{}-{back}", service.id),
                    service: service.id.into(),
                    version,
                    at: now - (back as i64 * 30 + service_index as i64 * 4 + 5) * (DAY / 10),
                    by: PEOPLE[(service_index + back) % PEOPLE.len()].into(),
                    state: if back == 1 && service_index % 3 == 0 {
                        DeployState::Failed
                    } else {
                        DeployState::Succeeded
                    },
                    note: DEPLOY_NOTES[(service_index + back) % DEPLOY_NOTES.len()].into(),
                }
            })
        })
        .collect()
}

macro_rules! rows {
    ($($row:ty),*) => {
        $(impl Row for $row {
            fn id(&self) -> &str {
                &self.id
            }
        })*
    };
}

rows!(Incident, Maintenance, Deploy, OnCall, Shift, Handover, Subscriber);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_read_and_counted() {
        assert!(is_version("v1.2.3") && is_version("v10.0.12"));
        for bad in ["", "1.2.3", "v1.2", "v1.2.x", "v1..3", "v1.2.3.4"] {
            assert!(!is_version(bad), "{bad}");
        }
        assert_eq!(next_version("v5.0.4"), "v5.0.5");
        assert_eq!(previous_version("v5.0.0"), "v5.0.0");
    }

    #[test]
    fn an_incident_resolved_and_opened_again_forgets_when_it_ended() {
        let rows = seed_incidents(0);
        assert_eq!(next_code(&rows), "INC-42");
        let mut row = rows[0].clone();
        row.post(State::Resolved, "Done.", "ada", 5);
        assert_eq!((row.open(), row.resolved), (false, Some(5)));
        row.post(State::Investigating, "Again.", "ada", 9);
        assert_eq!((row.open(), row.resolved, row.updates.len()), (true, None, 5));
    }

    #[test]
    fn a_shift_is_kept_as_its_day() {
        let shift = &seed_shifts(Day::parse("2026-11-18").unwrap())[2];
        let kept = serde_json::to_string(shift).unwrap();
        assert!(kept.contains("\"2026-11-16\""), "{kept}");
        assert_eq!(&serde_json::from_str::<Shift>(&kept).unwrap(), shift);
    }
}

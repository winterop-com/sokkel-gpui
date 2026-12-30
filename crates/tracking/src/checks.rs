//! Health checks of a server as data. A check gives the path of the request, the necessary answer,
//! and the limits for the latency. The app sends the request, or uses a
//! [`FeedRequest`](crate::FeedRequest). Then [`Check::evaluate`] gives whether the server is up,
//! degraded or down, and the reason.
//!
//! A [`StatusMonitor`] keeps the status stable during a sequence of results. Thus an app raises an
//! alert when the status changes, and not at every slow answer.

use std::iter::once;
use std::ops::RangeInclusive;
use std::time::Duration;

use gpui::{App, SharedString};
use regex::Regex;
use serde_json::Value;
use sokkel_gpui::{millis, word};

/// The necessary value at a path in the JSON body.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonRule {
    /// The value must only be present.
    Present,
    Equals(Value),
    /// The value, written as text, must match a regular expression.
    Matches(SharedString),
}

/// One request to a server, and the necessary answer. By default, the status must be from 200 to
/// 299.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// The id of the check. It is unique among the checks of a server.
    pub id: SharedString,
    /// The text for the check in a list.
    pub label: SharedString,
    /// The path of the request, below the server's base address. An empty path is the base address
    /// itself.
    pub path: SharedString,
    /// Whether the check requests only the head.
    pub head: bool,
    pub headers: Vec<(SharedString, SharedString)>,
    /// Whether the request includes the credentials that the app has for the server.
    pub credentials: bool,
    statuses: Vec<RangeInclusive<u16>>,
    body: Option<SharedString>,
    json: Vec<(SharedString, JsonRule)>,
    slow: Option<Duration>,
    /// The time after which an answer counts as no answer. An app stops the request at this time.
    pub patience: Option<Duration>,
    capture: Vec<(SharedString, SharedString)>,
}

impl Check {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            path: path.into(),
            head: false,
            headers: Vec::new(),
            credentials: false,
            statuses: once(200..=299).collect(),
            body: None,
            json: Vec::new(),
            slow: None,
            patience: None,
            capture: Vec::new(),
        }
    }

    /// A check for any server that answers through HTTP. The base address must answer with a status
    /// from 200 to 399. The server is slow after one second, and down after ten seconds.
    pub fn http(cx: &App) -> Self {
        Self::new("http", word(cx, "check.answers"), "")
            .statuses(once(200..=399))
            .slow_after(Duration::from_secs(1))
            .patience(Duration::from_secs(10))
    }

    pub fn head(mut self) -> Self {
        self.head = true;
        self
    }

    pub fn header(mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn credentials(mut self) -> Self {
        self.credentials = true;
        self
    }

    /// Sets the one status that passes.
    pub fn status(self, status: u16) -> Self {
        self.statuses(once(status..=status))
    }

    /// Sets the statuses that pass.
    pub fn statuses(mut self, statuses: impl IntoIterator<Item = RangeInclusive<u16>>) -> Self {
        self.statuses = statuses.into_iter().collect();
        self
    }

    /// Adds text that must be in the body.
    pub fn body(mut self, text: impl Into<SharedString>) -> Self {
        self.body = Some(text.into());
        self
    }

    /// Adds a value that must be in the JSON body, at a path in the form for [`read_path`].
    pub fn json(mut self, path: impl Into<SharedString>, rule: JsonRule) -> Self {
        self.json.push((path.into(), rule));
        self
    }

    /// Sets the time after which an answer gives a degraded server.
    pub fn slow_after(mut self, latency: Duration) -> Self {
        self.slow = Some(latency);
        self
    }

    /// Sets the time after which an answer counts as no answer. The server is then down.
    pub fn patience(mut self, latency: Duration) -> Self {
        self.patience = Some(latency);
        self
    }

    /// Reads a value from the JSON body, to show beside the result.
    pub fn capture(mut self, name: impl Into<SharedString>, path: impl Into<SharedString>) -> Self {
        self.capture.push((name.into(), path.into()));
        self
    }

    /// The address of the request: its path below the base address of the server. The slashes at
    /// the end of the base address and the start of the path do not matter.
    pub fn address(&self, base: &str) -> String {
        let path = self.path.as_ref();
        if has_scheme(path) {
            return path.into();
        }
        let root = base.trim_end_matches('/');
        match path.chars().next() {
            None => root.into(),
            Some('?' | '#') => format!("{root}{path}"),
            Some(_) => format!("{root}/{}", path.trim_start_matches('/')),
        }
    }

    /// The result of the check for the answer to its request. The server is down in these cases:
    ///
    /// - there is no answer
    /// - the status, the body or a value is wrong
    /// - the answer takes longer than the patience of the check
    ///
    /// A slow answer gives a degraded server.
    pub fn evaluate(&self, response: &CheckResponse) -> CheckResult {
        let read = match &response.json {
            Some(json) => Some(json.clone()),
            None if self.json.is_empty() && self.capture.is_empty() => None,
            // a body that is not JSON has no value, also not at its root
            None => serde_json::from_str::<Value>(response.body.as_deref().unwrap_or("")).ok(),
        };
        let fault = self.fault(response, read.as_ref());
        let status = match &fault {
            None => CheckStatus::Up,
            Some((status, _)) => *status,
        };
        let down = status == CheckStatus::Down;
        let values = self.capture.iter().filter_map(|(name, path)| {
            let value = read_path(read.as_ref()?, path).filter(|value| !value.is_array() && !value.is_object())?;
            Some((name.clone(), value.clone()))
        });
        CheckResult {
            check: self.id.clone(),
            seen: Observation {
                status,
                at: response.at,
                latency: response.latency,
            },
            http_status: response.status,
            values: if down { Vec::new() } else { values.collect() },
            failure: fault.map(|(_, failure)| failure),
        }
    }

    fn fault(&self, response: &CheckResponse, read: Option<&Value>) -> Option<(CheckStatus, CheckFailure)> {
        let down = |reason, expected: Option<String>, actual: Option<String>| {
            let failure = CheckFailure {
                reason,
                expected: expected.map(Into::into),
                actual: actual.map(Into::into),
                path: None,
            };
            Some((CheckStatus::Down, failure))
        };
        let Some(status) = response.status else {
            let why = response.error.as_ref().filter(|why| !why.is_empty());
            return down(CheckReason::Unreachable, None, why.map(ToString::to_string));
        };
        if !self.statuses.iter().any(|range| range.contains(&status)) {
            let wanted = self.statuses.iter().map(|range| match (range.start(), range.end()) {
                (from, to) if from == to => from.to_string(),
                (from, to) => format!("{from}-{to}"),
            });
            let wanted = wanted.collect::<Vec<_>>().join(", ");
            return down(CheckReason::Status, Some(wanted), Some(status.to_string()));
        }
        if let Some(text) = &self.body
            && !response.body.as_deref().unwrap_or("").contains(text.as_ref())
        {
            return down(CheckReason::Body, Some(text.to_string()), None);
        }
        for (path, rule) in &self.json {
            let value = read.and_then(|read| read_path(read, path));
            let (passes, wanted) = match rule {
                JsonRule::Present => (value.is_some(), None),
                JsonRule::Equals(wanted) => (value.is_some_and(|value| same(value, wanted)), Some(written(wanted))),
                JsonRule::Matches(pattern) => {
                    let value = value.filter(|value| !value.is_array() && !value.is_object());
                    let fits =
                        Regex::new(pattern).is_ok_and(|fits| value.is_some_and(|value| fits.is_match(&written(value))));
                    (fits, Some(format!("/{pattern}/")))
                }
            };
            if !passes {
                let (status, failure) = down(CheckReason::Json, wanted, Some(value.map_or("nothing".into(), written)))?;
                let path = Some(path.clone());
                return Some((status, CheckFailure { path, ..failure }));
            }
        }
        let latency = response.latency?;
        let past = |bound: Option<Duration>| bound.filter(|bound| latency > *bound);
        let bounds = [
            (past(self.patience), CheckStatus::Down),
            (past(self.slow), CheckStatus::Degraded),
        ];
        let (bound, status) = bounds.into_iter().find_map(|(bound, status)| Some((bound?, status)))?;
        let written = |span: Duration| Some(format!("{} ms", (span.as_secs_f64() * 1000.0).round()));
        let (_, failure) = down(CheckReason::Latency, written(bound), written(latency))?;
        Some((status, failure))
    }
}

/// Whether an address starts with a scheme, such as `https://`. An address in the query of a path does not count.
fn has_scheme(address: &str) -> bool {
    address.split_once("://").is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

/// Whether two values are the same, a whole number written either way among them.
fn same(a: &Value, b: &Value) -> bool {
    a == b || (a.is_number() && a.as_f64() == b.as_f64())
}

/// A value as a failure says it.
fn written(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

/// The value at a path in a JSON value. The path has dots between the keys. A position in a list is
/// in brackets or is a key (`database.name`, `services[0].id`, `services.0.id`). The path can start
/// with `$`.
pub fn read_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let path = path.strip_prefix('$').unwrap_or(path);
    let mut keys = path.split(['.', '[', ']']).filter(|key| !key.is_empty());
    keys.try_fold(value, |at, key| match at {
        Value::Array(list) => list.get(key.parse::<usize>().ok()?),
        Value::Object(fields) => fields.get(key),
        _ => None,
    })
}

/// The answer to the request of a check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckResponse {
    /// The time of the request.
    pub at: i64,
    /// The HTTP status. It is `None` when there was no answer.
    pub status: Option<u16>,
    pub body: Option<String>,
    /// The body as JSON, if it has already been read.
    pub json: Option<Value>,
    pub latency: Option<Duration>,
    /// The reason that there was no answer: a refused connection, a name that did not resolve, a
    /// timeout.
    pub error: Option<SharedString>,
    /// The number of requests that the server still accepts for now, from its
    /// `X-RateLimit-Remaining`.
    pub remaining: Option<u32>,
    /// The time until which the answer is valid, from its `Expires`. Do not send the request again
    /// before that time.
    pub expires: Option<i64>,
    /// The `Last-Modified` of the answer, as the server wrote it. Send it back as
    /// `If-Modified-Since`.
    pub modified: Option<SharedString>,
}

/// The status of a server, from the best to the worst. A status that is not known yet is between
/// them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CheckStatus {
    Up,
    #[default]
    Unknown,
    Degraded,
    Down,
}

impl CheckStatus {
    /// Every status, in the order of a list in a filter.
    pub const ALL: [Self; 4] = [Self::Up, Self::Degraded, Self::Down, Self::Unknown];

    pub fn name(self, cx: &App) -> SharedString {
        let id = match self {
            Self::Up => "check.statuses.up",
            Self::Unknown => "check.statuses.unknown",
            Self::Degraded => "check.statuses.degraded",
            Self::Down => "check.statuses.down",
        };
        word(cx, id)
    }
}

/// The part of a check that an answer failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckReason {
    Unreachable,
    Status,
    Body,
    Json,
    Latency,
}

impl CheckReason {
    pub fn name(self, cx: &App) -> SharedString {
        let id = match self {
            Self::Unreachable => "check.reasons.unreachable",
            Self::Status => "check.reasons.status",
            Self::Body => "check.reasons.body",
            Self::Json => "check.reasons.json",
            Self::Latency => "check.reasons.latency",
        };
        word(cx, id)
    }
}

/// The reason that a check did not pass, with the expected value and the value in the answer.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckFailure {
    pub reason: CheckReason,
    pub expected: Option<SharedString>,
    pub actual: Option<SharedString>,
    /// The path of the JSON value that was wrong.
    pub path: Option<SharedString>,
}

/// One observation of a server: its status at a time, and the latency of its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observation {
    pub status: CheckStatus,
    pub at: i64,
    pub latency: Option<Duration>,
}

/// The result of a check for one answer.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    /// The id of the check.
    pub check: SharedString,
    pub seen: Observation,
    pub http_status: Option<u16>,
    /// The reason that the server is not up.
    pub failure: Option<CheckFailure>,
    /// The values that the check captured from the body, by name.
    pub values: Vec<(SharedString, Value)>,
}

/// Combines observations that were made together into one, with the worst status, the latest time
/// and the highest latency. The result is `None` when there are none.
pub fn combine(seen: impl IntoIterator<Item = Observation>) -> Option<Observation> {
    seen.into_iter().reduce(|a, b| Observation {
        status: a.status.max(b.status),
        at: a.at.max(b.at),
        latency: a.latency.max(b.latency),
    })
}

/// A change of status, for an alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusChange {
    pub from: CheckStatus,
    pub to: CheckStatus,
    /// The time of the observation that caused the change.
    pub at: i64,
}

/// The latency of the answers in a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatencySummary {
    pub mean: Duration,
    pub median: Duration,
    /// The latency that 95 of 100 answers do not exceed.
    pub p95: Duration,
    pub min: Duration,
    pub max: Duration,
}

/// The status of a server in a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatusSummary {
    pub status: CheckStatus,
    /// The time when the status started.
    pub since: Option<i64>,
    pub last: Option<Observation>,
    /// The number of observations in the window.
    pub count: usize,
    /// The share of the observations that were not down, from 0 to 1. It is `None` for an empty
    /// window.
    pub uptime: Option<f64>,
    /// The latency of the observations in the window. It is `None` when none of them has a latency.
    pub latency: Option<LatencySummary>,
}

/// Monitors one server, or one of its checks, and keeps the status stable between its observations.
/// Thus one slow or lost answer causes no alert, and one good answer ends an alert.
///
/// - The status becomes down after three observations in sequence that were down.
/// - It becomes degraded after three observations in sequence that were not up.
/// - It gets better at the first observation that is better.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusMonitor {
    failures: usize,
    recoveries: usize,
    window: Duration,
    status: CheckStatus,
    since: Option<i64>,
    /// Oldest first.
    seen: Vec<Observation>,
}

impl Default for StatusMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusMonitor {
    pub fn new() -> Self {
        Self {
            failures: 3,
            recoveries: 1,
            window: Duration::from_secs(3600),
            status: CheckStatus::Unknown,
            since: None,
            seen: Vec::new(),
        }
    }

    /// Sets the number of observations in sequence that must be worse than the status before it
    /// gets worse. The default is 3.
    pub fn failures(mut self, failures: usize) -> Self {
        self.failures = failures.max(1);
        self
    }

    /// Sets the number of observations in sequence that must be better than the status before it
    /// gets better. The default is 1.
    pub fn recoveries(mut self, recoveries: usize) -> Self {
        self.recoveries = recoveries.max(1);
        self
    }

    /// Sets the length of the window for the uptime and the latency. The default is one hour.
    pub fn window(mut self, window: Duration) -> Self {
        self.window = window;
        self
    }

    pub fn status(&self) -> CheckStatus {
        self.status
    }

    /// Adds one observation. Add them in the order in which they were made. The result is the
    /// change, when the observation causes a new status.
    pub fn push(&mut self, observation: Observation) -> Option<StatusChange> {
        self.seen.push(observation);
        // the runs are counted over the latest, which are kept even when the window has passed them
        let from = observation.at.saturating_sub(millis(self.window));
        let past = self.seen.iter().take_while(|each| each.at <= from).count();
        let spare = self.seen.len().saturating_sub(self.failures.max(self.recoveries));
        self.seen.drain(..past.min(spare));
        let next = self.settled();
        if next == self.status {
            return None;
        }
        let from = std::mem::replace(&mut self.status, next);
        self.since = Some(observation.at);
        Some(StatusChange {
            from,
            to: next,
            at: observation.at,
        })
    }

    fn settled(&self) -> CheckStatus {
        use CheckStatus::{Degraded, Down, Up};
        let run = |holds: fn(CheckStatus) -> bool| self.seen.iter().rev().take_while(|each| holds(each.status)).count();
        if run(|each| each == Down) >= self.failures {
            Down
        } else if run(|each| each == Up) >= self.recoveries {
            Up
        } else if self.status == Down {
            let better = run(|each| each != Down) >= self.recoveries;
            if better { Degraded } else { Down }
        } else if run(|each| each != Up) >= self.failures {
            Degraded
        } else {
            self.status
        }
    }

    /// The status of the server in the window that ends at `now`, or at the latest observation.
    pub fn summary(&self, now: impl Into<Option<i64>>) -> StatusSummary {
        let last = self.seen.last().copied();
        let mut summary = StatusSummary {
            status: self.status,
            since: self.since,
            last,
            ..StatusSummary::default()
        };
        let Some(end) = now.into().or(last.map(|last| last.at)) else {
            return summary;
        };
        let from = end.saturating_sub(millis(self.window));
        let within = self.seen.iter().filter(|each| each.at > from && each.at <= end);
        let within = within.collect::<Vec<_>>();
        summary.count = within.len();
        if within.is_empty() {
            return summary;
        }
        let standing = within.iter().filter(|each| each.status != CheckStatus::Down).count();
        summary.uptime = Some(standing as f64 / within.len() as f64);
        let mut took = within.iter().filter_map(|each| each.latency).collect::<Vec<_>>();
        took.sort();
        if let ([min, ..], [.., max]) = (&took[..], &took[..]) {
            let count = took.len();
            let nearest = (0.95 * count as f64).ceil() as usize;
            summary.latency = Some(LatencySummary {
                mean: took.iter().sum::<Duration>() / count as u32,
                median: (took[(count - 1) / 2] + took[count / 2]) / 2,
                p95: took[nearest.max(1) - 1],
                min: *min,
                max: *max,
            });
        }
        summary
    }

    /// Removes all observations. The status is unknown again.
    pub fn clear(&mut self) {
        self.seen.clear();
        (self.status, self.since) = (CheckStatus::Unknown, None);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const AT: i64 = 1_795_200_000_000;
    const MINUTE: i64 = 60_000;

    fn millis(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn health() -> Value {
        json!({
            "status": "ok", "version": "4.12.0", "database": { "connected": true, "replica": null },
            "services": [{ "name": "worker", "queue": { "depth": 3 } }, { "name": "scheduler", "queue": { "depth": 0 } }],
        })
    }

    fn check() -> Check {
        Check::new("health", "Health", "/health")
            .status(200)
            .body("\"status\":\"ok\"")
            .json("database.connected", JsonRule::Equals(true.into()))
            .slow_after(millis(500))
            .patience(millis(5000))
            .capture("version", "version")
            .capture("depth", "services[0].queue.depth")
            .capture("services", "services")
    }

    fn answer() -> CheckResponse {
        CheckResponse {
            at: AT,
            status: Some(200),
            body: Some(health().to_string()),
            latency: Some(millis(120)),
            ..CheckResponse::default()
        }
    }

    /// The reason, what was expected and what came.
    #[track_caller]
    fn fails(check: Check, response: CheckResponse, reason: CheckReason, expected: Option<&str>, actual: Option<&str>) {
        let found = check.evaluate(&response);
        assert_eq!(found.seen.status, CheckStatus::Down);
        let failure = found.failure.expect("a failure");
        assert_eq!(
            (failure.reason, failure.expected.as_deref(), failure.actual.as_deref()),
            (reason, expected, actual)
        );
    }

    #[test]
    fn a_value_is_read_by_its_path() {
        let health = health();
        let read = |path| read_path(&health, path).cloned();
        assert_eq!(read("services[1].name"), Some("scheduler".into()));
        assert_eq!(read("services.1.queue.depth"), Some(0.into()));
        assert_eq!(read("$.database.replica"), Some(Value::Null));
        assert_eq!(read(""), Some(health.clone()));
        for nowhere in ["services[2].name", "services.first", "version.major", "build"] {
            assert_eq!(read(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn a_path_joins_a_base_address() {
        let address = |base, path: &'static str| Check::new("a", "A", path).address(base);
        assert_eq!(
            address("https://api.example.org/", "/health"),
            "https://api.example.org/health"
        );
        assert_eq!(
            address("https://example.org/harbor/", "api/me"),
            "https://example.org/harbor/api/me"
        );
        assert_eq!(address("https://example.org/harbor/", ""), "https://example.org/harbor");
        assert_eq!(
            address("https://example.org/harbor", "?ping=1"),
            "https://example.org/harbor?ping=1"
        );
        assert_eq!(
            address("https://example.org", "https://status.example.org/a"),
            "https://status.example.org/a"
        );
    }

    #[test]
    fn a_good_answer_is_up_with_its_values() {
        let found = check().evaluate(&answer());
        assert_eq!((found.seen.status, found.failure), (CheckStatus::Up, None));
        assert_eq!(
            found.values,
            [("version".into(), "4.12.0".into()), ("depth".into(), 3.into())]
        );
    }

    #[test]
    fn a_wrong_answer_is_down_and_says_why() {
        use CheckReason::*;
        let gone = CheckResponse {
            at: AT,
            error: Some("connection refused".into()),
            ..CheckResponse::default()
        };
        fails(check(), gone, Unreachable, None, Some("connection refused"));
        let ranges = check().statuses([200..=299, 304..=304]);
        let missing = CheckResponse {
            status: Some(404),
            ..answer()
        };
        fails(ranges, missing, Status, Some("200-299, 304"), Some("404"));
        let starting = CheckResponse {
            body: Some("starting".into()),
            ..answer()
        };
        fails(check(), starting.clone(), Body, Some("\"status\":\"ok\""), None);
        let plain = Check::new("a", "A", "");
        let version = |rule| plain.clone().json("version", rule);
        fails(version(JsonRule::Present), starting, Json, None, Some("nothing"));
        fails(
            version(JsonRule::Matches(r"^5\.".into())),
            answer(),
            Json,
            Some(r"/^5\./"),
            Some("4.12.0"),
        );
        fails(
            version(JsonRule::Matches("(".into())),
            answer(),
            Json,
            Some("/(/"),
            Some("4.12.0"),
        );
        fails(
            version(JsonRule::Equals(4.into())),
            answer(),
            Json,
            Some("4"),
            Some("4.12.0"),
        );
        let nothing = plain.json("database.replica", JsonRule::Equals(Value::Null));
        assert_eq!(nothing.evaluate(&answer()).seen.status, CheckStatus::Up);
    }

    #[test]
    fn a_slow_answer_is_degraded_and_then_down() {
        let after = |latency| {
            check().evaluate(&CheckResponse {
                latency: Some(latency),
                ..answer()
            })
        };
        assert_eq!(after(millis(500)).seen.status, CheckStatus::Up);
        let slow = after(Duration::from_micros(812_400));
        assert_eq!(slow.seen.status, CheckStatus::Degraded);
        assert_eq!(slow.values.len(), 2);
        assert_eq!(slow.failure.expect("a failure").actual.as_deref(), Some("812 ms"));
        assert_eq!(after(millis(5001)).seen.status, CheckStatus::Down);
    }

    #[test]
    fn several_observations_are_the_worst_of_them() {
        let seen = |status, at, latency: Option<u64>| Observation {
            status,
            at,
            latency: latency.map(millis),
        };
        let round = [
            seen(CheckStatus::Up, AT, Some(80)),
            seen(CheckStatus::Degraded, AT + 40, Some(1200)),
            seen(CheckStatus::Up, AT + 20, None),
        ];
        assert_eq!(combine(round), Some(seen(CheckStatus::Degraded, AT + 40, Some(1200))));
        assert_eq!(combine([]), None);
    }

    /// Observations a minute apart from a line of letters: `u` up, `s` slow, `d` down.
    fn observed(line: &str) -> impl Iterator<Item = Observation> {
        line.chars().enumerate().map(|(index, letter)| Observation {
            status: match letter {
                'u' => CheckStatus::Up,
                's' => CheckStatus::Degraded,
                _ => CheckStatus::Down,
            },
            at: AT + index as i64 * MINUTE,
            latency: match letter {
                'u' => Some(millis(100)),
                's' => Some(millis(1500)),
                _ => None,
            },
        })
    }

    /// The status after each observation of a line, `?` while it is not known.
    fn followed(line: &str, mut monitor: StatusMonitor) -> String {
        let letters = observed(line).map(|observation| {
            monitor.push(observation);
            match monitor.status() {
                CheckStatus::Up => 'u',
                CheckStatus::Degraded => 's',
                CheckStatus::Down => 'd',
                CheckStatus::Unknown => '?',
            }
        });
        letters.collect()
    }

    #[test]
    fn a_status_holds_steady_over_a_lost_answer() {
        for (line, statuses) in [
            ("uudduudddduu", "uuuuuuuudduu"),
            ("usssu", "uuusu"),
            ("usdsdddu", "uuusssdu"),
            // down improves to degraded at an answer that came, though slowly
            ("udddssu", "uuudssu"),
            ("ddd", "??d"),
        ] {
            assert_eq!(followed(line, StatusMonitor::new()), statuses, "{line}");
        }
        assert_eq!(followed("udu", StatusMonitor::new().failures(1)), "udu");
        assert_eq!(
            followed("uudddududuu", StatusMonitor::new().recoveries(2)),
            "?uuuddddddu"
        );
        let mut monitor = StatusMonitor::new();
        let change = observed("uddd").filter_map(|each| monitor.push(each)).last();
        assert_eq!(
            change,
            Some(StatusChange {
                from: CheckStatus::Up,
                to: CheckStatus::Down,
                at: AT + 3 * MINUTE,
            })
        );
    }

    #[test]
    fn a_window_gives_the_uptime_and_the_latency() {
        let mut monitor = StatusMonitor::new().window(Duration::from_secs(600));
        observed("uuuusdduuu").for_each(|each| {
            monitor.push(each);
        });
        let summary = monitor.summary(None);
        assert_eq!(
            (summary.count, summary.uptime, summary.since),
            (10, Some(0.8), Some(AT + 7 * MINUTE))
        );
        assert_eq!(
            summary.latency,
            Some(LatencySummary {
                mean: millis(275),
                median: millis(100),
                p95: millis(1500),
                min: millis(100),
                max: millis(1500),
            })
        );
        let later = monitor.summary(AT + 14 * MINUTE);
        assert_eq!((later.count, later.uptime), (5, Some(0.6)));
        assert_eq!(monitor.summary(AT + 60 * MINUTE).uptime, None);
        // answers an hour apart still add up to three in a row
        let mut slow = StatusMonitor::new().window(Duration::from_secs(60));
        let down = |hour: i64| Observation {
            status: CheckStatus::Down,
            at: AT + hour * 60 * MINUTE,
            latency: None,
        };
        assert_eq!(
            [0, 1, 2].map(|hour| slow.push(down(hour)).is_some()),
            [false, false, true]
        );
        slow.clear();
        assert_eq!(slow.summary(None), StatusSummary::default());
    }

    #[test]
    fn an_address_in_the_query_keeps_the_base_address() {
        let of = |path: &'static str| Check::new("page", "Page", path).address("https://tidevann.example.org/");
        let below = "https://tidevann.example.org/login?next=https://example.org/";
        assert_eq!(of("/login?next=https://example.org/"), below);
        assert_eq!(of("login?next=https://example.org/"), below);
        assert_eq!(of("https://example.org/up"), "https://example.org/up");
        assert_eq!(of("web+app://up"), "web+app://up");
    }

    #[test]
    fn a_body_that_is_not_json_has_no_value_at_its_root() {
        for path in ["", "$"] {
            let check = Check::new("page", "Page", "/").json(path, JsonRule::Present);
            let page = CheckResponse {
                body: Some("<!doctype html>".into()),
                ..answer()
            };
            fails(check.clone(), page, CheckReason::Json, None, Some("nothing"));
            assert_eq!(check.evaluate(&answer()).seen.status, CheckStatus::Up);
        }
    }

    #[test]
    fn a_window_without_an_end_keeps_each_observation() {
        let mut monitor = StatusMonitor::new().window(Duration::MAX);
        for at in 0..5 {
            monitor.push(Observation {
                status: CheckStatus::Up,
                at: AT + at * MINUTE,
                latency: None,
            });
        }
        let summary = monitor.summary(None);
        assert_eq!((summary.count, summary.uptime), (5, Some(1.0)));
    }
}

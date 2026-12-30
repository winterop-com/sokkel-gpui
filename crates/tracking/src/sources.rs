//! Sources as plugins, and the one engine that runs them. A source has a name, the time between two
//! reads, the checks for its answers, its live read, and a simulation that can replace it.
//!
//! The engine reads each source when it is due, and evaluates the answers. It keeps a stable status
//! for the source, and raises an alert when that status changes. When a live read fails, the source
//! shows its simulation, and its state gives that fact.
//!
//! The engine itself sends no request to a server. The app's read does that. The engine also has no
//! timer. The app calls [`SourceEngine::poll`] at any rate, and the engine reads only the sources
//! that are due.

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use gpui::{App, Context, SharedString, Task};

use crate::{
    Check, CheckResponse, CheckResult, CheckStatus, Observation, StatusChange, StatusMonitor, StatusSummary, combine,
};

/// The result of one read of a source.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceReading<T> {
    /// The answer for each check of the source, by the id of the check. A check without an answer counts as
    /// unanswered.
    pub responses: Vec<(SharedString, CheckResponse)>,
    /// The data of the read. Without it, the engine keeps the earlier data.
    pub data: Option<T>,
}

impl<T> SourceReading<T> {
    /// One answer for every check, and the data from it.
    pub fn new(checks: &[Check], response: CheckResponse, data: impl Into<Option<T>>) -> Self {
        let answers = checks.iter().map(|check| (check.id.clone(), response.clone()));
        Self {
            responses: answers.collect(),
            data: data.into(),
        }
    }
}

/// One source: a feed, a stream or a server. `T` is the type of the data, which is the same for all
/// sources of an app.
#[derive(Clone)]
pub struct Source<T> {
    id: SharedString,
    label: SharedString,
    interval: Duration,
    checks: Vec<Check>,
    read: Option<Rc<dyn Fn(i64, &mut App) -> Task<Result<SourceReading<T>>>>>,
    simulate: Option<Rc<dyn Fn(i64) -> SourceReading<T>>>,
    pause_hidden: bool,
}

impl<T> Source<T> {
    /// A source with the time `interval` between two reads. Never make it shorter than the limit of
    /// the source.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, interval: Duration) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            interval,
            checks: Vec::new(),
            read: None,
            simulate: None,
            pause_hidden: false,
        }
    }

    /// Sets the checks that the answers of a read must pass.
    pub fn checks(mut self, checks: impl IntoIterator<Item = Check>) -> Self {
        self.checks = checks.into_iter().collect();
        self
    }

    /// Reads the source live at a time. Without this, the source has only its simulation.
    pub fn read(mut self, read: impl Fn(i64, &mut App) -> Task<Result<SourceReading<T>>> + 'static) -> Self {
        self.read = Some(Rc::new(read));
        self
    }

    /// Sets the simulation of the source. The engine reads it when there is no live read, when live
    /// is off, and when a live read gives the status down.
    pub fn simulate(mut self, simulate: impl Fn(i64) -> SourceReading<T> + 'static) -> Self {
        self.simulate = Some(Rc::new(simulate));
        self
    }

    /// Stops the live reads of the source while the window of the app is hidden. Use this for a source with a limit
    /// on its requests.
    pub fn pause_hidden(mut self) -> Self {
        self.pause_hidden = true;
        self
    }
}

/// The origin of the data that a source shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceMode {
    Live,
    Simulated,
    /// The source is off.
    Off,
}

/// The state of one source.
#[derive(Clone, Debug)]
pub struct SourceState {
    pub id: SharedString,
    pub label: SharedString,
    pub interval: Duration,
    /// Whether the engine reads the source.
    pub enabled: bool,
    /// Whether the engine uses the live read of the source.
    pub live: bool,
    pub mode: SourceMode,
    /// Whether the simulation replaces a live read that failed.
    pub fallback: bool,
    /// The result of each check in the last read.
    pub results: Vec<CheckResult>,
    /// The latency of the slowest answer in each of the last reads, oldest first. It is `None` for
    /// a read without an answer.
    pub latency: VecDeque<Option<Duration>>,
    pub read_at: Option<i64>,
    /// The time when the source is due again.
    pub next_at: Option<i64>,
    /// The error of the last read, when the full read failed.
    pub error: Option<SharedString>,
    /// The changes of the status, oldest first.
    pub transitions: VecDeque<StatusChange>,
    /// A number that increases with each change of the data. With it, a view knows when to get the
    /// data again.
    pub version: usize,
    monitor: StatusMonitor,
    reading: bool,
}

impl SourceState {
    pub fn status(&self) -> CheckStatus {
        self.monitor.status()
    }

    /// The uptime and the latency in the window of the monitor.
    pub fn summary(&self) -> StatusSummary {
        self.monitor.summary(None)
    }

    /// Whether a read is in progress.
    pub fn is_reading(&self) -> bool {
        self.reading
    }

    /// What a failed check says of itself, for an alert.
    fn reason(&self) -> Option<SharedString> {
        let failed = |down: bool| {
            let mut results = self.results.iter();
            results.find(|result| match result.seen.status {
                CheckStatus::Down => true,
                CheckStatus::Up => false,
                _ => !down,
            })
        };
        let failure = failed(true).or(failed(false))?.failure.as_ref()?;
        let reason = format!("{:?}", failure.reason).to_lowercase();
        Some(match failure.actual.as_ref().or(failure.expected.as_ref()) {
            Some(what) => format!("{reason}: {what}").into(),
            None => reason.into(),
        })
    }
}

/// An alert for a change of a source's status. The engine raises it one time for each change.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAlert {
    /// The id and the label of the source, in this field and the next.
    pub source: SharedString,
    pub label: SharedString,
    pub change: StatusChange,
    /// The reason that the source is not up, from the check that failed.
    pub reason: Option<SharedString>,
}

/// How many changes of status a source keeps.
const TRANSITIONS: usize = 50;

struct Slot<T> {
    source: Source<T>,
    state: SourceState,
    data: Option<T>,
    /// The read under way; one a switch overtakes is dropped with it.
    task: Option<Task<()>>,
}

/// Runs a list of sources, as an entity that notifies after each change.
pub struct SourceEngine<T> {
    slots: Vec<Slot<T>>,
    alerts: VecDeque<SourceAlert>,
    monitor: StatusMonitor,
    history: usize,
    most_alerts: usize,
}

impl<T: 'static> SourceEngine<T> {
    pub fn new(sources: impl IntoIterator<Item = Source<T>>) -> Self {
        let monitor = StatusMonitor::new();
        let slots = sources.into_iter().map(|source| {
            let live = source.read.is_some();
            let state = SourceState {
                id: source.id.clone(),
                label: source.label.clone(),
                interval: source.interval,
                enabled: true,
                live,
                mode: if live { SourceMode::Live } else { SourceMode::Simulated },
                fallback: false,
                results: Vec::new(),
                latency: VecDeque::new(),
                read_at: None,
                next_at: None,
                error: None,
                transitions: VecDeque::new(),
                version: 0,
                monitor: monitor.clone(),
                reading: false,
            };
            Slot {
                source,
                state,
                data: None,
                task: None,
            }
        });
        Self {
            slots: slots.collect(),
            alerts: VecDeque::new(),
            monitor,
            history: 40,
            most_alerts: 100,
        }
    }

    /// Sets the monitor with which every source starts. It gives the number of failures in sequence
    /// that cause a change, and the length of the window.
    pub fn monitor(mut self, monitor: StatusMonitor) -> Self {
        for slot in &mut self.slots {
            slot.state.monitor = monitor.clone();
        }
        self.monitor = monitor;
        self
    }

    /// Sets the number of reads for which each source stores the latency. The default is 40.
    pub fn history(mut self, reads: usize) -> Self {
        self.history = reads.max(1);
        self
    }

    /// Sets the maximum number of stored alerts. The default is 100.
    pub fn most_alerts(mut self, alerts: usize) -> Self {
        self.most_alerts = alerts.max(1);
        self
    }

    /// The state of every source, in the given order.
    pub fn sources(&self) -> impl Iterator<Item = &SourceState> {
        self.slots.iter().map(|slot| &slot.state)
    }

    pub fn source(&self, id: &str) -> Option<&SourceState> {
        self.sources().find(|state| state.id == id)
    }

    /// The data from the last read of a source.
    pub fn data(&self, id: &str) -> Option<&T> {
        self.slot(id)?.data.as_ref()
    }

    /// The alerts, newest first.
    pub fn alerts(&self) -> impl Iterator<Item = &SourceAlert> {
        self.alerts.iter()
    }

    fn slot(&self, id: &str) -> Option<&Slot<T>> {
        self.slots.iter().find(|slot| slot.source.id == id)
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.slots.iter().position(|slot| slot.source.id == id)
    }

    /// Reads every source that is due at `now`. While the app is `hidden`, the engine skips a
    /// source with [`Source::pause_hidden`].
    pub fn poll(&mut self, now: i64, hidden: bool, cx: &mut Context<Self>) {
        for at in 0..self.slots.len() {
            let Slot { source, state, .. } = &self.slots[at];
            // by whether the live read is wanted, not by what is shown: one fallen back still reads live
            let resting = hidden && source.pause_hidden && state.live;
            if !resting && state.next_at.is_none_or(|next| now >= next) {
                self.read(at, now, cx);
            }
        }
    }

    /// Reads one source now, also when it is not due. It does nothing while a read of the source is
    /// in progress.
    pub fn refresh(&mut self, id: &str, now: i64, cx: &mut Context<Self>) {
        if let Some(at) = self.place(id) {
            self.read(at, now, cx);
        }
    }

    /// Turns a source on or off. Off removes its data and its status.
    pub fn set_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        self.switch(
            id,
            |state| std::mem::replace(&mut state.enabled, enabled) != enabled,
            cx,
        );
    }

    /// Sets whether the engine uses the live read of a source. Without it, the engine reads only
    /// the simulation.
    pub fn set_live(&mut self, id: &str, live: bool, cx: &mut Context<Self>) {
        let live = live && self.slot(id).is_some_and(|slot| slot.source.read.is_some());
        self.switch(id, |state| std::mem::replace(&mut state.live, live) != live, cx);
    }

    /// Gives a source other checks, for example when a server has more answers after a sign-in.
    /// They apply from the next read. Until then, the state of the source stays the same.
    pub fn set_checks(&mut self, id: &str, checks: impl IntoIterator<Item = Check>) {
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.source.id == id) {
            slot.source.checks = checks.into_iter().collect();
        }
    }

    /// The checks that the answers of a source must pass.
    pub fn checks(&self, id: &str) -> &[Check] {
        self.slot(id).map_or(&[], |slot| &slot.source.checks)
    }

    /// Forgets what a source read and how it stood, when `change` changed it.
    fn switch(&mut self, id: &str, change: impl FnOnce(&mut SourceState) -> bool, cx: &mut Context<Self>) {
        let monitor = self.monitor.clone();
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.source.id == id) else {
            return;
        };
        if !change(&mut slot.state) {
            return;
        }
        (slot.data, slot.task) = (None, None);
        let state = &mut slot.state;
        state.mode = match (state.enabled, state.live) {
            (false, _) => SourceMode::Off,
            (true, true) => SourceMode::Live,
            (true, false) => SourceMode::Simulated,
        };
        state.fallback = false;
        state.monitor = monitor;
        state.results.clear();
        state.latency.clear();
        (state.read_at, state.next_at, state.error) = (None, None, None);
        state.reading = false;
        state.version += 1;
        cx.notify();
    }

    fn read(&mut self, at: usize, now: i64, cx: &mut Context<Self>) {
        let Slot {
            source, state, task, ..
        } = &mut self.slots[at];
        if !state.enabled || state.reading {
            return;
        }
        let Some(read) = source.read.as_ref().filter(|_| state.live) else {
            let reading = source.simulate.as_ref().map(|simulate| simulate(now));
            let reading = reading.ok_or_else(|| anyhow::anyhow!("The source has nothing to read."));
            return self.take(at, now, reading, cx);
        };
        let answer = read(now, cx);
        state.reading = true;
        *task = Some(cx.spawn(async move |this, cx| {
            let reading = answer.await;
            this.update(cx, |this, cx| this.take(at, now, reading, cx)).ok();
        }));
        cx.notify();
    }

    /// Takes what a read gave: judges it, moves the monitor, and falls back to the simulation when
    /// a live read came back down.
    fn take(&mut self, at: usize, now: i64, reading: Result<SourceReading<T>>, cx: &mut Context<Self>) {
        let (history, most_alerts) = (self.history, self.most_alerts);
        let Slot {
            source, state, data, ..
        } = &mut self.slots[at];
        let error = reading
            .as_ref()
            .err()
            .map(|error| SharedString::from(error.to_string()));
        let reading = reading.ok();
        let answers = reading.as_ref().map_or(&[][..], |reading| &reading.responses);
        let results = source.checks.iter().map(|check| {
            let answer = answers.iter().find(|(id, _)| *id == check.id);
            match answer {
                Some((_, response)) => check.evaluate(response),
                None => check.evaluate(&CheckResponse {
                    at: now,
                    error: error.clone().or(Some("No answer came.".into())),
                    ..CheckResponse::default()
                }),
            }
        });
        state.results = results.collect();
        let observation = combine(state.results.iter().map(|result| result.seen)).unwrap_or(Observation {
            status: if reading.is_some() {
                CheckStatus::Up
            } else {
                CheckStatus::Down
            },
            at: now,
            latency: None,
        });
        let change = state.monitor.push(observation);
        // a live read that came back down gives way to the simulation, read for its data alone
        state.fallback = state.live && observation.status == CheckStatus::Down;
        state.mode = match state.live && !state.fallback {
            true => SourceMode::Live,
            false => SourceMode::Simulated,
        };
        let read = match state.fallback {
            true => source.simulate.as_ref().and_then(|simulate| simulate(now).data),
            false => reading.and_then(|reading| reading.data),
        };
        if read.is_some() {
            *data = read;
            state.version += 1;
        }
        state.latency.push_back(observation.latency);
        let past = state.latency.len().saturating_sub(history);
        state.latency.drain(..past);
        state.read_at = Some(now);
        state.next_at = Some(now.saturating_add(sokkel_gpui::millis(source.interval)));
        state.error = error;
        state.reading = false;
        if let Some(change) = change {
            state.transitions.push_back(change);
            let past = state.transitions.len().saturating_sub(TRANSITIONS);
            state.transitions.drain(..past);
            // a first status that is up is no news
            if (change.from, change.to) != (CheckStatus::Unknown, CheckStatus::Up) {
                self.alerts.push_front(SourceAlert {
                    source: state.id.clone(),
                    label: state.label.clone(),
                    change,
                    reason: state.reason().filter(|_| change.to != CheckStatus::Up),
                });
                self.alerts.truncate(most_alerts);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use anyhow::anyhow;
    use gpui::{AppContext as _, Entity, TestAppContext};

    use super::*;

    const MINUTE: i64 = 60_000;

    fn answer(at: i64, status: Option<u16>, latency: u64) -> CheckResponse {
        CheckResponse {
            at,
            status,
            latency: status.map(|_| Duration::from_millis(latency)),
            error: status.is_none().then(|| "refused".into()),
            ..CheckResponse::default()
        }
    }

    fn check() -> Check {
        Check::new("feed", "Feed answers", "").status(200)
    }

    /// Earthquakes whose live reads answer what is queued, `None` for no answer, and whose
    /// simulation always answers.
    fn quakes(queue: &[Option<u16>]) -> Source<String> {
        let queue = Rc::new(RefCell::new(queue.iter().copied().collect::<VecDeque<_>>()));
        Source::new("quakes", "Earthquakes", Duration::from_secs(60))
            .checks([check()])
            .read(move |at, _| {
                let status = queue.borrow_mut().pop_front().flatten();
                let data = (status == Some(200)).then(|| format!("live {at}"));
                Task::ready(Ok(SourceReading::new(&[check()], answer(at, status, 100), data)))
            })
            .simulate(|at| SourceReading::new(&[check()], answer(at, Some(200), 40), format!("simulated {at}")))
    }

    fn engine(cx: &mut TestAppContext, source: Source<String>) -> Entity<SourceEngine<String>> {
        cx.new(|_| SourceEngine::new([source]))
    }

    /// Polls at a moment and gives what the source then holds.
    fn poll(engine: &Entity<SourceEngine<String>>, now: i64, cx: &mut TestAppContext) -> Option<String> {
        engine.update(cx, |engine, cx| engine.poll(now, false, cx));
        cx.run_until_parked();
        engine.read_with(cx, |engine, _| engine.data("quakes").cloned())
    }

    fn state(engine: &Entity<SourceEngine<String>>, cx: &mut TestAppContext) -> SourceState {
        engine.read_with(cx, |engine, _| engine.source("quakes").expect("a source").clone())
    }

    #[gpui::test]
    fn a_source_is_read_when_it_is_due(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[Some(200), Some(200)]));
        poll(&engine, 0, cx);
        assert_eq!(poll(&engine, MINUTE / 2, cx).as_deref(), Some("live 0"));
        assert_eq!(poll(&engine, MINUTE, cx).as_deref(), Some("live 60000"));
        let state = state(&engine, cx);
        assert_eq!(
            (state.status(), state.mode, state.fallback),
            (CheckStatus::Up, SourceMode::Live, false)
        );
        assert_eq!((state.read_at, state.next_at), (Some(MINUTE), Some(2 * MINUTE)));
        assert_eq!(state.latency, [Some(Duration::from_millis(100)); 2]);
    }

    #[gpui::test]
    fn the_simulation_stands_in_while_a_live_read_is_down(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[Some(200), None, Some(200)]));
        poll(&engine, 0, cx);
        assert_eq!(poll(&engine, MINUTE, cx).as_deref(), Some("simulated 60000"));
        let down = state(&engine, cx);
        assert_eq!(
            (down.mode, down.fallback, down.status()),
            (SourceMode::Simulated, true, CheckStatus::Up)
        );
        assert_eq!(poll(&engine, 2 * MINUTE, cx).as_deref(), Some("live 120000"));
        assert!(!state(&engine, cx).fallback);
    }

    #[gpui::test]
    fn a_change_of_status_raises_an_alert(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[Some(200), Some(500), Some(500), Some(500), Some(200)]));
        let alerts =
            |cx: &mut TestAppContext| engine.read_with(cx, |engine, _| engine.alerts().cloned().collect::<Vec<_>>());
        for round in 0..4 {
            poll(&engine, round * MINUTE, cx);
        }
        let raised = alerts(cx);
        assert_eq!(raised.len(), 1, "the first status was up, which is no news");
        assert_eq!(
            (raised[0].change.to, raised[0].change.at),
            (CheckStatus::Down, 3 * MINUTE)
        );
        assert_eq!(raised[0].reason.as_deref(), Some("status: 500"));
        poll(&engine, 4 * MINUTE, cx);
        assert_eq!(
            (alerts(cx)[0].change.to, alerts(cx)[0].reason.clone()),
            (CheckStatus::Up, None)
        );
        assert_eq!(state(&engine, cx).transitions.len(), 3);
    }

    #[gpui::test]
    fn a_switched_source_forgets_and_is_read_again(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[Some(200), Some(200)]));
        poll(&engine, 0, cx);
        engine.update(cx, |engine, cx| engine.set_live("quakes", false, cx));
        assert_eq!(engine.read_with(cx, |engine, _| engine.data("quakes").cloned()), None);
        assert_eq!(poll(&engine, 1000, cx).as_deref(), Some("simulated 1000"));
        engine.update(cx, |engine, cx| engine.set_enabled("quakes", false, cx));
        assert_eq!(poll(&engine, MINUTE, cx), None);
        let off = state(&engine, cx);
        assert_eq!(
            (off.mode, off.status(), off.latency.len()),
            (SourceMode::Off, CheckStatus::Unknown, 0)
        );
        engine.update(cx, |engine, cx| {
            engine.set_live("quakes", true, cx);
            engine.set_enabled("quakes", true, cx);
        });
        assert_eq!(poll(&engine, MINUTE + 1, cx).as_deref(), Some("live 60001"));
    }

    #[gpui::test]
    fn other_checks_judge_the_next_read(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[Some(200), Some(200)]));
        poll(&engine, 0, cx);
        engine.update(cx, |engine, _| {
            engine.set_checks(
                "quakes",
                [check(), Check::new("shape", "Answer reads", "").body("features")],
            );
            assert_eq!(engine.checks("quakes").len(), 2);
        });
        assert_eq!(state(&engine, cx).results.len(), 1, "as it was read");
        poll(&engine, MINUTE, cx);
        let found = state(&engine, cx).results;
        assert_eq!(found[1].seen.status, CheckStatus::Down, "nothing answered the new one");
    }

    #[gpui::test]
    fn a_source_with_a_budget_rests_while_the_app_is_hidden(cx: &mut TestAppContext) {
        let engine = engine(cx, quakes(&[None, Some(200)]).pause_hidden());
        let hidden = |now, cx: &mut TestAppContext| {
            engine.update(cx, |engine, cx| engine.poll(now, true, cx));
            cx.run_until_parked();
            state(&engine, cx).read_at
        };
        assert_eq!(hidden(0, cx), None);
        poll(&engine, 0, cx);
        assert_eq!(hidden(MINUTE, cx), Some(0), "fallen back, it still would read live");
        engine.update(cx, |engine, cx| engine.set_live("quakes", false, cx));
        assert_eq!(hidden(MINUTE, cx), Some(MINUTE), "a simulation costs nothing");
    }

    #[gpui::test]
    fn a_read_a_switch_overtakes_is_dropped(cx: &mut TestAppContext) {
        let reads = Rc::new(Cell::new(0));
        let counted = reads.clone();
        let slow = quakes(&[]).read(move |at, cx| {
            counted.set(counted.get() + 1);
            let wait = cx.background_executor().timer(Duration::from_secs(5));
            cx.background_spawn(async move {
                wait.await;
                Ok(SourceReading::new(
                    &[check()],
                    answer(at, Some(200), 100),
                    "late".to_owned(),
                ))
            })
        });
        let engine = engine(cx, slow);
        assert_eq!(poll(&engine, 0, cx), None);
        assert!(state(&engine, cx).is_reading());
        poll(&engine, 2 * MINUTE, cx);
        assert_eq!(reads.get(), 1, "one is under way");
        cx.executor().advance_clock(Duration::from_secs(6));
        assert_eq!(poll(&engine, 1, cx).as_deref(), Some("late"));
        engine.update(cx, |engine, cx| {
            engine.refresh("quakes", MINUTE, cx);
            engine.set_live("quakes", false, cx);
        });
        cx.executor().advance_clock(Duration::from_secs(6));
        cx.run_until_parked();
        assert_eq!(engine.read_with(cx, |engine, _| engine.data("quakes").cloned()), None);
    }

    #[gpui::test]
    fn a_read_that_fails_is_down_with_why(cx: &mut TestAppContext) {
        let broken = quakes(&[]).read(|_, _| Task::ready(Err(anyhow!("offline"))));
        let engine = cx.new(|_| SourceEngine::new([broken]).monitor(StatusMonitor::new().failures(1)));
        poll(&engine, 0, cx);
        let state = state(&engine, cx);
        assert_eq!(
            (state.status(), state.error.as_deref()),
            (CheckStatus::Down, Some("offline"))
        );
        let reason = engine.read_with(cx, |engine, _| engine.alerts().next().expect("an alert").reason.clone());
        assert_eq!(reason.as_deref(), Some("unreachable: offline"));
    }

    #[gpui::test]
    fn an_interval_without_an_end_reads_one_time(cx: &mut TestAppContext) {
        let mut source = quakes(&[Some(200), Some(200)]);
        source.interval = Duration::MAX;
        let engine = engine(cx, source);
        poll(&engine, 5, cx);
        assert_eq!(poll(&engine, 5 + MINUTE, cx).as_deref(), Some("live 5"));
        assert_eq!(state(&engine, cx).next_at, Some(i64::MAX));
    }
}

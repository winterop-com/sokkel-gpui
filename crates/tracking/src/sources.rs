//! Sources as plugins, and the one engine that runs them. A source says what it is called, how
//! often it is read, the checks its answers must pass, how to read it live and what stands in for it
//! when it cannot be read. The engine reads each source when it is due, judges what came back,
//! holds a steady status for it, and raises an alert when that status changes. A source whose live
//! read fails shows its simulation, and says so.
//!
//! The engine asks nothing of a server itself: the app's read does. It holds no timer either: the
//! app calls [`SourceEngine::poll`] as often as it likes, and only what is due is read.

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use gpui::{App, Context, SharedString, Task};

use crate::{
    Check, CheckResponse, CheckResult, CheckStatus, Observation, StatusChange, StatusMonitor, StatusSummary, combine,
};

/// What one read of a source gave.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceReading<T> {
    /// What each of the source's checks got back, by the check's id; one with none counts as unanswered.
    pub responses: Vec<(SharedString, CheckResponse)>,
    /// What was read. Without it, what was read before is kept.
    pub data: Option<T>,
}

impl<T> SourceReading<T> {
    /// One answer that every check judges, and what was read from it.
    pub fn new(checks: &[Check], response: CheckResponse, data: impl Into<Option<T>>) -> Self {
        let answers = checks.iter().map(|check| (check.id.clone(), response.clone()));
        Self {
            responses: answers.collect(),
            data: data.into(),
        }
    }
}

/// One source: a feed, a stream or a server. `T` is what the app's sources give, one type for all.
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
    /// A source read every `interval`: never shorter than its own limit allows.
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

    /// What a read's answers must pass.
    pub fn checks(mut self, checks: impl IntoIterator<Item = Check>) -> Self {
        self.checks = checks.into_iter().collect();
        self
    }

    /// Reads it live at a moment. Without this, the source is its simulation alone.
    pub fn read(mut self, read: impl Fn(i64, &mut App) -> Task<Result<SourceReading<T>>> + 'static) -> Self {
        self.read = Some(Rc::new(read));
        self
    }

    /// What stands in for it: read when there is no live read, when live is switched off, and when
    /// a live read comes back down.
    pub fn simulate(mut self, simulate: impl Fn(i64) -> SourceReading<T> + 'static) -> Self {
        self.simulate = Some(Rc::new(simulate));
        self
    }

    /// Leaves its live read alone while the app's window is hidden, for a source with a budget of requests.
    pub fn pause_hidden(mut self) -> Self {
        self.pause_hidden = true;
        self
    }
}

/// Where what a source shows comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceMode {
    Live,
    Simulated,
    /// It is switched off.
    Off,
}

/// How one source stands.
#[derive(Clone, Debug)]
pub struct SourceState {
    pub id: SharedString,
    pub label: SharedString,
    pub interval: Duration,
    /// Whether it is read at all.
    pub enabled: bool,
    /// Whether its live read is wanted.
    pub live: bool,
    pub mode: SourceMode,
    /// Whether the simulation stands in for a live read that failed.
    pub fallback: bool,
    /// What each check found in the last read.
    pub results: Vec<CheckResult>,
    /// The slowest answer of each of the last reads, oldest first; none for a read without one.
    pub latency: VecDeque<Option<Duration>>,
    pub read_at: Option<i64>,
    /// When it is due again.
    pub next_at: Option<i64>,
    /// Why the last read failed outright.
    pub error: Option<SharedString>,
    /// Its changes of status, oldest first.
    pub transitions: VecDeque<StatusChange>,
    /// Counts the changes of what it read, so a view knows when to take its data again.
    pub version: usize,
    monitor: StatusMonitor,
    reading: bool,
}

impl SourceState {
    pub fn status(&self) -> CheckStatus {
        self.monitor.status()
    }

    /// Its uptime and latency over the monitor's window.
    pub fn summary(&self) -> StatusSummary {
        self.monitor.summary(None)
    }

    /// Whether a read is under way.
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

/// A change of a source's status, raised once.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAlert {
    /// The source's id and label.
    pub source: SharedString,
    pub label: SharedString,
    pub change: StatusChange,
    /// Why the source is not up, from the check that failed.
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

/// Runs a list of sources, as an entity that is notified after each change.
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

    /// The monitor every source starts from: how many failures in a row make a change, and over
    /// which window.
    pub fn monitor(mut self, monitor: StatusMonitor) -> Self {
        for slot in &mut self.slots {
            slot.state.monitor = monitor.clone();
        }
        self.monitor = monitor;
        self
    }

    /// How many reads of latency each source keeps; 40 unless told.
    pub fn history(mut self, reads: usize) -> Self {
        self.history = reads.max(1);
        self
    }

    /// How many alerts are kept; 100 unless told.
    pub fn most_alerts(mut self, alerts: usize) -> Self {
        self.most_alerts = alerts.max(1);
        self
    }

    /// How every source stands, in the order they were given.
    pub fn sources(&self) -> impl Iterator<Item = &SourceState> {
        self.slots.iter().map(|slot| &slot.state)
    }

    pub fn source(&self, id: &str) -> Option<&SourceState> {
        self.sources().find(|state| state.id == id)
    }

    /// What a source last read.
    pub fn data(&self, id: &str) -> Option<&T> {
        self.slot(id)?.data.as_ref()
    }

    /// The alerts raised, newest first.
    pub fn alerts(&self) -> impl Iterator<Item = &SourceAlert> {
        self.alerts.iter()
    }

    fn slot(&self, id: &str) -> Option<&Slot<T>> {
        self.slots.iter().find(|slot| slot.source.id == id)
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.slots.iter().position(|slot| slot.source.id == id)
    }

    /// Reads every source that is due at `now`. While the app is `hidden`, a source that asks for it
    /// is left alone.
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

    /// Reads one source now, due or not, unless a read of it is under way.
    pub fn refresh(&mut self, id: &str, now: i64, cx: &mut Context<Self>) {
        if let Some(at) = self.place(id) {
            self.read(at, now, cx);
        }
    }

    /// Switches a source on or off; off forgets what it read and its status.
    pub fn set_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        self.switch(
            id,
            |state| std::mem::replace(&mut state.enabled, enabled) != enabled,
            cx,
        );
    }

    /// Whether a source's live read is wanted; without it, its simulation is read alone.
    pub fn set_live(&mut self, id: &str, live: bool, cx: &mut Context<Self>) {
        let live = live && self.slot(id).is_some_and(|slot| slot.source.read.is_some());
        self.switch(id, |state| std::mem::replace(&mut state.live, live) != live, cx);
    }

    /// Gives a source other checks, as a server signed in to has more to answer. Its next read is
    /// judged by them; how it stands is kept until then.
    pub fn set_checks(&mut self, id: &str, checks: impl IntoIterator<Item = Check>) {
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.source.id == id) {
            slot.source.checks = checks.into_iter().collect();
        }
    }

    /// What a source's reads must pass.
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
        state.next_at = Some(now + source.interval.as_millis() as i64);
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
}

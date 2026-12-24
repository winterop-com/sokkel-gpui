//! The watch itself: it reads the simulated machine each second, gathers the records with the flow
//! tracker, and keeps a snapshot of every reading for the last fifteen minutes so the pages can look
//! back. The machine starts with those fifteen minutes behind it, so the charts and the timeline
//! open full.

use std::collections::VecDeque;
use std::rc::Rc;

use sokkel_gpui_tracking::simulate::{NetworkPlace, NetworkSimulation, network_place};
use sokkel_gpui_tracking::{AddressScope, ConnectionFlow, FlowGroup, FlowTracker, RemoteFlow, Traffic};

/// How far back the snapshots reach, in milliseconds.
pub const KEEP: i64 = 15 * 60 * SECOND;
const SECOND: i64 = 1000;
/// What the web's machine is drawn from.
const SEED: u32 = 20_261_120;
/// When the simulated newcomer first runs, in the machine's own seconds: a minute after the app opens.
const NEWCOMER_AT: u32 = (KEEP / SECOND) as u32 + 60;

/// What the pages read at one moment.
#[derive(Clone)]
pub struct Snapshot {
    pub at: i64,
    pub connections: Rc<Vec<ConnectionFlow>>,
    pub remotes: Rc<Vec<RemoteFlow>>,
    pub processes: Rc<Vec<FlowGroup>>,
    /// Bytes a second of the whole machine.
    pub rate: Traffic,
}

impl Snapshot {
    /// The tracker's view at `at`.
    fn take(tracker: &mut FlowTracker, at: i64) -> Self {
        let processes = tracker.by_process(at);
        let sum = |way: fn(&Traffic) -> f64| processes.iter().map(|group| way(&group.rate)).sum();
        Self {
            at,
            connections: tracker.by_connection(at).into(),
            remotes: tracker.by_remote(at).into(),
            rate: Traffic::new(sum(|rate| rate.received), sum(|rate| rate.sent)),
            processes: processes.into(),
        }
    }

    /// The connections to one remote host.
    pub fn to(&self, address: &str) -> impl Iterator<Item = &ConnectionFlow> {
        self.connections.iter().filter(move |flow| flow.remote.0 == address)
    }
}

pub struct Watch {
    machine: NetworkSimulation,
    tracker: FlowTracker,
    /// Every snapshot kept, oldest first; there is always one.
    history: VecDeque<Snapshot>,
}

impl Watch {
    /// The machine, fifteen minutes run up to `now`; `hear` is told each reading.
    pub fn begin(now: i64, hear: impl FnMut(&Snapshot)) -> Self {
        let mut watch = Self {
            machine: NetworkSimulation::new(SEED).newcomer_at(NEWCOMER_AT),
            tracker: FlowTracker::new().locate(|address| Some(network_place(address)?.location)),
            history: VecDeque::new(),
        };
        let now = whole(now);
        watch.read(now - KEEP + SECOND, now, hear);
        watch
    }

    /// Reads every second from the last one read to `now`, however long that is, so a pause leaves no
    /// gap; whether there was any. `hear` is told each reading.
    pub fn catch_up(&mut self, now: i64, hear: impl FnMut(&Snapshot)) -> bool {
        let (last, now) = (self.at(), whole(now));
        self.read((last + SECOND).max(now - KEEP), now, hear);
        self.at() > last
    }

    fn read(&mut self, from: i64, to: i64, mut hear: impl FnMut(&Snapshot)) {
        for at in (from..=to).step_by(SECOND as usize) {
            self.tracker.add(self.machine.tick(at));
            let taken = Snapshot::take(&mut self.tracker, at);
            hear(&taken);
            self.history.push_back(taken);
        }
        let old = self.history.partition_point(|one| one.at < to - KEEP);
        self.history.drain(..old);
    }

    /// When the machine was last read.
    pub fn at(&self) -> i64 {
        self.latest().at
    }

    pub fn latest(&self) -> &Snapshot {
        self.history.back().expect("the watch begins with a reading")
    }

    /// The last snapshot taken at `time` or before it, the oldest there is where none was, or the
    /// latest while live.
    pub fn snapshot(&self, time: Option<i64>) -> &Snapshot {
        let Some(time) = time else { return self.latest() };
        let after = self.history.partition_point(|one| one.at <= time);
        &self.history[after.saturating_sub(1)]
    }

    /// Where the timeline starts: at the oldest snapshot, and at least a minute back.
    pub fn from(&self) -> i64 {
        self.history[0].at.min(self.at() - 60 * SECOND)
    }

    /// The snapshots of the `span` seconds up to `end`.
    pub fn window(&self, end: i64, span: i64) -> Vec<&Snapshot> {
        let from = end - span * SECOND;
        let within = |one: &&Snapshot| one.at > from && one.at <= end;
        self.history.iter().filter(within).collect()
    }

    /// How many connections were open at each step of the history, over the timeline in `bins` steps.
    pub fn activity(&self, bins: usize) -> Vec<f64> {
        let from = self.from();
        let width = (self.at() - from) as f64 / bins as f64;
        let mut counts = vec![(0, 0); bins];
        for one in &self.history {
            let bin = ((one.at - from) as f64 / width) as usize;
            let (total, counted) = &mut counts[bin.min(bins - 1)];
            *total += one.connections.len();
            *counted += 1;
        }
        let mean = |(total, counted): (usize, usize)| match counted {
            0 => 0.0,
            _ => (total as f64 / counted as f64).round(),
        };
        counts.into_iter().map(mean).collect()
    }
}

/// A moment at its whole second.
fn whole(at: i64) -> i64 {
    at.div_euclid(SECOND) * SECOND
}

/// Where a remote host is, when the lookup knows it.
pub fn place_of(address: &str) -> Option<NetworkPlace> {
    network_place(address)
}

/// What an address with no place is: a kind of network, in lower case.
pub fn scope_word(scope: AddressScope) -> &'static str {
    match scope {
        AddressScope::Public => "public",
        AddressScope::Private => "private",
        AddressScope::Loopback => "loopback",
        AddressScope::LinkLocal => "link-local",
        AddressScope::Multicast => "multicast",
        AddressScope::Unspecified => "unspecified",
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::format::rate;

    /// 2026-11-18 09:00 UTC, the moment the web's own watch was run at for these figures.
    pub const NOW: i64 = 1_794_992_400_000;

    fn figures(one: &Snapshot) -> String {
        let counts = [one.connections.len(), one.remotes.len(), one.processes.len()].map(|count| count.to_string());
        let Traffic { received, sent } = one.rate;
        format!("{} {} {received:.1} {sent:.1}", one.at, counts.join(" "))
    }

    fn hosts(one: &Snapshot) -> Vec<String> {
        let host = |flow: &RemoteFlow| format!("{}:{}", flow.group.key, rate(flow.group.rate.sum()));
        one.remotes.iter().take(4).map(host).collect()
    }

    #[test]
    fn the_watch_reads_what_the_webs_does() {
        let mut watch = Watch::begin(NOW + 400, |_| {});
        assert_eq!((watch.history.len(), watch.from()), (900, 1_794_991_501_000));
        assert_eq!(figures(watch.latest()), "1794992400000 31 25 4 2518258.6 163808.0");
        assert_eq!(
            hosts(watch.latest()),
            [
                "203.0.113.12:436 KB/s",
                "203.0.113.25:271 KB/s",
                "203.0.113.16:263 KB/s",
                "203.0.113.24:262 KB/s"
            ]
        );
        assert!(!watch.catch_up(NOW + 999, |_| {}));
        assert!(watch.catch_up(NOW + 75_000, |_| {}));
        assert_eq!((watch.history.len(), watch.from()), (901, 1_794_991_575_000));
        assert_eq!(figures(watch.latest()), "1794992475000 27 23 5 2274374.6 454857.6");
        assert!(watch.catch_up(NOW + KEEP, |_| {}));
        assert_eq!(figures(watch.latest()), "1794993300000 26 22 4 1800129.7 185321.0");
        assert_eq!(watch.history.len(), 901);
    }

    #[test]
    fn a_time_looked_back_at_is_the_reading_before_it() {
        let watch = Watch::begin(NOW, |_| {});
        assert_eq!(watch.snapshot(None).at, NOW);
        assert_eq!(watch.snapshot(Some(NOW - 60_400)).at, NOW - 61_000);
        assert_eq!(watch.snapshot(Some(0)).at, watch.from());
        assert_eq!(watch.window(NOW, 60).len(), 60);
        let busy = watch.activity(90);
        assert!(busy.len() == 90 && busy.iter().all(|count| *count > 0.0));
    }
}

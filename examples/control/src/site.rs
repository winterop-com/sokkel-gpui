//! The site's one state, which every window of it shares: the engine that reads the sources and
//! what they read, the settings, what is selected, which alerts are acknowledged and where the
//! playback stands.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Zone, now, zone};
use sokkel_gpui_tracking::{CheckStatus, SourceAlert, SourceEngine, SourceState, StatusMonitor};

use crate::live::Lines;
use crate::picture::Picture;
use crate::sources::{Reading, SOURCES, server_checks, sources};

/// How far back the playback reaches, in milliseconds.
pub const SPAN: i64 = 3_600_000;

/// The least time between two readings kept of one source, in milliseconds.
const APART: i64 = 10_000;

/// The most acknowledgments kept.
const ACKNOWLEDGED: usize = 300;

/// How long after a window was last in sight the app counts as hidden, in milliseconds.
const UNSEEN: i64 = 3000;

/// Whether a source is read at all, and whether its live read is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub on: bool,
    pub live: bool,
}

impl Default for Choice {
    /// Read, and simulated: no source is asked before a person says so.
    fn default() -> Self {
        Self { on: true, live: false }
    }
}

/// The zone times are written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Times {
    #[default]
    Utc,
    Local,
}

/// What is kept between starts: which sources are read, how the wall moves and how the map draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Each source's choice by its id, for those not as they came.
    pub sources: BTreeMap<String, Choice>,
    /// Whether the wall's camera goes from one region to the next by itself.
    pub cycle: bool,
    /// Seconds the wall's camera stays on a region.
    pub dwell: u32,
    /// Whether the wall draws the world as a globe.
    pub globe: bool,
    /// Whether tracks are written with their names on the map.
    pub labels: bool,
    pub trails: bool,
    pub zone: Times,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sources: BTreeMap::new(),
            cycle: true,
            dwell: 30,
            globe: true,
            labels: true,
            trails: true,
            zone: Times::Utc,
        }
    }
}

impl Options {
    pub fn source(&self, id: &str) -> Choice {
        self.sources.get(id).copied().unwrap_or_default()
    }
}

/// What a picture is of: its moment, what is selected, and which reading of each source it shows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Subject {
    at: i64,
    back: bool,
    selected: Option<SharedString>,
    read: Vec<(usize, bool)>,
}

/// What a source held at a moment.
struct Past {
    at: i64,
    version: usize,
    data: Reading,
}

pub struct Site {
    engine: Entity<SourceEngine<Reading>>,
    pub lines: Rc<Lines>,
    pub options: Options,
    /// What is selected, as `source:id`, or a source alone as `source:`.
    pub selected: Option<SharedString>,
    /// The moment played back; none while live.
    playhead: Option<i64>,
    /// The keys of the alerts acknowledged.
    acknowledged: Vec<SharedString>,
    /// Whether the server's checks are made as someone signed in.
    signed_in: bool,
    /// What each source read over the last hour, so the playback shows the picture as it was.
    history: HashMap<SharedString, Vec<Past>>,
    picture: Rc<Picture>,
    subject: Subject,
    /// When the site last moved on.
    ticked: i64,
    /// When a window was last in sight.
    seen: i64,
    _heard: Subscription,
}

/// An alert by a name of its own: a source changes once in a reading.
pub fn alert_key(alert: &SourceAlert) -> SharedString {
    format!("{}-{}", alert.source, alert.change.at).into()
}

impl Site {
    /// The site as the demo starts, its sources read for the first time.
    pub fn new(lines: Rc<Lines>, cx: &mut Context<Self>) -> Self {
        let read = sources(&lines, cx);
        let engine = cx.new(|cx| {
            let monitor = StatusMonitor::new()
                .failures(3)
                .window(Duration::from_millis(SPAN as u64));
            let mut engine = SourceEngine::new(read).monitor(monitor);
            for source in &SOURCES {
                engine.set_live(source.id, Choice::default().live, cx);
            }
            engine
        });
        let heard = cx.observe(&engine, |site: &mut Self, _, cx| {
            site.record(cx);
            site.draw(cx);
        });
        let now = now(cx);
        let mut site = Self {
            engine,
            lines,
            options: Options::default(),
            selected: None,
            playhead: None,
            acknowledged: Vec::new(),
            signed_in: false,
            history: HashMap::new(),
            picture: Rc::default(),
            subject: Subject::default(),
            ticked: now,
            seen: now,
            _heard: heard,
        };
        site.poll(cx);
        site
    }

    /// Everything as the demo started. What the live sources gave is kept, as their limits are.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        *self = Self::new(self.lines.clone(), cx);
        cx.notify();
    }

    /// Puts back what the last start left.
    pub fn restore(&mut self, options: Options, cx: &mut Context<Self>) {
        self.options = options;
        self.follow_choices(cx);
    }

    /// Moves on to now, once a second however many windows ask; `visible` says whether the one that
    /// asks is in sight.
    pub fn tick(&mut self, visible: bool, cx: &mut Context<Self>) {
        let now = now(cx);
        if visible {
            self.seen = now;
        }
        if now.div_euclid(1000) == self.ticked.div_euclid(1000) {
            return;
        }
        self.ticked = now;
        self.poll(cx);
    }

    /// Reads the sources that are due.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let now = now(cx);
        let hidden = now - self.seen > UNSEEN;
        self.engine.update(cx, |engine, cx| engine.poll(now, hidden, cx));
        self.record(cx);
        self.draw(cx);
    }

    /// Notes what the sources hold, for each whose data changed since it was last noted.
    fn record(&mut self, cx: &App) {
        let now = now(cx);
        let engine = self.engine.read(cx);
        for source in engine.sources() {
            let Some(data) = engine.data(&source.id) else { continue };
            let past = self.history.entry(source.id.clone()).or_default();
            let known = past
                .last()
                .is_some_and(|last| last.version == source.version || now - last.at < APART);
            if known {
                continue;
            }
            past.push(Past {
                at: source.read_at.unwrap_or(now),
                version: source.version,
                data: data.clone(),
            });
            past.retain(|one| one.at >= now - SPAN);
        }
    }

    /// What a source holds, or held at the moment played back: its latest reading by then, its first
    /// where it has none so early.
    fn data<'a>(&'a self, id: &str, cx: &'a App) -> Option<&'a Reading> {
        let Some(at) = self.playhead else {
            return self.engine.read(cx).data(id);
        };
        let past = self.history.get(id)?;
        let before = past.iter().rev().find(|one| one.at <= at);
        Some(&before.or(past.first())?.data)
    }

    fn draw(&mut self, cx: &mut Context<Self>) {
        let sources = self.engine.read(cx).sources();
        let subject = Subject {
            at: self.playhead.unwrap_or_else(|| now(cx)),
            back: self.playhead.is_some(),
            selected: self.selected.clone(),
            read: sources.map(|source| (source.version, source.enabled)).collect(),
        };
        if subject != self.subject {
            let picture = Picture::of(|id| self.data(id, cx), subject.at, self.selected.as_deref(), cx);
            (self.picture, self.subject) = (Rc::new(picture), subject);
        }
        cx.notify();
    }

    pub fn picture(&self) -> &Rc<Picture> {
        &self.picture
    }

    /// The moment the picture is of.
    pub fn at(&self) -> i64 {
        self.subject.at
    }

    pub fn playhead(&self) -> Option<i64> {
        self.playhead
    }

    /// Plays the last hour back from a moment, or goes back to live.
    pub fn play(&mut self, at: Option<i64>, cx: &mut Context<Self>) {
        self.playhead = at;
        self.draw(cx);
    }

    pub fn select(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        self.selected = key;
        self.draw(cx);
    }

    pub fn sources<'a>(&self, cx: &'a App) -> Vec<&'a SourceState> {
        self.engine.read(cx).sources().collect()
    }

    pub fn source<'a>(&self, id: &str, cx: &'a App) -> Option<&'a SourceState> {
        self.engine.read(cx).source(id)
    }

    /// The source's checks as they are asked now, each by its id and its words.
    pub fn checks(&self, id: &str, cx: &App) -> Vec<(SharedString, SharedString)> {
        let checks = self.engine.read(cx).checks(id).iter();
        checks.map(|check| (check.id.clone(), check.label.clone())).collect()
    }

    /// Every alert raised, newest first.
    pub fn alerts<'a>(&self, cx: &'a App) -> Vec<&'a SourceAlert> {
        self.engine.read(cx).alerts().collect()
    }

    /// The alerts not yet acknowledged, newest first.
    pub fn open_alerts<'a>(&self, cx: &'a App) -> Vec<&'a SourceAlert> {
        let mut alerts = self.alerts(cx);
        alerts.retain(|alert| !self.is_acknowledged(alert));
        alerts
    }

    pub fn is_acknowledged(&self, alert: &SourceAlert) -> bool {
        self.acknowledged.contains(&alert_key(alert))
    }

    pub fn acknowledge(&mut self, keys: impl IntoIterator<Item = SharedString>, cx: &mut Context<Self>) {
        for key in keys {
            if !self.acknowledged.contains(&key) {
                self.acknowledged.push(key);
            }
        }
        let past = self.acknowledged.len().saturating_sub(ACKNOWLEDGED);
        self.acknowledged.drain(..past);
        cx.notify();
    }

    pub fn acknowledge_all(&mut self, cx: &mut Context<Self>) {
        let open = self.open_alerts(cx);
        let open: Vec<_> = open.into_iter().map(alert_key).collect();
        self.acknowledge(open, cx);
    }

    /// Changes the settings, and has the sources follow them.
    pub fn set(&mut self, change: impl FnOnce(&mut Options), cx: &mut Context<Self>) {
        change(&mut self.options);
        self.follow_choices(cx);
    }

    /// Changes one source's choice and keeps the rest.
    pub fn choose(&mut self, id: &str, change: impl FnOnce(&mut Choice), cx: &mut Context<Self>) {
        self.set(|options| change(options.sources.entry(id.to_owned()).or_default()), cx);
    }

    fn follow_choices(&mut self, cx: &mut Context<Self>) {
        let options = &self.options;
        self.engine.update(cx, |engine, cx| {
            for source in &SOURCES {
                let choice = options.source(source.id);
                engine.set_enabled(source.id, choice.on, cx);
                engine.set_live(source.id, choice.live && source.credit.is_some(), cx);
            }
        });
        self.poll(cx);
    }

    /// Reads one source now. A live one that may not be asked again yet gives what it gave before.
    pub fn refresh(&mut self, id: &str, cx: &mut Context<Self>) {
        let now = now(cx);
        self.engine.update(cx, |engine, cx| engine.refresh(id, now, cx));
    }

    pub fn is_signed_in(&self) -> bool {
        self.signed_in
    }

    /// Has the server asked what someone signed in may see, or only what it tells anyone.
    pub fn sign_in(&mut self, signed_in: bool, cx: &mut Context<Self>) {
        self.signed_in = signed_in;
        let checks = server_checks(signed_in, cx);
        self.engine.update(cx, |engine, _| engine.set_checks("server", checks));
        self.refresh("server", cx);
        cx.notify();
    }

    /// The zone times are written in: UTC, or the machine's own.
    pub fn zone(&self, cx: &App) -> Zone {
        match self.options.zone {
            Times::Utc => Zone::utc(),
            Times::Local => zone(cx),
        }
    }

    /// The sources that are down.
    pub fn down<'a>(&self, cx: &'a App) -> Vec<&'a SourceState> {
        let mut sources = self.sources(cx);
        sources.retain(|source| source.status() == CheckStatus::Down);
        sources
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use sokkel_gpui::set_now;
    use sokkel_gpui_tracking::CheckStatus::{Degraded, Down, Up};
    use sokkel_gpui_tracking::IncidentSeverity;

    use super::*;
    use crate::picture::{Counts, Picked, facts_of};
    use crate::words::alert_text;

    /// 2026-11-18 09:00 UTC.
    const NOW: i64 = 1_794_992_400_000;

    fn site(cx: &mut TestAppContext) -> Entity<Site> {
        cx.update(|cx| {
            sokkel_gpui::init(cx);
            set_now(Some(NOW), cx);
        });
        let site = cx.new(|cx| Site::new(Rc::default(), cx));
        cx.run_until_parked();
        site
    }

    /// The site run on in sight, from one second after the start to another.
    fn run(site: &Entity<Site>, from: i64, to: i64, cx: &mut TestAppContext) {
        for second in (from..=to).step_by(5) {
            cx.update(|cx| set_now(Some(NOW + second * 1000), cx));
            site.update(cx, |site, cx| site.tick(true, cx));
            cx.run_until_parked();
        }
    }

    fn counts([vessels, aircraft, satellites, incidents, hosts]: [usize; 5]) -> Counts {
        Counts {
            vessels,
            aircraft,
            satellites,
            incidents,
            hosts,
        }
    }

    // The figures below are the web's, from its own sources, engine and picture run at this moment.

    #[gpui::test]
    fn the_sources_begin_as_the_webs_do(cx: &mut TestAppContext) {
        let site = site(cx);
        site.update(cx, |site, cx| site.select(Some("satellites:90007".into()), cx));
        site.read_with(cx, |site, cx| {
            let sources = site.sources(cx);
            let first = sources.iter().map(|source| {
                assert_eq!(source.status(), Up, "{}", source.id);
                let latency = source.latency.back().copied().flatten().expect("an answer");
                (source.id.as_ref(), latency.as_millis())
            });
            let expected = [
                ("quakes", 210),
                ("disasters", 575),
                ("warnings", 141),
                ("vessels", 1147),
                ("flights", 410),
                ("satellites", 321),
                ("station", 270),
                ("server", 285),
                ("machine", 164),
            ];
            assert_eq!(first.collect::<Vec<_>>(), expected);
            let picture = site.picture();
            assert_eq!(picture.counts, counts([19, 39, 12, 54, 23]));
            assert_eq!((picture.zones.len(), picture.quakes.len()), (2, 47));
            assert_eq!((picture.cover.len(), picture.disasters.len()), (5, 5));
            assert_eq!((picture.links.len(), picture.roster.len()), (23, 70));
            assert_eq!(picture.path.len(), 4, "the selected satellite's path");
        });
    }

    #[gpui::test]
    fn two_hours_raise_the_alerts_the_web_raises(cx: &mut TestAppContext) {
        let site = site(cx);
        run(&site, 5, 900, cx);
        site.read_with(cx, |site, cx| {
            assert_eq!(site.picture().counts, counts([18, 43, 12, 54, 20]));
            let server = site.source("server", cx).expect("the server");
            assert_eq!((server.status(), server.summary().uptime), (Down, Some(0.625)));
            let said: Vec<_> = site.alerts(cx).into_iter().map(|alert| alert_text(alert, cx)).collect();
            assert_eq!(
                said,
                ["Demo server is down (unreachable: The simulated server gave no answer.)"]
            );
        });
        run(&site, 905, 7200, cx);
        site.read_with(cx, |site, cx| {
            assert_eq!(site.picture().counts, counts([16, 41, 12, 53, 18]));
            let raised = site.alerts(cx).into_iter().map(|alert| {
                let change = &alert.change;
                (alert.source.as_ref(), change.from, change.to, (change.at - NOW) / 1000)
            });
            let expected = [
                ("server", Degraded, Up, 5400),
                ("server", Up, Degraded, 4920),
                ("quakes", Degraded, Up, 3900),
                ("quakes", Up, Degraded, 3840),
                ("server", Down, Up, 2400),
                ("server", Degraded, Down, 1920),
                ("server", Up, Degraded, 1800),
                ("server", Degraded, Up, 1620),
                ("server", Down, Degraded, 1200),
                ("server", Up, Down, 720),
            ];
            assert_eq!(raised.collect::<Vec<_>>(), expected);

            let picture = site.picture();
            let first = picture.incidents.iter().take(8).map(|held| held.key.as_ref());
            let expected = [
                "warnings:sim.2.83101",
                "quakes:sim2492944",
                "disasters:DR1004298",
                "disasters:WF1007298",
                "disasters:VO1002297",
                "quakes:sim2493015",
                "quakes:sim2492996",
                "warnings:sim.3.83099",
            ];
            assert_eq!(first.collect::<Vec<_>>(), expected);
            assert_eq!(picture.incidents[0].incident.severity, IncidentSeverity::Severe);
            let row = |at: usize| {
                let row = &picture.roster[at];
                (row.id.as_ref(), row.name.as_ref(), row.detail.as_deref())
            };
            assert_eq!(row(0), ("vessels:257100020", "PILOT 2", Some("14 kn · 082°")));
            assert_eq!(row(1), ("vessels:257100070", "PATROL 7", Some("22 kn · 187°")));
            let orbit = picture.roster.iter().position(|row| row.id == "satellites:90007");
            let orbit = orbit.expect("one in orbit");
            assert_eq!(row(orbit).2, Some("7.4 km/s · 180° · 819 km"));
        });
    }

    #[gpui::test]
    fn the_last_hour_is_kept_and_played_back(cx: &mut TestAppContext) {
        let site = site(cx);
        run(&site, 5, 120, cx);
        let vessels = |cx: &mut TestAppContext| {
            site.read_with(cx, |site, _| {
                let vessels = &site.picture().vessels;
                vessels
                    .iter()
                    .map(|track| (track.id.clone(), track.position))
                    .collect::<Vec<_>>()
            })
        };
        let live = vessels(cx);
        site.update(cx, |site, cx| site.play(Some(NOW + 60_000), cx));
        let then = vessels(cx);
        assert_ne!(live, then);
        site.update(cx, |site, cx| site.play(Some(NOW - 60_000), cx));
        let first = vessels(cx);
        assert_ne!(first, then, "before the first reading, the first is shown");
        site.update(cx, |site, cx| site.play(None, cx));
        assert_eq!(vessels(cx), live);
        site.read_with(cx, |site, _| {
            let kept: Vec<_> = site.history["vessels"]
                .iter()
                .map(|past| (past.at - NOW) / 1000)
                .collect();
            assert_eq!(kept[..4], [0, 10, 20, 30], "one in ten seconds");
        });
        run(&site, 125, 3700, cx);
        site.read_with(cx, |site, _| {
            let oldest = site.history["vessels"].first().expect("the last hour");
            assert!(oldest.at >= NOW + 100_000);
        });
    }

    #[gpui::test]
    fn the_acknowledgments_kept_are_the_last(cx: &mut TestAppContext) {
        let site = site(cx);
        let keys = |range: std::ops::Range<usize>| range.map(|at| SharedString::from(format!("quakes-{at}")));
        site.update(cx, |site, cx| {
            site.acknowledge(keys(0..310), cx);
            site.acknowledge(keys(305..310), cx);
            assert_eq!(site.acknowledged.len(), ACKNOWLEDGED);
            assert_eq!(site.acknowledged[0], "quakes-10");
        });
    }

    #[gpui::test]
    fn a_track_is_found_by_its_source_and_its_id(cx: &mut TestAppContext) {
        let site = site(cx);
        site.read_with(cx, |site, _| {
            let picture = site.picture();
            let Some(Picked::Track { track, .. }) = picture.pick("satellites:25544") else {
                panic!("the station")
            };
            assert_eq!(track.label.as_deref(), Some("Station"));
            assert!(facts_of(track).len() <= 7);
            assert!(picture.pick("vessels:25544").is_none() && picture.pick("station:").is_none());
            assert!(matches!(
                picture.pick(&picture.incidents[0].key),
                Some(Picked::Incident(_))
            ));
        });
    }
}

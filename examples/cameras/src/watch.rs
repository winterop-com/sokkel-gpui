//! What the watch holds and does: the rows, where each camera looks, and the zones, which are
//! watched second by second and raise the alerts.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tidevann_shared::backend::Collection;

use crate::data::{AlertRow, CameraRow, MarkRow, State, Tone, ZoneRow, seed_cameras, seed_zones};
use crate::sim::world::{HOME, View, clamp_view};
use crate::sim::zones::hits_between;

/// How many alerts the watch keeps; the oldest go first.
const KEEP_ALERTS: usize = 300;

/// How far back a camera's recording reaches, in seconds.
pub const KEPT: f64 = 30.0 * 60.0;

/// The seconds within which an alert was raised now, and not found for the time away.
const NEW: f64 = 5.0;

pub struct Watch {
    pub cameras: Collection<CameraRow>,
    pub zones: Collection<ZoneRow>,
    pub alerts: Collection<AlertRow>,
    pub marks: Collection<MarkRow>,
    /// Up to when the zones have been watched, so a start raises what happened while the watch was
    /// shut.
    checked: f64,
    /// The camera being turned and where it looks; its row is written once the turn ends.
    turning: Option<(String, View)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    cameras: Option<Vec<CameraRow>>,
    zones: Option<Vec<ZoneRow>>,
    alerts: Option<Vec<AlertRow>>,
    marks: Option<Vec<MarkRow>>,
    checked: f64,
}

impl Watch {
    /// The watch as the demo starts it at `now`, its zones not watched yet.
    pub fn new(now: f64) -> Self {
        Self {
            cameras: Collection::new("camera", seed_cameras(now)),
            zones: Collection::new("zone", seed_zones()),
            alerts: Collection::new("alert", Vec::new()),
            marks: Collection::new("mark", Vec::new()),
            checked: 0.0,
            turning: None,
        }
    }

    pub fn kept(&self) -> Kept {
        Kept {
            cameras: self.cameras.kept(),
            zones: self.zones.kept(),
            alerts: self.alerts.kept(),
            marks: self.marks.kept(),
            checked: self.checked,
        }
    }

    /// Puts back what [`Watch::kept`] gave. What was under way as the watch shut is done: a camera
    /// that was connecting is on, and one on a battery has gone to rest.
    pub fn restore(&mut self, kept: Kept, now: f64) {
        self.zones.restore(kept.zones);
        self.alerts.restore(kept.alerts);
        self.marks.restore(kept.marks);
        self.checked = kept.checked;
        let settled = kept.cameras.map(|rows| {
            let settle = |mut row: CameraRow| {
                match (row.state, row.asleep_since) {
                    (State::Connecting | State::Live, Some(_)) => {
                        row.state = State::Asleep;
                        row.asleep_since = Some(now);
                    }
                    (State::Connecting, None) => {
                        row.state = State::Recording;
                        row.recording_since.get_or_insert(now);
                    }
                    _ => {}
                }
                row
            };
            rows.into_iter().map(settle).collect()
        });
        self.cameras.restore(settled);
    }

    /// Raises what the zones saw from where they were last watched up to `to`, and gives the last
    /// critical alert raised now.
    pub fn watch_zones(&mut self, to: f64) -> Option<AlertRow> {
        let from = self.checked.max(to - KEPT);
        self.checked = to;
        if to - from < 1.0 {
            return None;
        }
        let mut known: HashSet<String> = self.alerts.rows().iter().map(|alert| alert.id.clone()).collect();
        let mut fresh = Vec::new();
        for row in self.cameras.rows().iter().filter(|row| row.state.sends()) {
            for hit in hits_between(&row.id, self.zones.rows(), from, to) {
                let id = format!("{}/{}/{}", row.id, hit.zone.id, hit.detection);
                if hit.zone.tone == Tone::Primary || !known.insert(id.clone()) {
                    continue;
                }
                fresh.push(AlertRow {
                    id,
                    camera: row.id.clone(),
                    zone: hit.zone.id.clone(),
                    zone_name: hit.zone.name.clone(),
                    tone: hit.zone.tone,
                    detection: hit.detection,
                    label: hit.label,
                    at: hit.at,
                    read: false,
                    taken_by: None,
                });
            }
        }
        if fresh.is_empty() {
            return None;
        }
        let now = fresh
            .iter()
            .rfind(|one| one.tone == Tone::Critical && to - one.at < NEW);
        let told = now.cloned();
        self.alerts.insert(fresh).ok();
        let mut oldest: Vec<_> = self.alerts.rows().iter().map(|one| (one.at, one.id.clone())).collect();
        oldest.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, id) in oldest.into_iter().skip(KEEP_ALERTS) {
            self.alerts.remove(&id).ok();
        }
        told
    }

    /// Where a camera looks now.
    pub fn view_of(&self, camera: &str) -> View {
        match &self.turning {
            Some((turned, view)) if turned == camera => *view,
            _ => self.cameras.get(camera).map_or(HOME, |row| row.view),
        }
    }

    /// Turns a camera to look somewhere else, inside its panorama, until [`Watch::settle`].
    pub fn turn(&mut self, camera: &str, view: View) {
        if self.turning.as_ref().is_some_and(|(turned, _)| turned != camera) {
            self.settle();
        }
        self.turning = Some((camera.to_owned(), clamp_view(view)));
    }

    /// Keeps where the camera that was turned ended up.
    pub fn settle(&mut self) {
        if let Some((camera, view)) = self.turning.take() {
            self.send(&camera, view, None);
        }
    }

    /// Sends a camera to a view, which is the preset's where it names one.
    pub fn send(&mut self, camera: &str, view: View, preset: Option<&str>) {
        let preset = preset.map(str::to_owned);
        let change = |row: &mut CameraRow| (row.view, row.preset) = (clamp_view(view), preset);
        self.cameras.update(camera, change).ok();
    }

    pub fn state_of(&self, camera: &str) -> Option<State> {
        self.cameras.get(camera).map(|row| row.state)
    }

    pub fn set_state(&mut self, camera: &str, state: State) {
        self.cameras.update(camera, |row| row.state = state).ok();
    }

    /// Starts or stops a camera's recording; a stopped camera stays live.
    pub fn record(&mut self, camera: &str, on: bool, now: f64) {
        let change = |row: &mut CameraRow| {
            row.state = if on { State::Recording } else { State::Live };
            row.recording_since = on.then_some(now);
        };
        self.cameras.update(camera, change).ok();
    }

    /// A battery camera that was asked to wake comes on live.
    pub fn woken(&mut self, camera: &str) {
        if self.state_of(camera) == Some(State::Connecting) {
            self.set_state(camera, State::Live);
        }
    }

    /// A camera that lost its link has it back, and records again.
    pub fn reconnected(&mut self, camera: &str, now: f64) {
        if self.state_of(camera) != Some(State::Connecting) {
            return;
        }
        let change = |row: &mut CameraRow| {
            row.state = State::Recording;
            row.recording_since.get_or_insert(now);
        };
        self.cameras.update(camera, change).ok();
    }

    /// Takes a camera off the watch, as for its upkeep.
    pub fn take_offline(&mut self, camera: &str) {
        let change = |row: &mut CameraRow| (row.state, row.recording_since) = (State::Offline, None);
        self.cameras.update(camera, change).ok();
    }

    /// A woken camera goes back to rest, unless someone set it recording.
    pub fn rest(&mut self, camera: &str, now: f64) {
        if self.state_of(camera) == Some(State::Live) {
            let change = |row: &mut CameraRow| (row.state, row.asleep_since) = (State::Asleep, Some(now));
            self.cameras.update(camera, change).ok();
        }
    }

    /// The zones on a camera.
    pub fn zones_on(&self, camera: &str) -> impl Iterator<Item = &ZoneRow> {
        self.zones.rows().iter().filter(move |zone| zone.camera == camera)
    }

    /// The alerts, the newest first.
    pub fn newest(&self) -> Vec<&AlertRow> {
        let mut alerts: Vec<_> = self.alerts.rows().iter().collect();
        alerts.sort_by(|a, b| b.at.total_cmp(&a.at));
        alerts
    }

    pub fn open_alerts(&self) -> usize {
        self.alerts.rows().iter().filter(|alert| alert.open()).count()
    }

    pub fn read(&mut self, alert: &str) {
        self.alerts.update(alert, |alert| alert.read = true).ok();
    }

    pub fn read_all(&mut self) {
        for id in self.ids_of(|alert| !alert.read) {
            self.read(&id);
        }
    }

    /// Marks an alert read, and taken by whoever is on watch here where nobody took it.
    pub fn take(&mut self, alert: &str) {
        let change = |alert: &mut AlertRow| {
            alert.read = true;
            alert.taken_by.get_or_insert_with(|| crate::data::ME.to_owned());
        };
        self.alerts.update(alert, change).ok();
    }

    pub fn take_all(&mut self) {
        for id in self.ids_of(AlertRow::open) {
            self.take(&id);
        }
    }

    fn ids_of(&self, which: impl Fn(&AlertRow) -> bool) -> Vec<String> {
        let rows = self.alerts.rows().iter();
        rows.filter(|alert| which(alert))
            .map(|alert| alert.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ME;

    /// 2026-11-18, 09:00 UTC.
    const NOW: f64 = 1_794_992_400.0;

    fn watched() -> Watch {
        let mut watch = Watch::new(NOW);
        watch.watch_zones(NOW);
        watch
    }

    #[test]
    fn the_zones_raise_each_passage_once() {
        let mut watch = watched();
        let raised = watch.alerts.rows().len();
        assert!(raised > 0);
        assert!(watch.alerts.rows().iter().all(|alert| alert.tone != Tone::Primary));
        let ids: HashSet<_> = watch.alerts.rows().iter().map(|alert| &alert.id).collect();
        assert_eq!(ids.len(), raised);
        // watched again from the start, they find the same and raise none of it
        watch.checked = 0.0;
        watch.watch_zones(NOW);
        assert_eq!(watch.alerts.rows().len(), raised);
    }

    #[test]
    fn only_a_critical_alert_of_this_moment_is_told() {
        let mut watch = watched();
        let gate = |watch: &Watch| {
            let critical = |alert: &&&AlertRow| alert.tone == Tone::Critical;
            watch.newest().iter().filter(critical).map(|alert| alert.at).next()
        };
        let before = gate(&watch);
        let mut second = NOW;
        let told = loop {
            second += 1.0;
            if let Some(alert) = watch.watch_zones(second) {
                break alert;
            }
            assert!(second < NOW + 3600.0, "nothing critical within the hour");
        };
        assert_eq!(told.tone, Tone::Critical);
        assert_eq!(told.at, second);
        assert_ne!(gate(&watch), before);
    }

    #[test]
    fn the_oldest_alerts_go_first() {
        let mut watch = Watch::new(NOW);
        let mut to = NOW;
        while watch.alerts.rows().len() < KEEP_ALERTS {
            watch.watch_zones(to);
            to += KEPT;
        }
        for _ in 0..8 {
            watch.watch_zones(to);
            to += KEPT;
        }
        let newest = watch.newest();
        assert_eq!(newest.len(), KEEP_ALERTS);
        assert!(newest[KEEP_ALERTS - 1].at > NOW);
    }

    #[test]
    fn an_alert_is_taken_once() {
        let mut watch = watched();
        let id = watch.newest()[0].id.clone();
        let named = |alert: &mut AlertRow| alert.taken_by = Some("grace".to_owned());
        watch.alerts.update(&id, named).unwrap();
        watch.take_all();
        assert_eq!(watch.open_alerts(), 0);
        assert_eq!(watch.alerts.get(&id).unwrap().taken_by.as_deref(), Some("grace"));
        assert!(
            watch.newest()[1..]
                .iter()
                .all(|alert| alert.taken_by.as_deref() == Some(ME))
        );
    }

    #[test]
    fn what_was_under_way_is_done_at_the_next_start() {
        let mut watch = watched();
        watch.set_state("juniper-yard", State::Connecting);
        watch.set_state("larkspur-pier", State::Connecting);
        watch.record("harbor-quay", false, NOW);
        let kept = watch.kept();
        let mut next = Watch::new(NOW + 60.0);
        next.restore(kept, NOW + 60.0);
        assert_eq!(next.state_of("juniper-yard"), Some(State::Asleep));
        assert_eq!(next.state_of("larkspur-pier"), Some(State::Recording));
        assert_eq!(next.state_of("harbor-quay"), Some(State::Live));
        assert_eq!(next.alerts.rows().len(), watch.alerts.rows().len());
    }

    #[test]
    fn a_turn_is_kept_once_it_ends() {
        let mut watch = watched();
        let far = View {
            x: 9.0,
            y: 0.0,
            zoom: 2.0,
        };
        watch.send("harbor-quay", HOME, Some("mouth"));
        watch.turn("harbor-quay", far);
        assert_eq!(watch.view_of("harbor-quay").x, 1.5);
        assert_eq!(watch.cameras.get("harbor-quay").unwrap().view, HOME);
        watch.settle();
        let row = watch.cameras.get("harbor-quay").unwrap();
        assert_eq!((row.view.x, row.preset.as_deref()), (1.5, None));
    }
}

//! The app's state: the simulated clock and the picture at it, the moment played back to, what the
//! watch keeps, and the track picked and followed.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, SharedString, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Toast, ToastKind, TrackAffiliation, affiliation_name};
use sokkel_gpui_maps::MapState;
use sokkel_gpui_tracking::simulate::{
    COAST_EPOCH, CoastEvent, CoastPicture, SimClock, coast_activity, coast_events, find_coast_contact, simulate_coast,
};
use sokkel_gpui_tracking::{Position, Track};
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame};

use crate::data::{Deed, Entry, HOUR, Judgment, ME, MINUTE, Settings, Task, ZoneRow, judged, seed_tasks, seed_zones};
use crate::dialogs::Asked;
use crate::pages::Page;

pub type Hand = tidevann_shared::Hand<Harbor>;

/// How far back the timeline and the log reach.
pub const BACK: i64 = 6 * HOUR;

/// How many bars the timeline's strip draws.
const BINS: usize = 36;

/// Which tasks the tasks' page lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TasksShown {
    #[default]
    Open,
    Closed,
    All,
}

/// Which lines the log lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogShown {
    #[default]
    All,
    Contacts,
    Affiliation,
    Tasks,
}

/// What a page holds while it is shown; the next visit starts it afresh.
#[derive(Default)]
pub struct Desk {
    pub map: Option<Entity<MapState>>,
    /// Whether the picked track's panel is open; the shell says until one is picked.
    pub panel: Option<bool>,
    pub tasks: TasksShown,
    pub log: LogShown,
}

/// What is kept for the next start; no rows of a kind while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    settings: Settings,
    clock: Option<i64>,
    tasks: Option<Vec<Task>>,
    zones: Option<Vec<ZoneRow>>,
    entries: Option<Vec<Entry>>,
    judgments: Option<Vec<Judgment>>,
}

pub struct Harbor {
    pub frame: Frame,
    settings: Settings,
    pub tasks: Collection<Task>,
    pub zones: Collection<ZoneRow>,
    pub entries: Collection<Entry>,
    pub judgments: Collection<Judgment>,
    clock: Entity<SimClock>,
    /// The simulated moment the watch stands at.
    now: i64,
    live: CoastPicture,
    /// The picture at the moment played back to; none while live.
    back: Option<CoastPicture>,
    /// What the feed saw happen, up to the clock's last whole minute.
    pub events: Vec<CoastEvent>,
    /// How many contacts were heard in each stretch, up to the clock's last ten minutes.
    pub activity: Vec<f64>,
    /// The id of the track or the zone picked, shared by the lists and the maps.
    picked: Option<SharedString>,
    /// The track the map keeps centered.
    pub followed: Option<SharedString>,
    pub asked: Option<Asked>,
    pub desk: Desk,
}

impl Demo for Harbor {
    const NAME: &'static str = "harbor";
    const THEMES: &'static [&'static str] = &["tidevann", "darkroom", "contrast", "paper"];
    type Kept = Kept;

    fn title() -> String {
        "Harbor watch".to_owned()
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::default();
        let speed = f64::from(settings.speed);
        let clock = cx.new(|cx| {
            let mut clock = SimClock::new(COAST_EPOCH, cx);
            clock.set_speed(speed, cx);
            clock
        });
        cx.observe_in(&clock, window, |app, clock, window, cx| {
            let now = clock.read(cx).now();
            if app.now != now {
                app.pass(now);
                app.watch(window, cx);
            }
            cx.notify();
        })
        .detach();
        let mut app = Self {
            frame: Frame::new("units", window, cx),
            tasks: Collection::new("task", seed_tasks()),
            zones: Collection::new("zone", seed_zones()),
            entries: Collection::new("entry", Vec::new()),
            judgments: Collection::new("judgment", Vec::new()),
            clock,
            now: COAST_EPOCH,
            live: simulate_coast(settings.seed, COAST_EPOCH, &[]),
            settings,
            back: None,
            events: Vec::new(),
            activity: Vec::new(),
            picked: None,
            followed: None,
            asked: None,
            desk: Desk::default(),
        };
        app.look_back();
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            settings: self.settings.clone(),
            clock: Some(self.now),
            tasks: self.tasks.kept(),
            zones: self.zones.kept(),
            entries: self.entries.kept(),
            judgments: self.judgments.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.tasks.restore(kept.tasks);
        self.zones.restore(kept.zones);
        self.entries.restore(kept.entries);
        self.judgments.restore(kept.judgments);
        self.settings = kept.settings;
        self.now = kept.clock.unwrap_or(COAST_EPOCH);
        self.live = self.picture(self.now);
        self.look_back();
        let now = self.now;
        self.clock.update(cx, |clock, cx| clock.seek(now, cx));
        self.run(cx);
    }

    fn go(&mut self, path: &str) {
        let page = self.page();
        self.frame.go(path);
        if self.page() != page {
            self.desk = Desk::default();
        }
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Settings::default();
        let seed = fresh.seed;
        self.set(
            |now| match section {
                "units" => (now.unit, now.coordinates, now.degrees) = (fresh.unit, fresh.coordinates, fresh.degrees),
                "map" => {
                    (now.trails, now.labels, now.coverage, now.links) =
                        (fresh.trails, fresh.labels, fresh.coverage, fresh.links);
                }
                "feed" => (now.speed, now.paused) = (fresh.speed, fresh.paused),
                _ => {}
            },
            cx,
        );
        if section == "feed" {
            self.sow(seed);
        }
    }
}

/// A track that has turned hostile, and what it was.
struct Turned {
    track: SharedString,
    name: SharedString,
    was: TrackAffiliation,
}

impl Harbor {
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings, the clock's pace and pause with them. The seed is [`Harbor::sow`]'s.
    pub fn set(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        change(&mut self.settings);
        self.run(cx);
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (speed, paused) = (f64::from(self.settings.speed), self.settings.paused);
        self.clock.update(cx, |clock, cx| {
            if clock.speed() != speed {
                clock.set_speed(speed, cx);
            }
            match paused {
                true => clock.pause(cx),
                false => clock.play(cx),
            }
        });
    }

    /// Draws the waters from another seed, live.
    pub fn sow(&mut self, seed: u32) {
        if self.settings.seed == seed {
            return;
        }
        self.settings.seed = seed;
        self.live = self.picture(self.now);
        self.back = self.shown_at().map(|at| self.picture(at));
        self.look_back();
    }

    /// Puts the clock back to the first evening.
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        self.back = None;
        self.clock.update(cx, |clock, cx| clock.seek(COAST_EPOCH, cx));
    }

    pub fn now(&self) -> i64 {
        self.now
    }

    fn picture(&self, at: i64) -> CoastPicture {
        simulate_coast(self.settings.seed, at, &judged(self.judgments.rows()))
    }

    /// Goes on to a moment of the clock.
    fn pass(&mut self, now: i64) {
        let was = std::mem::replace(&mut self.now, now);
        if was.div_euclid(MINUTE) != now.div_euclid(MINUTE) {
            self.look_back();
        }
    }

    /// Finds what the feed saw over the hours before now, as the log and the timeline show it.
    fn look_back(&mut self) {
        let last = |stretch: i64| self.now.div_euclid(stretch) * stretch;
        let (seed, minute, ten) = (self.settings.seed, last(MINUTE), last(10 * MINUTE));
        self.events = coast_events(seed, minute - BACK, minute);
        let heard = coast_activity(seed, ten - BACK, ten, BINS);
        self.activity = heard.into_iter().map(|count| count as f64).collect();
    }

    /// Reads the live picture again and tells of each track in it that has turned hostile.
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.picture(self.now);
        let was: HashMap<_, _> = self.live.tracks.iter().map(|one| (&one.id, one.affiliation)).collect();
        let hostile = next
            .tracks
            .iter()
            .filter(|track| track.affiliation == TrackAffiliation::Hostile);
        let turned = hostile.filter_map(|track| {
            let was = was.get(&track.id).copied()?;
            (was != TrackAffiliation::Hostile).then(|| Turned {
                track: track.id.clone(),
                name: name_of(track),
                was,
            })
        });
        let turned: Vec<_> = turned.collect();
        self.live = next;
        for one in turned {
            let was = affiliation_name(one.was, cx).to_lowercase();
            let (hand, track) = (Hand::new(cx), one.track);
            let show = hand.press(move |app, _, _| {
                app.back = None;
                app.pick(Some(track.clone()));
                app.followed = Some(track.clone());
                app.go("watch");
            });
            Toast::new(format!("{} is hostile", one.name))
                .description(format!("It was {was}."))
                .kind(ToastKind::Error)
                .timeout(Duration::from_secs(8))
                .action("Show", show)
                .show(window, cx);
        }
    }

    /// The picture as it is now, played back or not.
    pub fn live(&self) -> &CoastPicture {
        &self.live
    }

    /// The picture the watch shows: the live one, or the one played back to.
    pub fn shown(&self) -> &CoastPicture {
        self.back.as_ref().unwrap_or(&self.live)
    }

    /// The moment played back to; none while live.
    pub fn shown_at(&self) -> Option<i64> {
        self.back.as_ref().map(|picture| picture.at)
    }

    /// Plays back to a moment, or goes back to live.
    pub fn show(&mut self, at: Option<i64>) {
        self.back = at.map(|at| self.picture(at));
    }

    /// The track the map keeps centered, while it is in the picture shown.
    pub fn following(&self) -> Option<&Track> {
        let followed = self.followed.as_ref()?;
        self.shown().tracks.iter().find(|track| track.id == *followed)
    }

    pub fn picked(&self) -> Option<&SharedString> {
        self.picked.as_ref()
    }

    /// Picks a track or a zone, or none. On the watch its panel opens.
    pub fn pick(&mut self, id: Option<SharedString>) {
        if self.picked == id {
            return;
        }
        if id.is_some() && self.page() == Some(Page::Watch) {
            self.desk.panel = Some(true);
        }
        self.picked = id;
    }

    /// Goes to the watch with a track picked there.
    pub fn show_track(&mut self, id: SharedString) {
        self.pick(Some(id));
        self.go("watch");
    }

    /// Where what is picked stands on the maps: a track shown, or a zone they draw.
    pub fn picked_at(&self) -> Option<Position> {
        let id = self.picked.as_ref()?;
        let track = self.shown().tracks.iter().find(|track| track.id == *id);
        track.map(|track| track.position).or_else(|| {
            let zone = self.zones.get(id).filter(|zone| zone.visible)?;
            crate::map::zone(zone).center()
        })
    }

    /// Sets a track's affiliation from now on, and logs it.
    pub fn judge(
        &mut self,
        id: &SharedString,
        affiliation: TrackAffiliation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let live = self.live.tracks.iter().find(|track| track.id == *id);
        let was = live.map(|track| track.affiliation);
        if was == Some(affiliation) {
            return;
        }
        // one that is only in the picture played back has left the live one
        let (name, kind) = match live {
            Some(track) => (name_of(track), Some(track.kind)),
            None => match find_coast_contact(self.settings.seed, id, self.now) {
                Some(contact) => (contact.name(self.now), Some(contact.kind)),
                None => (id.clone(), None),
            },
        };
        let at = self.now;
        let answer = self.judgments.create(|row| Judgment {
            id: row,
            track: id.clone(),
            affiliation,
            at,
            by: ME.into(),
        });
        self.frame.follow(answer, cx);
        let track = kind.map(|kind| (id.clone(), kind));
        self.log(track, name, Deed::Judged { was, affiliation }, cx);
        self.show(self.shown_at());
        self.watch(window, cx);
    }

    /// Writes a line of the log, now.
    pub fn log(
        &mut self,
        track: Option<(SharedString, sokkel_gpui::TrackKind)>,
        name: SharedString,
        deed: Deed,
        cx: &mut Context<Self>,
    ) {
        let at = self.now;
        let answer = self.entries.create(|id| Entry {
            id,
            at,
            track,
            name,
            deed,
            by: ME.into(),
        });
        self.frame.follow(answer, cx);
    }

    /// Shows or hides a zone on the maps, and logs it.
    pub fn show_zone(&mut self, id: &str, visible: bool, cx: &mut Context<Self>) {
        let answer = self.zones.update(id, |zone| zone.visible = visible);
        if let Some(zone) = self.frame.follow(answer, cx) {
            let done = if visible { "Showed" } else { "Hid" };
            let words = format!("{done} the zone {}", zone.label);
            self.log(None, zone.label, Deed::Zone(words.into()), cx);
        }
    }
}

/// What a track is called: its id until it has said its name.
pub fn name_of(track: &Track) -> SharedString {
    track.label.clone().unwrap_or_else(|| track.id.clone())
}

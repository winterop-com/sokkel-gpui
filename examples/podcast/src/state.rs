//! The listener's podcasts and the player, on a clock of their own: what was listened to is counted
//! by the second, the place in an episode is kept every few, downloads come in a little at a time
//! and a sleep timer runs out, each at its moment however seldom the clock is moved.

use std::sync::Arc;

use gpui::SharedString;
use sokkel_gpui::Zone;
use sokkel_gpui_media::{SleepState, SleepTimer, chapter_starts};

use crate::backend::{
    Download, EpisodeState, Listen, Player, Prefs, ShowState, day, seed_episodes, seed_listens, seed_player, seed_shows,
};
use crate::catalog::{episode_by_id, episodes, show_by_id};
use crate::js::round;
use crate::script::{Script, length_of, script_of};

/// How often the time listened is written down while playing, in seconds.
const LOG_EVERY: u32 = 15;

/// How long the backend takes to change a row, and to ask for new episodes.
const LATENCY: i64 = 150;
const CHECK_TAKES: i64 = 900;

/// The longest the playhead goes at once, so it stops at the end of a chapter.
const STRIDE: i64 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Next,
    End,
}

/// What the listener is told, once it is taken up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Toast(&'static str, SharedString),
    /// So many new episodes came, for the page that asked or for none.
    Checked {
        count: usize,
        page: bool,
    },
    StatsCleared,
}

/// The time listened, counted while playing until it is written down.
#[derive(Default)]
struct Heard {
    show: SharedString,
    seconds: i64,
    content: f64,
    finished: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    /// Keeps the place in what plays.
    Keep,
    /// Counts a second listened.
    Count,
    Download,
    Sleep,
    Check {
        page: bool,
    },
    ClearStats,
}

impl Job {
    /// How long until it is due, and whether it is due again as long after.
    fn due(self) -> (i64, bool) {
        match self {
            Self::Keep => (5000, true),
            Self::Count | Self::Sleep => (1000, true),
            Self::Download => (400, true),
            Self::Check { .. } => (CHECK_TAKES, false),
            Self::ClearStats => (LATENCY, false),
        }
    }
}

pub struct Podcasts {
    /// The clock, in milliseconds.
    pub now: i64,
    pub zone: Zone,
    pub shows: Vec<ShowState>,
    pub episodes: Vec<EpisodeState>,
    pub player: Player,
    pub prefs: Prefs,
    /// The time listened, what was written first last.
    pub listens: Vec<Listen>,
    pub playing: bool,
    pub told: Vec<Told>,
    /// The episode played this time, and how far it is, in seconds. Until one is played the player
    /// shows where the last was left.
    loaded: Option<SharedString>,
    at: f64,
    sleep: SleepState,
    /// When the sleep timer last heard where the episode is.
    slept: i64,
    heard: Heard,
    /// The seconds counted since playing began.
    counted: u32,
    /// What is due and when; of two due at once the one waiting longest goes first.
    jobs: Vec<(i64, Job)>,
}

fn title_of(id: &str) -> SharedString {
    episode_by_id(id).map_or_else(|| id.to_owned().into(), |episode| episode.title.into())
}

fn show_title(id: &str) -> SharedString {
    show_by_id(id).map_or("", |show| show.title).into()
}

impl Podcasts {
    /// As the demo starts at `now`.
    pub fn new(now: i64, zone: Zone) -> Self {
        Self {
            now,
            shows: seed_shows(now),
            episodes: seed_episodes(now),
            player: seed_player(),
            prefs: Prefs::default(),
            listens: seed_listens(now, &zone),
            zone,
            playing: false,
            told: Vec::new(),
            loaded: None,
            at: 0.0,
            sleep: SleepState::default(),
            slept: now,
            heard: Heard::default(),
            counted: 0,
            jobs: Vec::new(),
        }
    }

    pub fn current(&self) -> Option<&SharedString> {
        self.player.current.as_ref()
    }

    /// Whether what the player shows was played, so there is a sound to draw.
    pub fn sounds(&self) -> bool {
        self.loaded.is_some() && self.loaded == self.player.current
    }

    pub fn position(&self) -> f64 {
        if self.sounds() {
            return self.at;
        }
        self.current()
            .and_then(|id| self.episode(id))
            .map_or(0.0, |row| row.position)
    }

    pub fn script(&self) -> Option<Arc<Script>> {
        script_of(self.current()?)
    }

    fn starts(&self) -> Vec<f64> {
        self.script()
            .map_or_else(Vec::new, |script| chapter_starts(&script.chapters))
    }

    pub fn episode(&self, id: &str) -> Option<&EpisodeState> {
        self.episodes.iter().find(|row| row.id == id)
    }

    pub fn is_out(&self, id: &str) -> bool {
        self.episode(id).is_some_and(|row| row.out)
    }

    pub fn follows(&self, show: &str) -> bool {
        self.shows.iter().any(|row| row.id == show && row.subscribed)
    }

    pub fn sleep(&self) -> &SleepState {
        &self.sleep
    }

    /// Whether New is asking for episodes.
    pub fn checking(&self) -> bool {
        self.waits(Job::Check { page: true })
    }

    pub fn clearing_stats(&self) -> bool {
        self.waits(Job::ClearStats)
    }

    /// Whether time changes anything.
    pub fn moves(&self) -> bool {
        self.playing || !self.jobs.is_empty()
    }

    /// Lets time pass until `to`, the playhead moving with it while something plays.
    pub fn run(&mut self, to: i64) {
        while self.now < to {
            let from = self.now;
            self.advance((from + STRIDE).min(to));
            if self.playing {
                let at = self.at + (self.now - from) as f64 / 1000.0 * self.player.rate;
                let length = self.loaded.as_deref().map_or(0.0, length_of);
                if at < length { self.played_to(at) } else { self.ended() }
            }
        }
    }

    /// Does what falls due until `to`, the playhead left where it is.
    pub fn advance(&mut self, to: i64) {
        loop {
            let next = self.jobs.iter().enumerate().min_by_key(|(_, (at, _))| *at);
            let Some((nth, (at, job))) = next.map(|(nth, due)| (nth, *due)).filter(|(_, (at, _))| *at <= to) else {
                break;
            };
            self.now = at;
            match job.due() {
                (after, true) => self.jobs[nth].0 += after,
                _ => {
                    self.jobs.remove(nth);
                }
            }
            self.fall_due(job);
            self.settle();
        }
        self.now = self.now.max(to);
    }

    fn fall_due(&mut self, job: Job) {
        match job {
            Job::Keep => self.keep_place(),
            Job::Count => {
                self.heard.seconds += 1;
                self.heard.content += self.player.rate;
                self.counted += 1;
                if self.counted.is_multiple_of(LOG_EVERY) {
                    self.write_listens();
                }
            }
            Job::Download => {
                for row in self.episodes.iter_mut().filter(|row| row.download == Download::Running) {
                    let step = 0.05 + ((row.id.len() * 7) % 5) as f64 * 0.015;
                    row.progress = (row.progress + step).min(1.0);
                    if row.progress >= 1.0 {
                        row.download = Download::Kept;
                    }
                }
            }
            Job::Sleep => self.sleep_on(1.0),
            Job::Check { page } => {
                let count = self.bring_new();
                self.told.push(Told::Checked { count, page });
            }
            Job::ClearStats => {
                self.listens.clear();
                self.told.push(Told::StatsCleared);
            }
        }
    }

    /// The next episode of each followed show that has one still to come. Says how many came.
    fn bring_new(&mut self) -> usize {
        let followed = self.shows.iter().filter(|show| show.subscribed);
        let next = followed.filter_map(|show| {
            let coming = episodes()
                .iter()
                .filter(|one| show.id == one.show && !self.is_out(&one.id));
            coming.min_by_key(|one| one.number).map(|one| &one.id)
        });
        let next: Vec<_> = next.collect();
        let (now, inbox, fetch) = (self.now, self.prefs.inbox, self.prefs.auto_download);
        for id in &next {
            self.change(id, |row| {
                (row.out, row.out_at, row.inbox) = (true, now, inbox);
                if fetch {
                    (row.download, row.progress) = (Download::Running, 0.0);
                }
            });
        }
        next.len()
    }

    fn waits(&self, job: Job) -> bool {
        self.jobs.iter().any(|(_, due)| *due == job)
    }

    fn keep_up(&mut self, job: Job, on: bool) {
        match (on, self.waits(job)) {
            (true, false) => self.jobs.push((self.now + job.due().0, job)),
            (false, true) => self.jobs.retain(|(_, due)| *due != job),
            _ => {}
        }
    }

    /// Has the clock keep up what now goes on, and nothing else.
    fn settle(&mut self) {
        let minutes = matches!(self.sleep.timer(), Some(SleepTimer::Minutes(_)));
        self.keep_up(Job::Sleep, minutes && self.playing);
        self.keep_up(Job::Keep, self.playing);
        self.keep_up(Job::Count, self.playing);
        if !self.playing {
            self.counted = 0;
        }
        let downloads = self.episodes.iter().any(|row| row.download == Download::Running);
        self.keep_up(Job::Download, downloads);
    }

    /// Tells the sleep timer where the episode is, so many seconds after it last heard.
    fn sleep_on(&mut self, seconds: f64) {
        let (position, starts) = (self.position(), self.starts());
        self.slept = self.now;
        if self.sleep.step(seconds, self.playing, position, &starts) {
            self.pause();
        }
    }

    fn change(&mut self, id: &str, change: impl FnOnce(&mut EpisodeState)) {
        if let Some(row) = self.episodes.iter_mut().find(|row| row.id == id) {
            change(row);
        }
    }

    fn keep_place(&mut self) {
        if let Some(id) = self.loaded.clone() {
            let (at, now) = (self.at, self.now);
            self.change(&id, |row| (row.position, row.heard) = (at, Some(now)));
        }
    }

    fn write_listens(&mut self) {
        let show = self.heard.show.clone();
        let heard = std::mem::replace(
            &mut self.heard,
            Heard {
                show: show.clone(),
                ..Heard::default()
            },
        );
        if show.is_empty() || (heard.seconds == 0 && heard.finished == 0) {
            return;
        }
        let day = day(0, self.now, &self.zone);
        let content = round(heard.content) as i64;
        match self.listens.iter_mut().find(|row| row.day == day && row.show == show) {
            Some(found) => {
                found.seconds += heard.seconds;
                found.content += content;
                found.finished += heard.finished;
            }
            None => self.listens.insert(
                0,
                Listen {
                    day,
                    show,
                    seconds: heard.seconds,
                    content,
                    finished: heard.finished,
                },
            ),
        }
    }

    fn pause(&mut self) {
        if std::mem::take(&mut self.playing) {
            self.keep_place();
            self.write_listens();
        }
    }

    fn load(&mut self, id: &SharedString, at: f64) {
        (self.loaded, self.at) = (Some(id.clone()), at);
        let show = episode_by_id(id).map_or("", |episode| episode.show);
        if self.heard.show != show {
            self.write_listens();
            self.heard.show = show.into();
        }
    }

    /// Where an episode picks up: where it was left, or the start once played or all but finished.
    fn resumes_at(&self, id: &str) -> f64 {
        match self.episode(id) {
            Some(row) if !row.played && row.position < length_of(id) - 2.0 => row.position,
            _ => 0.0,
        }
    }

    fn begin(&mut self, id: &SharedString, at: Option<f64>) {
        self.keep_place();
        let from = at.unwrap_or_else(|| self.resumes_at(id));
        if self.current() != Some(id) {
            self.player.rate = self.prefs.speed;
        }
        self.player.current = Some(id.clone());
        self.player.queue.retain(|one| one != id);
        self.change(id, |row| row.played = false);
        if self.loaded.as_ref() == Some(id) {
            self.at = from;
        } else {
            self.load(id, from);
        }
        self.playing = true;
    }

    /// Plays an episode from a moment or from where it picks up; without a moment the one that is on
    /// is paused, or plays on.
    pub fn play(&mut self, id: &SharedString, at: Option<f64>) {
        if self.current() == Some(id) && self.sounds() && at.is_none() {
            self.set_playing(!self.playing);
            return;
        }
        self.begin(id, at);
        self.heard_at();
    }

    pub fn set_playing(&mut self, on: bool) {
        let Some(id) = self.current().cloned() else { return };
        if !on {
            self.pause();
        } else if self.sounds() {
            self.playing = true;
        } else {
            self.begin(&id, None);
        }
        self.heard_at();
    }

    /// What follows from the playhead having moved, or stopped.
    fn heard_at(&mut self) {
        if self.sleep.timer() == Some(SleepTimer::Chapter) {
            self.sleep_on((self.now - self.slept) as f64 / 1000.0);
        }
        self.slept = self.now;
        self.settle();
    }

    pub fn seek(&mut self, seconds: f64) {
        let Some(id) = self.current().cloned() else { return };
        let to = seconds.min(length_of(&id)).max(0.0);
        if self.sounds() {
            self.at = to;
        } else {
            self.change(&id, |row| row.position = to);
        }
        self.heard_at();
    }

    pub fn skip(&mut self, by: f64) {
        self.seek(self.position() + by);
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.player.rate = rate;
    }

    pub fn set_volume(&mut self, volume: f64) {
        (self.player.volume, self.player.muted) = (volume, false);
    }

    /// Plays the first in the queue. Says whether there was one.
    pub fn play_next(&mut self) -> bool {
        let Some(next) = self.player.queue.first().cloned() else {
            return false;
        };
        self.play(&next, None);
        true
    }

    /// The playhead came to `seconds` by playing.
    pub fn played_to(&mut self, seconds: f64) {
        self.at = seconds;
        self.heard_at();
    }

    /// What plays came to its end.
    pub fn ended(&mut self) {
        let Some(id) = self.loaded.clone() else { return };
        self.at = length_of(&id);
        self.pause();
        self.heard.finished += 1;
        self.write_listens();
        let (now, archive) = (self.now, self.prefs.archive_played);
        self.change(&id, |row| {
            (row.played, row.position, row.heard) = (true, 0.0, Some(now));
            row.inbox &= !archive;
        });
        let next = self.player.queue.first().cloned();
        if !self.sleep.ended()
            && let Some(next) = next.filter(|_| self.prefs.continue_queue)
        {
            self.told.push(Told::Toast("Up next", title_of(&next)));
            self.begin(&next, None);
        }
        self.heard_at();
    }

    /// Keeps the place and the time listened, as the listener leaves.
    pub fn away(&mut self) {
        self.keep_place();
        self.write_listens();
    }

    pub fn queue_add(&mut self, id: &SharedString, place: Where) {
        let queue = &mut self.player.queue;
        let title = match place {
            _ if self.player.current.as_ref() == Some(id) => "Already playing",
            Where::Next => {
                queue.retain(|one| one != id);
                queue.insert(0, id.clone());
                "Plays next"
            }
            Where::End => {
                queue.retain(|one| one != id);
                queue.push(id.clone());
                "Added to the queue"
            }
        };
        self.told.push(Told::Toast(title, title_of(id)));
    }

    pub fn queue_remove(&mut self, id: &str) {
        self.player.queue.retain(|one| one != id);
    }

    pub fn queue_move(&mut self, from: usize, to: usize) {
        let queue = &mut self.player.queue;
        if from < queue.len() && to < queue.len() {
            let moved = queue.remove(from);
            queue.insert(to, moved);
        }
    }

    pub fn mark_played(&mut self, id: &str, played: bool) {
        let archive = played && self.prefs.archive_played;
        self.change(id, |row| {
            (row.played, row.position) = (played, 0.0);
            row.inbox &= !archive;
        });
        if self.sounds() && self.current().is_some_and(|current| current == id) {
            self.pause();
            self.at = 0.0;
            self.heard_at();
        }
    }

    pub fn star(&mut self, id: &str, starred: bool) {
        self.change(id, |row| row.starred = starred);
    }

    pub fn archive(&mut self, id: &str) {
        self.change(id, |row| row.inbox = false);
    }

    pub fn archive_all(&mut self) {
        for row in &mut self.episodes {
            row.inbox = false;
        }
    }

    pub fn download(&mut self, id: &str) {
        self.change(id, |row| (row.download, row.progress) = (Download::Running, 0.0));
        self.settle();
    }

    /// Removes a download, or stops one on its way.
    pub fn remove_download(&mut self, id: &str) {
        self.change(id, |row| (row.download, row.progress) = (Download::Idle, 0.0));
        self.settle();
    }

    pub fn remove_all_downloads(&mut self) {
        for row in &mut self.episodes {
            (row.download, row.progress) = (Download::Idle, 0.0);
        }
        self.settle();
    }

    /// Asks for new episodes, which come a moment later; `page` where New waits for the answer.
    pub fn check_for_new(&mut self, page: bool) {
        self.jobs.push((self.now + CHECK_TAKES, Job::Check { page }));
    }

    pub fn subscribe(&mut self, show: &str) {
        self.set_subscribed(show, true);
        let out = episodes().iter().filter(|one| one.show == show && self.is_out(&one.id));
        let latest = out.max_by_key(|one| one.number);
        let (inbox, fetch) = (self.prefs.inbox, self.prefs.auto_download);
        if let Some(latest) = latest {
            self.change(&latest.id, |row| {
                if row.played {
                    return;
                }
                row.inbox |= inbox;
                if fetch && row.download == Download::Idle {
                    (row.download, row.progress) = (Download::Running, 0.0);
                }
            });
        }
        self.told.push(Told::Toast("Following", show_title(show)));
        self.settle();
    }

    pub fn unsubscribe(&mut self, show: &str) {
        self.set_subscribed(show, false);
        for episode in episodes().iter().filter(|one| one.show == show) {
            self.archive(&episode.id);
        }
        self.told.push(Told::Toast("No longer following", show_title(show)));
    }

    fn set_subscribed(&mut self, show: &str, on: bool) {
        let since = on.then_some(self.now);
        if let Some(row) = self.shows.iter_mut().find(|row| row.id == show) {
            (row.subscribed, row.since) = (on, since);
        }
    }

    /// Forgets the time listened, as the backend answers.
    pub fn clear_stats(&mut self) {
        self.keep_up(Job::ClearStats, true);
    }

    pub fn set_sleep(&mut self, timer: Option<SleepTimer>) {
        if self.sleep.timer() != timer {
            self.keep_up(Job::Sleep, false);
        }
        let (position, starts) = (self.position(), self.starts());
        self.sleep.set(timer, position, &starts);
        self.slept = self.now;
        self.settle();
    }

    /// Takes up what was kept, what is on not yet played this time.
    pub fn restore(
        &mut self,
        shows: Vec<ShowState>,
        episodes: Vec<EpisodeState>,
        player: Player,
        prefs: Prefs,
        listens: Vec<Listen>,
    ) {
        *self = Self {
            shows,
            episodes,
            player,
            prefs,
            listens,
            ..Self::new(self.now, self.zone.clone())
        };
        self.settle();
    }
}

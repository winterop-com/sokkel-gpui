//! The player: the queue it plays from, where along the song it stands, and radio, which keeps
//! making the next song. The app says here how far a song has been heard and when it has ended.
//! Where the web draws from `Math.random`, the caller passes the draw.

use gpui::SharedString;
use sokkel_gpui_media::{Queue, QueueOptions, QueueWhere, RepeatMode, Seed, ShuffleOptions};

use crate::catalog::{Song, Station, radio_song, station_of};
use crate::data::{Entry, Left, Library, Radio, Source};
use crate::js::base36;

/// How many songs a station keeps waiting after the one playing.
const RADIO_AHEAD: usize = 3;

/// Seconds into a song past which going back starts it again.
const RESTART_AFTER: f64 = 3.0;

/// How often the position is kept while a song plays, in milliseconds.
const KEEP_EVERY: i64 = 5000;

/// The quiet the web waits for before it keeps a change, in milliseconds.
const KEEP_QUIET: i64 = 400;

pub struct Player {
    pub queue: Queue<Entry>,
    pub source: Option<Source>,
    pub radio: Option<Radio>,
    pub playing: bool,
    /// Seconds into the song.
    pub position: f64,
    /// Where the song's sound is yet to be put, until the app has put it there.
    pub placed: Option<Placed>,
    /// When the position was last kept.
    last_kept: i64,
}

/// How the sound comes to the player's position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placed {
    /// At once.
    There,
    /// Under the song before, which goes in so many seconds as this one comes up.
    Fading(f64),
}

/// Where a list of songs starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// On this one, shuffled where the player stands so.
    At(usize),
    /// On this one, in the list's own order.
    InOrder(usize),
    /// On any one, shuffled.
    Shuffled,
}

impl Player {
    /// Stands as it was left, paused; at the song's start unless it is to `resume`. A song that is
    /// gone since is left out, and the rest starts from its first.
    pub fn new(library: &Library, resume: bool) -> Self {
        let left = library.left.clone();
        let there = |entry: &&Entry| library.song(&entry.song).is_some();
        let entries: Vec<Entry> = left.queue.items().iter().filter(there).cloned().collect();
        let queue = if entries.len() == left.queue.items().len() {
            left.queue
        } else {
            let repeat = left.queue.repeat();
            Queue::new(
                entries,
                QueueOptions {
                    repeat,
                    ..QueueOptions::default()
                },
            )
        };
        let mut player = Self {
            queue,
            source: left.source,
            radio: left.radio,
            playing: false,
            position: 0.0,
            placed: Some(Placed::There),
            last_kept: 0,
        };
        if resume {
            let most = (player.duration(library) - 0.5).max(0.0);
            player.position = left.position.min(most);
        }
        player
    }

    /// The song playing or paused.
    pub fn song(&self, library: &Library) -> Option<Song> {
        library.song(&self.queue.item()?.song)
    }

    /// The song after this one, for its sound to be made ahead.
    pub fn next_song(&self, library: &Library) -> Option<Song> {
        library.song(&self.queue.ended()?.item()?.song)
    }

    fn duration(&self, library: &Library) -> f64 {
        self.song(library).map_or(0.0, |song| song.duration)
    }

    /// Keeps where the player stands, for the next start.
    pub fn keep(&mut self, library: &mut Library, now: i64) {
        self.last_kept = now;
        library.left = Left {
            queue: self.queue.clone(),
            position: self.position,
            source: self.source.clone(),
            radio: self.radio.clone(),
        };
    }

    fn keep_soon(&mut self, library: &mut Library, now: i64) {
        self.keep(library, now + KEEP_QUIET);
    }

    fn place(&mut self, position: f64) {
        (self.position, self.placed) = (position, Some(Placed::There));
    }

    /// Stands at the current song's start, and plays it if asked.
    fn cue(&mut self, library: &mut Library, play: bool, now: i64) {
        self.place(0.0);
        self.playing &= play;
        let Some(song) = self.song(library) else {
            self.playing = false;
            return;
        };
        if play {
            self.playing = true;
            library.played(&song.id, now);
        }
    }

    /// Plays the current song of a queue from its start.
    fn go(&mut self, library: &mut Library, queue: Queue<Entry>, now: i64) {
        self.queue = queue;
        self.top_up_radio(library);
        self.cue(library, true, now);
        self.keep(library, now);
    }

    /// Makes more of the station's songs as the queue nears its end, so it never runs out.
    fn top_up_radio(&mut self, library: &Library) {
        let Some(radio) = &mut self.radio else { return };
        let Some(station) = station_of(&radio.station, &library.stations) else {
            return;
        };
        let missing = RADIO_AHEAD.saturating_sub(self.queue.up_next().len()) as u64;
        let fresh = (0..missing).map(|index| Self::on_air(&station, radio.made + index));
        self.queue = self.queue.add(&fresh.collect::<Vec<_>>(), QueueWhere::End);
        radio.made += missing;
    }

    fn on_air(station: &Station, index: u64) -> Entry {
        let id = radio_song(station, index).id;
        Entry {
            key: id.clone(),
            song: id,
        }
    }

    /// Plays `songs`, which came from `source`.
    pub fn play_songs(
        &mut self,
        library: &mut Library,
        songs: &[SharedString],
        source: Source,
        start: Start,
        now: i64,
        mut random: impl FnMut() -> f64,
    ) {
        if songs.is_empty() {
            return;
        }
        let stamp = base36(now);
        let entries = Entry::each(songs, |index| format!("{index}~{stamp}")).collect();
        let (start, shuffle) = match start {
            Start::At(start) => (start as f64, self.queue.shuffle()),
            Start::InOrder(start) => (start as f64, false),
            Start::Shuffled => ((random() * songs.len() as f64).floor(), true),
        };
        let repeat = match self.queue.repeat() {
            RepeatMode::One => RepeatMode::Off,
            repeat => repeat,
        };
        let options = QueueOptions {
            start: Some(start),
            shuffle: Some(shuffle),
            repeat,
            seed: Some(Seed::Number((random() * 1e9).floor())),
            order: None,
        };
        (self.source, self.radio) = (Some(source), None);
        self.go(library, Queue::new(entries, options), now);
    }

    /// Plays a station: one of its songs after another, without end.
    pub fn play_station(&mut self, library: &mut Library, station: &Station, now: i64) {
        self.source = Some(Source::new(station.name.clone(), "radio"));
        self.radio = Some(Radio {
            station: station.id.clone(),
            made: 1,
        });
        let first = Queue::new(vec![Self::on_air(station, 0)], QueueOptions::default());
        self.go(library, first, now);
    }

    pub fn set_playing(&mut self, library: &mut Library, on: bool, now: i64) {
        if on == self.playing || self.song(library).is_none() {
            return;
        }
        self.playing = on;
        if !on {
            self.keep(library, now);
        }
    }

    /// Goes to `seconds` into the song.
    pub fn seek(&mut self, library: &mut Library, seconds: f64, now: i64) {
        self.place(seconds.min(self.duration(library)).max(0.0));
        self.keep_soon(library, now);
    }

    pub fn seek_by(&mut self, library: &mut Library, seconds: f64, now: i64) {
        self.seek(library, self.position + seconds, now);
    }

    pub fn next(&mut self, library: &mut Library, now: i64) {
        if let Some(next) = self.queue.next() {
            self.go(library, next, now);
        }
    }

    /// Goes back a song, or to this one's start: once it has played a while, on radio, and where
    /// there is none before.
    pub fn previous(&mut self, library: &mut Library, now: i64) {
        let early = self.position <= RESTART_AFTER && self.radio.is_none();
        match self.queue.previous().filter(|_| early) {
            Some(before) => self.go(library, before, now),
            None => self.seek(library, 0.0, now),
        }
    }

    /// Plays what stands at `place` in the play order.
    pub fn play_at(&mut self, library: &mut Library, place: usize, now: i64) {
        if let Some(index) = self.queue.order().get(place) {
            self.go(library, self.queue.play(*index), now);
        }
    }

    pub fn shuffle(&mut self, library: &mut Library, on: bool, now: i64, mut random: impl FnMut() -> f64) {
        let options = ShuffleOptions {
            seed: Some(Seed::Number((random() * 1e9).floor())),
            order: None,
        };
        self.queue = self.queue.shuffled(on, options);
        self.keep_soon(library, now);
    }

    pub fn repeat(&mut self, library: &mut Library, mode: RepeatMode, now: i64) {
        self.queue = self.queue.repeating(mode);
        self.keep_soon(library, now);
    }

    /// Puts songs in the queue, right after the one playing or at its end.
    pub fn enqueue(&mut self, library: &mut Library, songs: &[SharedString], place: QueueWhere, now: i64) {
        let stamp = base36(now);
        let entries: Vec<Entry> = Entry::each(songs, |index| format!("{stamp}~{index}")).collect();
        let was_empty = self.queue.item().is_none();
        self.queue = self.queue.add(&entries, place);
        if was_empty {
            self.cue(library, false, now);
        }
        self.keep_soon(library, now);
    }

    /// Takes what stands at `places` in the play order out of the queue.
    pub fn dequeue(&mut self, library: &mut Library, places: &[usize], now: i64) {
        let order = self.queue.order();
        let indexes: Vec<i64> = places.iter().filter_map(|at| Some(*order.get(*at)? as i64)).collect();
        let gone = indexes.contains(&self.queue.index());
        self.queue = self.queue.remove(&indexes);
        if gone {
            self.cue(library, self.playing, now);
        }
        self.keep_soon(library, now);
    }

    /// Moves something from one place of the play order to another.
    pub fn move_in_queue(&mut self, library: &mut Library, from: usize, to: usize, now: i64) {
        self.queue = self.queue.moved(from, to);
        self.keep_soon(library, now);
    }

    /// Takes everything after the song playing out of the queue.
    pub fn clear_up_next(&mut self, library: &mut Library, now: i64) {
        let after = self
            .queue
            .up_next()
            .iter()
            .map(|entry| entry.position)
            .collect::<Vec<_>>();
        self.dequeue(library, &after, now);
    }

    /// The song was heard up to second `at`, or to its end. Songs that fade into each other start
    /// the next one `crossfade` seconds before this one's end.
    pub fn played_to(&mut self, library: &mut Library, at: f64, ended: bool, crossfade: f64, now: i64) {
        if !self.playing {
            return;
        }
        let fades = crossfade > 0.0 && self.duration(library) - at <= crossfade;
        let next = self.queue.ended().filter(|next| fades && next.at() != self.queue.at());
        if let Some(next) = next {
            self.go(library, next, now);
            self.placed = Some(Placed::Fading(crossfade));
        } else if ended {
            self.ended(library, now);
        } else {
            self.position = at;
            if now - self.last_kept > KEEP_EVERY {
                self.keep_soon(library, now);
            }
        }
    }

    /// The song has played to its end: the same again while it repeats, the next one, or a stop.
    pub fn ended(&mut self, library: &mut Library, now: i64) {
        match self.queue.ended() {
            Some(next) if next.at() != self.queue.at() => self.go(library, next, now),
            Some(_) => self.place(0.0),
            None => {
                self.playing = false;
                self.place(0.0);
                self.keep(library, now);
            }
        }
    }
}

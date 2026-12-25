//! What the listener keeps: favorites, playlists, downloads, the stations they made, what they
//! played, where the player stands and their settings. A new row stands first and a changed one in
//! its place; a row made here takes the id `<kind>-<now in base 36>-<count>`.

use std::time::Duration;

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui_media::{Queue, QueueOptions};

use crate::catalog::{Song, Station, StationKind, albums, bytes_of, song_of, songs, songs_of_album, station_from};
use crate::js::base36;
use crate::look::{Effect, Look, Ramp};

/// The moment the first rows were made: 2026-11-01 09:00 UTC.
const STARTED: i64 = 1_793_523_600_000;
const DAY: i64 = 86_400_000;

/// How many plays the history keeps.
const HISTORY: usize = 60;

/// How long one song of a download takes to come in.
pub const PER_SONG: Duration = Duration::from_millis(650);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FavoriteKind {
    Song,
    Album,
    Artist,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Favorite {
    pub kind: FavoriteKind,
    /// The id of what is starred.
    pub of: SharedString,
}

/// One place on a playlist or in the queue: a song may stand there twice, each under its own key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub key: SharedString,
    pub song: SharedString,
}

impl Entry {
    /// Entries for `songs`, each keyed by its song's id and `mark` of its index.
    pub fn each<'a>(songs: &'a [SharedString], mark: impl Fn(usize) -> String + 'a) -> impl Iterator<Item = Self> + 'a {
        songs.iter().enumerate().map(move |(index, song)| Self {
            key: format!("{song}~{}", mark(index)).into(),
            song: song.clone(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: SharedString,
    pub name: SharedString,
    pub description: SharedString,
    pub entries: Vec<Entry>,
    /// When it last changed, in milliseconds.
    pub updated: i64,
}

impl Playlist {
    /// Its address in the app.
    pub fn path(&self) -> SharedString {
        format!("playlists/{}", self.id).into()
    }
}

/// An album kept on the device, or coming in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub album: SharedString,
    /// How many of the album's songs are in; all of them once it is kept.
    pub done: usize,
    pub total: usize,
    pub bytes: f64,
    /// When it began, or was kept, in milliseconds.
    pub at: i64,
}

impl Download {
    pub fn kept(&self) -> bool {
        self.done >= self.total
    }
}

/// A station the listener started from an artist, an album or a song.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MadeStation {
    pub id: SharedString,
    pub kind: StationKind,
    /// The id of what it was started from.
    pub of: SharedString,
}

impl MadeStation {
    pub fn station(&self) -> Option<Station> {
        station_from(self.id.clone(), self.kind, &self.of)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Played {
    pub id: SharedString,
    pub song: SharedString,
}

/// Where what plays came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub label: SharedString,
    /// The address back to it.
    pub path: Option<SharedString>,
}

impl Source {
    pub fn new(label: impl Into<SharedString>, path: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            path: Some(path.into()),
        }
    }
}

/// The station playing, and how many songs it has made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Radio {
    pub station: SharedString,
    pub made: u64,
}

/// What the player was doing, so the next start picks up there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub queue: Queue<Entry>,
    /// Seconds into the song.
    pub position: f64,
    pub source: Option<Source>,
    pub radio: Option<Radio>,
}

impl Default for Left {
    /// The first album, ready to play.
    fn default() -> Self {
        let first = &albums()[0];
        let entries = songs_of_album(&first.id).into_iter().map(|song| Entry {
            key: song.id.clone(),
            song: song.id.clone(),
        });
        Self {
            queue: Queue::new(entries.collect(), QueueOptions::default()),
            position: 0.0,
            source: Some(Source::new(first.title.clone(), format!("albums/{}", first.id))),
            radio: None,
        }
    }
}

/// How the player's bar is laid out once it is grown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Rows,
    Panel,
    Stage,
}

/// How the albums' page orders them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlbumOrder {
    #[default]
    Recent,
    Title,
    Artist,
    Year,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub volume: f64,
    pub muted: bool,
    pub rate: f64,
    /// Seconds before a song's end that the next one starts; 0 plays them back to back.
    pub crossfade: f64,
    pub layout: Layout,
    /// The bar's height in pixels as it was left; none for the one line.
    pub bar_size: Option<f64>,
    /// Whether the visualizer rises behind the grown bar.
    pub bar_visualizer: bool,
    pub look: Look,
    pub ramp: Ramp,
    pub effect: Effect,
    /// Milliseconds the picture waits, for a slow speaker.
    pub delay: f64,
    /// Whether the player over the whole window shows the words in place of the picture.
    pub lyrics: bool,
    pub queue_open: bool,
    /// Whether the next start picks up where this one stopped.
    pub resume: bool,
    pub album_order: AlbumOrder,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 0.8,
            muted: false,
            rate: 1.0,
            crossfade: 0.0,
            layout: Layout::default(),
            bar_size: None,
            bar_visualizer: true,
            look: Look::default(),
            ramp: Ramp::default(),
            effect: Effect::default(),
            delay: 0.0,
            lyrics: false,
            queue_open: false,
            resume: true,
            album_order: AlbumOrder::default(),
        }
    }
}

/// Everything the listener keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub favorites: Vec<Favorite>,
    pub playlists: Vec<Playlist>,
    pub downloads: Vec<Download>,
    pub stations: Vec<MadeStation>,
    pub history: Vec<Played>,
    pub left: Left,
    pub settings: Settings,
    /// How many rows were made here, for the next one's id.
    made: u64,
}

fn first_favorites() -> Vec<Favorite> {
    let each = |kind, of: &[&'static str]| -> Vec<Favorite> {
        let row = |id: &&'static str| Favorite { kind, of: (*id).into() };
        of.iter().map(row).collect()
    };
    let songs = [
        "open-water-1-2",
        "open-water-1-4",
        "northern-coast-1-1",
        "high-desert-1-3",
        "glass-harbor-1-2",
        "sea-glass-1-1",
        "pilot-light-1-1",
    ];
    [
        each(FavoriteKind::Song, &songs),
        each(FavoriteKind::Album, &["open-water", "archipelago", "estuary"]),
        each(FavoriteKind::Artist, &["grace", "eelgrass"]),
    ]
    .concat()
}

fn first_playlists() -> Vec<Playlist> {
    let pick = |step: usize, count: usize, from: usize| -> Vec<Entry> {
        let all = songs();
        let picked = (0..count).map(|index| all[(from + index * step) % all.len()].id.clone());
        Entry::each(&picked.collect::<Vec<_>>(), |index| index.to_string()).collect()
    };
    let playlist = |id: &'static str, name: &'static str, says: &'static str, entries, days: i64| Playlist {
        id: id.into(),
        name: name.into(),
        description: says.into(),
        entries,
        updated: STARTED - days * DAY,
    };
    vec![
        playlist(
            "morning-run",
            "Morning run",
            "Fast songs for the coast road.",
            pick(11, 14, 3),
            0,
        ),
        playlist(
            "deep-focus",
            "Deep focus",
            "No words, nothing sudden.",
            pick(17, 12, 40),
            1,
        ),
        playlist("long-drive", "Long drive", "", pick(7, 20, 9), 2),
        playlist(
            "sunday-slow",
            "Sunday slow",
            "For the slow end of the week.",
            pick(23, 9, 61),
            5,
        ),
    ]
}

fn first_downloads() -> Vec<Download> {
    let albums = ["northern-coast", "sea-glass", "pilot-light"].into_iter().zip(0..);
    let row = |(album, days): (&'static str, i64)| {
        let total = songs_of_album(album).len();
        Download {
            album: album.into(),
            done: total,
            total,
            bytes: bytes_of_album(album),
            at: STARTED - days * DAY,
        }
    };
    albums.map(row).collect()
}

fn bytes_of_album(album: &str) -> f64 {
    songs_of_album(album).into_iter().map(bytes_of).sum()
}

fn first_history() -> Vec<Played> {
    let songs = ["glass-harbor-1-1", "lowlands-1-3", "shoals-1-2", "open-water-1-1"];
    let row = |(index, song): (usize, &'static str)| Played {
        id: format!("played-seed-{index}").into(),
        song: song.into(),
    };
    songs.into_iter().enumerate().map(row).collect()
}

impl Default for Library {
    fn default() -> Self {
        Self {
            favorites: first_favorites(),
            playlists: first_playlists(),
            downloads: first_downloads(),
            stations: Vec::new(),
            history: first_history(),
            left: Left::default(),
            settings: Settings::default(),
            made: 0,
        }
    }
}

impl Library {
    fn new_id(&mut self, kind: &str, now: i64) -> SharedString {
        self.made += 1;
        format!("{kind}-{}-{}", base36(now), self.made).into()
    }

    /// A song in the library, or one of a station's.
    pub fn song(&self, id: &str) -> Option<Song> {
        song_of(id, &self.stations)
    }

    pub fn star(&mut self, kind: FavoriteKind, id: &str, on: bool) {
        self.favorites.retain(|row| row.kind != kind || row.of != *id);
        if on {
            self.favorites.insert(0, Favorite { kind, of: id.into() });
        }
    }

    pub fn starred(&self, kind: FavoriteKind, id: &str) -> bool {
        self.favorites.iter().any(|row| row.kind == kind && row.of == *id)
    }

    pub fn playlist(&self, id: &str) -> Option<&Playlist> {
        self.playlists.iter().find(|row| row.id == *id)
    }

    /// The songs on a playlist that there still are, each with its place's key.
    pub fn listed(&self, playlist: &Playlist) -> Vec<(SharedString, Song)> {
        let there = |entry: &Entry| Some((entry.key.clone(), self.song(&entry.song)?));
        playlist.entries.iter().filter_map(there).collect()
    }

    fn change(&mut self, id: &str, now: i64, change: impl FnOnce(&mut Playlist)) {
        if let Some(row) = self.playlists.iter_mut().find(|row| row.id == *id) {
            change(row);
            row.updated = now;
        }
    }

    /// Makes a playlist of `songs` and says its id.
    pub fn create_playlist(&mut self, name: &str, songs: &[SharedString], now: i64) -> SharedString {
        let id = self.new_id("playlist", now);
        let row = Playlist {
            id: id.clone(),
            name: name.into(),
            description: SharedString::default(),
            entries: Entry::each(songs, |index| format!("{index}~{id}")).collect(),
            updated: now,
        };
        self.playlists.insert(0, row);
        id
    }

    pub fn rename_playlist(&mut self, id: &str, name: &str, now: i64) {
        self.change(id, now, |row| row.name = name.trim().into());
    }

    pub fn describe_playlist(&mut self, id: &str, words: &str, now: i64) {
        self.change(id, now, |row| row.description = words.trim().into());
    }

    pub fn delete_playlist(&mut self, id: &str) {
        self.playlists.retain(|row| row.id != *id);
    }

    /// Adds songs at a playlist's end.
    pub fn add_to_playlist(&mut self, id: &str, songs: &[SharedString], now: i64) {
        let stamp = base36(now);
        let fresh = Entry::each(songs, |index| format!("{stamp}~{index}"));
        self.change(id, now, |row| row.entries.extend(fresh));
    }

    /// Moves a song on a playlist from one place to another, counted among those there still are.
    pub fn move_in_playlist(&mut self, id: &str, from: usize, to: usize, now: i64) {
        let Some(playlist) = self.playlist(id) else { return };
        let there = |entry: &&Entry| self.song(&entry.song).is_some();
        let mut entries: Vec<Entry> = playlist.entries.iter().filter(there).cloned().collect();
        if from.max(to) >= entries.len() {
            return;
        }
        let entry = entries.remove(from);
        entries.insert(to, entry);
        self.change(id, now, |row| row.entries = entries);
    }

    pub fn remove_from_playlist(&mut self, id: &str, key: &str, now: i64) {
        self.change(id, now, |row| row.entries.retain(|entry| entry.key != *key));
    }

    /// Notes that a song started.
    pub fn played(&mut self, song: &SharedString, now: i64) {
        if self.history.first().is_some_and(|row| row.song == *song) {
            return;
        }
        let id = self.new_id("played", now);
        self.history.insert(0, Played { id, song: song.clone() });
        self.history.truncate(HISTORY);
    }

    /// The station started from an artist, an album or a song: the one made from it before, or a new
    /// one among the listener's.
    pub fn start_station(&mut self, kind: StationKind, of: &str, now: i64) -> Option<Station> {
        let made = self.stations.iter().find(|row| row.kind == kind && row.of == *of);
        if let Some(made) = made {
            return made.station();
        }
        let station = station_from("".into(), kind, of)?;
        let id = self.new_id("station", now);
        let row = MadeStation {
            id: id.clone(),
            kind,
            of: of.into(),
        };
        self.stations.insert(0, row);
        Some(Station { id, ..station })
    }

    pub fn download_of(&self, album: &str) -> Option<&Download> {
        self.downloads.iter().find(|row| row.album == *album)
    }

    /// Starts keeping an album on this device, simulated: its songs come in one after another.
    pub fn download(&mut self, album: &str, now: i64) {
        self.remove_download(album);
        let row = Download {
            album: album.into(),
            done: 0,
            total: songs_of_album(album).len(),
            bytes: 0.0,
            at: now,
        };
        self.downloads.insert(0, row);
    }

    /// Stops a download, or removes a kept one; either way nothing of it stays.
    pub fn remove_download(&mut self, album: &str) {
        self.downloads.retain(|row| row.album != *album);
    }

    /// How many downloads are coming in.
    pub fn coming_in(&self) -> usize {
        self.downloads.iter().filter(|row| !row.kept()).count()
    }

    /// One song more for each download coming in.
    pub fn download_on(&mut self, now: i64) {
        for row in self.downloads.iter_mut().filter(|row| !row.kept()) {
            row.done += 1;
            if row.kept() {
                (row.bytes, row.at) = (bytes_of_album(&row.album), now);
            }
        }
    }
}

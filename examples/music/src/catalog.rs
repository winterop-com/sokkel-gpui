//! Tidevann's music library: the artists, their albums and every song on them, made up and fixed.
//! Each song's sound is drawn from its seed once it is first played ([`crate::synth`]), so its length
//! is known here before a note is made. Radio songs are made the same way, one after another.

use std::collections::HashMap;
use std::sync::LazyLock;

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::numbers::to_fixed;
use sokkel_gpui_media::{ArtworkCover, ArtworkHue as H, ArtworkMotif as M, cover_for, seed_hash};

use crate::data::MadeStation;
use crate::js::round;
use crate::synth::{RATE, Seeded, Style, length_of};

#[derive(Clone, Debug, PartialEq)]
pub struct Artist {
    pub id: SharedString,
    pub name: SharedString,
    pub style: Style,
    /// A sentence on who they are.
    pub about: &'static str,
    pub cover: ArtworkCover,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    pub id: SharedString,
    pub title: SharedString,
    pub artist: SharedString,
    pub year: i32,
    pub cover: ArtworkCover,
    /// How many discs it spans.
    pub discs: u32,
}

/// Whether a song has words, and whether they are timed to the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    Synced,
    Plain,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub id: SharedString,
    pub title: SharedString,
    pub album: SharedString,
    pub artist: SharedString,
    /// Another artist on it, credited under the title.
    pub with: Option<&'static str>,
    pub disc: u32,
    pub number: u32,
    /// Seconds, as the synthesizer will make it.
    pub duration: f64,
    /// What its sound is drawn from.
    pub seed: u32,
    pub style: Style,
    pub words: Words,
}

impl Song {
    /// Whether a station made it, so no album holds it.
    pub fn of_radio(&self) -> bool {
        self.id.starts_with("radio:")
    }

    /// Who plays it: `Ada`, `Ada with Grace`.
    pub fn by(&self) -> SharedString {
        let artist = artist_name(&self.artist);
        match self.with {
            Some(guest) => format!("{artist} with {guest}").into(),
            None => artist,
        }
    }
}

/// A radio station: an endless run of new songs in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub id: SharedString,
    pub name: SharedString,
    pub style: Style,
    /// What it plays, in a line.
    pub about: SharedString,
    pub cover: ArtworkCover,
    /// The artists its songs are credited to.
    pub artists: Vec<SharedString>,
}

type Cover = (M, H, H);

fn cover((motif, from, to): Cover) -> ArtworkCover {
    ArtworkCover { motif, from, to }
}

const ARTISTS: [(&str, Style, &str); 13] = [
    (
        "Ada",
        Style::Folk,
        "Songs written on a kitchen table on the coast, recorded in one take.",
    ),
    (
        "Brackwater Duo",
        Style::Electronic,
        "Two synthesizers and a drum machine, between the river and the sea.",
    ),
    (
        "Eelgrass",
        Style::Ambient,
        "Long, slow pieces that drift like weed in the current.",
    ),
    (
        "Grace",
        Style::Pop,
        "Bright songs about leaving harbors and coming home.",
    ),
    (
        "Harbor Quartet",
        Style::Chamber,
        "Strings and a piano, playing music for the waterfront.",
    ),
    (
        "Juniper Trio",
        Style::Folk,
        "Guitar, fiddle and three voices from the high moors.",
    ),
    (
        "Kelpwood",
        Style::Pop,
        "A four-piece with a soft spot for big choruses.",
    ),
    ("Larkspur", Style::Pop, "Summer records from a studio by the dunes."),
    ("Linus", Style::Electronic, "Night music for ferries and empty roads."),
    (
        "Margaret",
        Style::Ambient,
        "Field recordings and drones from the lighthouse years.",
    ),
    (
        "Northwater Choir",
        Style::Choir,
        "Thirty voices in a stone church by the fjord.",
    ),
    (
        "Saltmarsh Ensemble",
        Style::Chamber,
        "A small orchestra that plays where the tide comes in.",
    ),
    (
        "The Tidelines",
        Style::Band,
        "Loud guitars, louder drums, and songs about the weather.",
    ),
];

const ALBUMS: [(&str, &str, i32, Cover, u32); 28] = [
    ("Open Water", "Grace", 2025, (M::Wave, H::Blue, H::Teal), 1),
    ("Northern Coast", "Ada", 2024, (M::Sun, H::Violet, H::Pink), 1),
    ("High Desert", "Linus", 2024, (M::Peaks, H::Amber, H::Coral), 1),
    ("Glass Harbor", "Harbor Quartet", 2023, (M::Rings, H::Teal, H::Green), 1),
    ("Slow Current", "Margaret", 2023, (M::Bands, H::Jade, H::Blue), 1),
    ("Archipelago", "Juniper Trio", 2022, (M::Dots, H::Pink, H::Amber), 2),
    ("Lowlands", "Ada", 2022, (M::Bands, H::Green, H::Jade), 1),
    ("River Delta", "Grace", 2021, (M::Sun, H::Teal, H::Blue), 1),
    ("Meridian", "Larkspur", 2021, (M::Rings, H::Coral, H::Violet), 1),
    ("Salt and Cedar", "Linus", 2020, (M::Peaks, H::Jade, H::Teal), 1),
    ("Equinox", "Margaret", 2020, (M::Dots, H::Violet, H::Blue), 1),
    (
        "Morning Fjord",
        "Harbor Quartet",
        2019,
        (M::Wave, H::Pink, H::Violet),
        1,
    ),
    ("Highland", "Juniper Trio", 2019, (M::Peaks, H::Blue, H::Violet), 1),
    ("Atoll", "Grace", 2018, (M::Rings, H::Jade, H::Amber), 1),
    ("Coastal Plain", "Ada", 2017, (M::Wave, H::Green, H::Teal), 1),
    ("Tidewater", "Larkspur", 2016, (M::Sun, H::Coral, H::Pink), 2),
    ("Shoals", "Brackwater Duo", 2024, (M::Wave, H::Teal, H::Blue), 1),
    ("Neap Tide", "Brackwater Duo", 2021, (M::Bands, H::Blue, H::Violet), 1),
    ("Sea Glass", "Eelgrass", 2023, (M::Dots, H::Jade, H::Teal), 1),
    ("Quayside", "Eelgrass", 2020, (M::Rings, H::Amber, H::Pink), 1),
    ("Long Swell", "Eelgrass", 2018, (M::Wave, H::Violet, H::Blue), 1),
    ("Ebb and Flow", "Kelpwood", 2023, (M::Sun, H::Green, H::Amber), 1),
    (
        "Lantern Rock",
        "Northwater Choir",
        2022,
        (M::Peaks, H::Coral, H::Amber),
        1,
    ),
    ("Estuary", "Saltmarsh Ensemble", 2025, (M::Bands, H::Teal, H::Jade), 2),
    ("Skerries", "Saltmarsh Ensemble", 2019, (M::Rings, H::Blue, H::Teal), 1),
    ("Pilot Light", "The Tidelines", 2024, (M::Sun, H::Pink, H::Coral), 1),
    ("Driftwood", "The Tidelines", 2022, (M::Peaks, H::Jade, H::Green), 1),
    ("Shingle Beach", "The Tidelines", 2017, (M::Dots, H::Violet, H::Pink), 1),
];

const STATIONS: [(&str, Style, &str, Cover, &[Style]); 6] = [
    (
        "Slack Water",
        Style::Ambient,
        "Drones and slow pads for reading and sleep",
        (M::Wave, H::Blue, H::Violet),
        &[Style::Ambient],
    ),
    (
        "Harbor Lights",
        Style::Pop,
        "Bright songs with big choruses",
        (M::Sun, H::Amber, H::Pink),
        &[Style::Pop],
    ),
    (
        "Night Ferry",
        Style::Electronic,
        "Four on the floor until morning",
        (M::Rings, H::Violet, H::Teal),
        &[Style::Electronic],
    ),
    (
        "Fireside",
        Style::Folk,
        "Guitars, fiddles and voices",
        (M::Peaks, H::Coral, H::Amber),
        &[Style::Folk],
    ),
    (
        "Stone Church",
        Style::Choir,
        "Voices and strings in a high room",
        (M::Bands, H::Jade, H::Blue),
        &[Style::Choir, Style::Chamber],
    ),
    (
        "Loud Weather",
        Style::Band,
        "Guitars and drums, turned up",
        (M::Dots, H::Pink, H::Coral),
        &[Style::Band, Style::Pop],
    ),
];

const PLACES: [&str; 36] = [
    "Harbor",
    "Tide",
    "Shore",
    "Breakwater",
    "Lighthouse",
    "Quay",
    "Ferry",
    "Island",
    "Current",
    "Inlet",
    "Dune",
    "Cove",
    "Headland",
    "Marsh",
    "Reef",
    "Pier",
    "Channel",
    "Lagoon",
    "Fjord",
    "Moor",
    "Valley",
    "Ridge",
    "Meadow",
    "Orchard",
    "River",
    "Bay",
    "Sound",
    "Estuary",
    "Jetty",
    "Beacon",
    "Causeway",
    "Skerry",
    "Mooring",
    "Shingle",
    "Kelp",
    "Salt",
];
const QUALITIES: [&str; 26] = [
    "Low", "High", "Slow", "Quiet", "Northern", "Silver", "Long", "Last", "First", "Open", "Still", "Cold", "Late",
    "Early", "Grey", "Golden", "Hidden", "Distant", "Bright", "Small", "Far", "Rising", "Turning", "Western", "Summer",
    "Winter",
];
const TIMES: [&str; 10] = [
    "Dusk",
    "Dawn",
    "Night",
    "Noon",
    "Morning",
    "Evening",
    "Midnight",
    "First Light",
    "Low Water",
    "High Water",
];
const WORDS_ALONE: [&str; 19] = [
    "Undertow",
    "Passage",
    "Driftwood",
    "Slack Water",
    "Homeward",
    "Afterglow",
    "Crosswind",
    "Landfall",
    "Wayfinder",
    "Ebb",
    "Swell",
    "Squall",
    "Mainland",
    "Halyard",
    "Spindrift",
    "Stillwater",
    "Seaward",
    "Windward",
    "Leeward",
];

/// An id from a name: lower case, dashes for its spaces.
fn id_of(name: &str) -> SharedString {
    name.to_lowercase().replace(' ', "-").into()
}

fn pick<'a>(list: &[&'a str], random: &mut Seeded) -> &'a str {
    list[(random.next_f64() * list.len() as f64) as usize]
}

/// A song's title, drawn from `random` in one of a few shapes, no word in it twice.
pub fn title_from(random: &mut Seeded) -> String {
    loop {
        let title = shape_of(random);
        let lower = title.to_lowercase();
        let words: Vec<&str> = lower.split(' ').collect();
        let mut unique = words.clone();
        unique.sort_unstable();
        unique.dedup();
        if unique.len() == words.len() {
            return title;
        }
    }
}

fn shape_of(random: &mut Seeded) -> String {
    let shape = (random.next_f64() * 7.0) as u32;
    match shape {
        0 => {
            let quality = pick(&QUALITIES, random);
            format!("{quality} {}", pick(&PLACES, random))
        }
        1 => {
            let quality = pick(&QUALITIES, random);
            format!("The {quality} {}", pick(&PLACES, random))
        }
        2 => {
            let place = pick(&PLACES, random);
            format!("{place} at {}", pick(&TIMES, random))
        }
        3 => {
            let place = pick(&PLACES, random);
            format!("{place} and {}", pick(&PLACES, random))
        }
        4 => pick(&WORDS_ALONE, random).to_owned(),
        5 => format!("Over the {}", pick(&PLACES, random)),
        _ => {
            let quality = pick(&QUALITIES, random);
            format!("{quality} {}", pick(&TIMES, random))
        }
    }
}

const PEOPLE: [&str; 4] = ["Ada", "Grace", "Linus", "Margaret"];

fn songs_on(album: &Album, artist: &Artist) -> Vec<Song> {
    let mut random = Seeded::new(seed_hash(&format!("album:{}", album.id)));
    let per_disc = match album.discs > 1 {
        true => 6 + (random.next_f64() * 2.0) as u32,
        false => 7 + (random.next_f64() * 4.0) as u32,
    };
    let lyric = match artist.style {
        Style::Ambient | Style::Electronic => 0.25,
        Style::Chamber => 0.2,
        _ => 0.85,
    };
    let mut songs: Vec<Song> = Vec::new();
    for disc in 1..=album.discs {
        for number in 1..=per_disc {
            let mut title = title_from(&mut random);
            while title == *album.title || songs.iter().any(|song| song.title == title) {
                title = title_from(&mut random);
            }
            let seed = seed_hash(&format!("song:{}:{disc}:{number}", album.id));
            let with = if random.next_f64() < 0.15 {
                let mut others = PEOPLE.into_iter().filter(|person| artist.name != *person);
                others.nth((random.next_f64() * 3.0) as usize)
            } else {
                None
            };
            let words = if random.next_f64() >= lyric {
                Words::None
            } else if random.next_f64() < 0.8 {
                Words::Synced
            } else {
                Words::Plain
            };
            songs.push(Song {
                id: format!("{}-{disc}-{number}", album.id).into(),
                title: title.into(),
                album: album.id.clone(),
                artist: artist.id.clone(),
                with,
                disc,
                number,
                duration: length_of(seed, artist.style),
                seed,
                style: artist.style,
                words,
            });
        }
    }
    songs
}

struct Library {
    artists: Vec<Artist>,
    albums: Vec<Album>,
    songs: Vec<Song>,
    stations: Vec<Station>,
    song_by_id: HashMap<SharedString, usize>,
}

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    let artists: Vec<Artist> = ARTISTS
        .into_iter()
        .map(|(name, style, about)| Artist {
            id: id_of(name),
            name: name.into(),
            style,
            about,
            cover: cover_for(&format!("artist:{name}")),
        })
        .collect();
    let albums: Vec<Album> = ALBUMS
        .into_iter()
        .map(|(title, artist, year, look, discs)| Album {
            id: id_of(title),
            title: title.into(),
            artist: id_of(artist),
            year,
            cover: cover(look),
            discs,
        })
        .collect();
    let on = |album: &Album| {
        let artist = artists.iter().find(|artist| artist.id == album.artist);
        artist.map_or(Vec::new(), |artist| songs_on(album, artist))
    };
    let songs: Vec<Song> = albums.iter().flat_map(on).collect();
    let stations = STATIONS
        .into_iter()
        .map(|(name, style, about, look, styles)| Station {
            id: id_of(name),
            name: name.into(),
            style,
            about: about.into(),
            cover: cover(look),
            artists: artists
                .iter()
                .filter(|artist| styles.contains(&artist.style))
                .map(|artist| artist.id.clone())
                .collect(),
        })
        .collect();
    let song_by_id = songs
        .iter()
        .enumerate()
        .map(|(at, song)| (song.id.clone(), at))
        .collect();
    Library {
        artists,
        albums,
        songs,
        stations,
        song_by_id,
    }
});

pub fn artists() -> &'static [Artist] {
    &LIBRARY.artists
}

pub fn albums() -> &'static [Album] {
    &LIBRARY.albums
}

/// Every song in the library, album by album.
pub fn songs() -> &'static [Song] {
    &LIBRARY.songs
}

/// The stations every listener has.
pub fn stations() -> &'static [Station] {
    &LIBRARY.stations
}

pub fn artist_by_id(id: &str) -> Option<&'static Artist> {
    artists().iter().find(|artist| artist.id == *id)
}

pub fn album_by_id(id: &str) -> Option<&'static Album> {
    albums().iter().find(|album| album.id == *id)
}

/// A song in the library, not a station's.
pub fn library_song(id: &str) -> Option<&'static Song> {
    LIBRARY.song_by_id.get(id).map(|at| &LIBRARY.songs[*at])
}

/// What a station is started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StationKind {
    Artist,
    Album,
    Song,
}

impl StationKind {
    fn key(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Song => "song",
        }
    }
}

/// The station `id` started from an artist, an album or a song: new songs in its style, credited to
/// its artist and the others of its kind.
pub fn station_from(id: SharedString, kind: StationKind, of: &str) -> Option<Station> {
    let (name, artist) = match kind {
        StationKind::Artist => artist_by_id(of).map(|artist| (&artist.name, &artist.id)),
        StationKind::Album => album_by_id(of).map(|album| (&album.title, &album.artist)),
        StationKind::Song => library_song(of).map(|song| (&song.title, &song.artist)),
    }?;
    let artist = artist_by_id(artist)?;
    let others = artists()
        .iter()
        .filter(|other| other.style == artist.style && other.id != artist.id);
    let style = artist.style.name().to_lowercase();
    Some(Station {
        id,
        name: format!("{name} radio").into(),
        style: artist.style,
        about: format!("New {style} songs in the spirit of {name}").into(),
        cover: cover_for(&format!("station:{}:{of}", kind.key())),
        artists: [artist].into_iter().chain(others).map(|one| one.id.clone()).collect(),
    })
}

/// The song a station plays as its `index`th, the same each time it is asked for.
pub fn radio_song(station: &Station, index: u64) -> Song {
    let seed = seed_hash(&format!("radio:{}:{index}", station.id));
    let mut random = Seeded::new(seed);
    let artist = &station.artists[(random.next_f64() * station.artists.len() as f64) as usize];
    let title = title_from(&mut random).into();
    let sung = !matches!(station.style, Style::Ambient | Style::Electronic) && random.next_f64() < 0.6;
    Song {
        id: format!("radio:{}:{index}", station.id).into(),
        title,
        album: format!("radio:{}", station.id).into(),
        artist: artist.clone(),
        with: None,
        disc: 1,
        number: index as u32 + 1,
        duration: length_of(seed, station.style),
        seed,
        style: station.style,
        words: if sung { Words::Synced } else { Words::None },
    }
}

/// A station by its id: one every listener has, or one of those they `made`.
pub fn station_of(id: &str, made: &[MadeStation]) -> Option<Station> {
    let own = || made.iter().find(|station| station.id == *id)?.station();
    let given = stations().iter().find(|station| station.id == *id);
    given.cloned().or_else(own)
}

/// A song by its id: one in the library, or a station's, made again from its count.
pub fn song_of(id: &str, made: &[MadeStation]) -> Option<Song> {
    if let Some(found) = library_song(id) {
        return Some(found.clone());
    }
    let (station, count) = id.strip_prefix("radio:")?.rsplit_once(':')?;
    let station = station_of(station, made)?;
    Some(radio_song(&station, count.parse().ok()?))
}

/// The album a song is on, or a station's songs dressed as one.
pub fn album_of(song: &Song, made: &[MadeStation]) -> Album {
    if let Some(album) = album_by_id(&song.album) {
        return album.clone();
    }
    let station = station_of(song.album.trim_start_matches("radio:"), made);
    let (title, cover) = match station {
        Some(station) => (station.name, station.cover),
        None => ("Radio".into(), cover_for(&song.album)),
    };
    Album {
        id: song.album.clone(),
        title,
        artist: song.artist.clone(),
        year: 2026,
        cover,
        discs: 1,
    }
}

pub fn artist_name(id: &str) -> SharedString {
    artist_by_id(id).map_or_else(|| id.into(), |artist| artist.name.clone())
}

pub fn songs_of_album(id: &str) -> Vec<&'static Song> {
    songs().iter().filter(|song| song.album == *id).collect()
}

/// An artist's albums, the newest first.
pub fn albums_of_artist(id: &str) -> Vec<&'static Album> {
    let mut found: Vec<&Album> = albums().iter().filter(|album| album.artist == *id).collect();
    found.sort_by_key(|album| std::cmp::Reverse(album.year));
    found
}

pub fn songs_of_artist(id: &str) -> Vec<&'static Song> {
    songs().iter().filter(|song| song.artist == *id).collect()
}

/// Whole minutes, for a line under a title: `34 min`.
pub fn minutes(seconds: f64) -> String {
    format!("{} min", round(seconds / 60.0).max(1.0))
}

pub fn length_of_songs<'a>(songs: impl IntoIterator<Item = &'a Song>) -> f64 {
    songs.into_iter().map(|song| song.duration).sum()
}

/// The size a song takes kept on the device: 16-bit samples at the synthesizer's rate.
pub fn bytes_of(song: &Song) -> f64 {
    round(song.duration * f64::from(RATE) * 2.0 + 44.0)
}

/// Bytes written for people: `4.2 MB`.
pub fn format_bytes(bytes: f64) -> String {
    if bytes < 1_000_000.0 {
        return format!("{} kB", round(bytes / 1000.0).max(1.0));
    }
    format!("{} MB", to_fixed(bytes / 1_000_000.0, 1))
}

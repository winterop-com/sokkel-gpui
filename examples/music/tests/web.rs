//! The data layer held against the web's own: `web/data.json` is what the web example's modules give
//! for the inputs in `web/inputs.json`, the zone UTC, the clock and the timers held and
//! `Math.random` a seeded run. Each test builds the same JSON here and asks for it to be equal, the
//! songs' sound to the bit.

use std::path::Path;
use std::sync::LazyLock;

use gpui::SharedString;
use music::catalog::{
    Album, Artist, Song, Station, StationKind, Words, album_by_id, album_of, albums, albums_of_artist, artist_by_id,
    artists, bytes_of, format_bytes, length_of_songs, minutes, radio_song, song_of, songs, songs_of_album,
    songs_of_artist, station_from, station_of, stations, title_from,
};
use music::data::{Entry, FavoriteKind, Left, Library, PER_SONG, Settings, Source};
use music::look::{EFFECTS, LOOKS, RAMPS};
use music::lyrics::lyrics_of;
use music::player::{Player, Start};
use music::search::{find, groups};
use music::synth::{Seeded, Style, WAVEFORM_BINS, bars_of, length_of, render, waveform_of};
use serde_json::{Map, Value, json};
use sokkel_gpui_media::{ArtworkCover, Queue, QueueWhere, lyric_line_at, parse_lyrics};

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The web's answers.
static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

/// A value as the web's JSON writes it: a whole number without its point, and no field for none.
fn plain(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => {
            let float = number.as_f64().unwrap();
            if float.fract() == 0.0 {
                json!(float as i64)
            } else {
                json!(float)
            }
        }
        Value::Array(items) => items.into_iter().map(plain).collect(),
        Value::Object(map) => map.into_iter().map(|(key, value)| (key, plain(value))).collect(),
        other => other,
    }
}

/// The first place two values differ, and what each holds there.
fn first_difference(ours: &Value, theirs: &Value, path: &str) -> Option<String> {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in b {
                let inner = format!("{path}.{key}");
                match a.get(key) {
                    Some(mine) => {
                        if let Some(found) = first_difference(mine, value, &inner) {
                            return Some(found);
                        }
                    }
                    None => return Some(format!("{inner}: ours has none, the web's {value}")),
                }
            }
            let more = a.keys().find(|key| !b.contains_key(*key));
            more.map(|key| format!("{path}.{key}: the web has none"))
        }
        (Value::Array(a), Value::Array(b)) => {
            for (at, (mine, web)) in a.iter().zip(b).enumerate() {
                if let Some(found) = first_difference(mine, web, &format!("{path}[{at}]")) {
                    return Some(found);
                }
            }
            (a.len() != b.len()).then(|| format!("{path}: {} items, the web's {}", a.len(), b.len()))
        }
        _ => (ours != theirs).then(|| format!("{path}: ours {ours}, the web's {theirs}")),
    }
}

fn same(ours: Value, theirs: &Value, what: &str) {
    if let Some(found) = first_difference(&plain(ours), theirs, what) {
        panic!("{found}");
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn index(value: &Value) -> usize {
    value.as_u64().expect("an index") as usize
}

fn seed(value: &Value) -> u32 {
    value.as_u64().expect("a seed") as u32
}

/// What `make` gives for each of the inputs of a name.
fn each(name: &str, make: impl Fn(&Value) -> Value) -> Value {
    list(&INPUTS[name]).iter().map(make).collect()
}

fn style(style: Style) -> String {
    format!("{style:?}").to_lowercase()
}

fn cover(cover: ArtworkCover) -> Value {
    let name = |of: String| of.to_lowercase();
    json!({
        "motif": name(format!("{:?}", cover.motif)),
        "from": name(format!("{:?}", cover.from)),
        "to": name(format!("{:?}", cover.to)),
    })
}

fn artist(one: &Artist) -> Value {
    json!({
        "id": one.id, "name": one.name, "style": style(one.style), "about": one.about, "cover": cover(one.cover),
    })
}

fn album(one: &Album) -> Value {
    json!({
        "id": one.id, "title": one.title, "artist": one.artist, "year": one.year, "cover": cover(one.cover),
        "discs": one.discs,
    })
}

fn song(one: &Song) -> Value {
    let words = match one.words {
        Words::Synced => "synced",
        Words::Plain => "plain",
        Words::None => "none",
    };
    let mut written = json!({
        "id": one.id, "title": one.title, "album": one.album, "artist": one.artist, "disc": one.disc,
        "number": one.number, "duration": one.duration, "seed": one.seed, "style": style(one.style), "words": words,
    });
    if let Some(guest) = one.with {
        written["with"] = json!(guest);
    }
    written
}

fn station(one: &Station) -> Value {
    json!({
        "id": one.id, "name": one.name, "style": style(one.style), "about": one.about, "cover": cover(one.cover),
        "artists": one.artists,
    })
}

/// FNV-1a over 32-bit words, as the web's samples were hashed.
fn hash(samples: &[f32]) -> u32 {
    let mix = |hash: u32, sample: &f32| (hash ^ sample.to_bits()).wrapping_mul(0x0100_0193);
    samples.iter().fold(0x811c_9dc5, mix)
}

#[test]
fn every_song_sounds_as_the_webs() {
    let web = &WEB["sound"];
    let random = each("seeds", |of| {
        let mut next = Seeded::new(seed(of));
        (0..6).map(|_| next.next_f64()).collect()
    });
    same(random, &web["random"], "random");
    let lengths = each("lengthSeeds", |of| {
        let row = |style: &Style| {
            let (bar, bars) = bars_of(seed(of), *style);
            json!({ "bar": bar, "bars": bars, "length": length_of(seed(of), *style) })
        };
        Style::ALL.iter().map(row).collect()
    });
    same(lengths, &web["lengths"], "lengths");
    for (id, theirs) in list(&INPUTS["renders"]).iter().zip(list(&web["renders"])) {
        let song = song_of(text(id), &[]).expect("a song");
        let samples = render(song.seed, song.style);
        let picks = [0, 1000, 22050, 100_000, samples.len() - 1].map(|at| samples[at]);
        let ours = json!({
            "id": id, "length": samples.len(), "hash": hash(&samples), "samples": picks.map(f64::from),
            "waveform": waveform_of(&samples, WAVEFORM_BINS), "coarse": waveform_of(&samples, 7),
        });
        same(ours, theirs, "render");
    }
}

#[test]
fn the_catalog_is_the_webs() {
    let web = &WEB["library"];
    let styles: Map<String, Value> = Style::ALL.iter().map(|one| (style(*one), json!(one.name()))).collect();
    same(styles.into(), &web["styles"], "styles");
    same(artists().iter().map(artist).collect(), &web["artists"], "artists");
    same(albums().iter().map(album).collect(), &web["albums"], "albums");
    same(songs().iter().map(song).collect(), &web["songs"], "songs");
    same(stations().iter().map(station).collect(), &web["stations"], "stations");
    let titles = each("titleSeeds", |of| {
        let mut random = Seeded::new(seed(of));
        json!([title_from(&mut random), title_from(&mut random)])
    });
    same(titles, &web["titles"], "titles");
    let made = each("stationsFrom", |pair| {
        let made = station_from("made".into(), kind(&pair[0]), text(&pair[1]));
        made.map_or(Value::Null, |made| {
            let mut written = station(&made);
            written.as_object_mut().expect("a station").remove("id");
            written
        })
    });
    same(made, &web["stationFrom"], "stationFrom");
    let radio = |station: &Station| -> Value { (0..4).map(|at| song(&radio_song(station, at))).collect() };
    same(stations().iter().map(radio).collect(), &web["radio"], "radio");
    let found = each("songIds", |id| {
        song_of(text(id), &[]).as_ref().map_or(Value::Null, song)
    });
    same(found, &web["songOf"], "songOf");
    let ids = list(&INPUTS["songIds"]).iter().filter_map(|id| song_of(text(id), &[]));
    let on = ids.map(|song| album(&album_of(&song, &[]))).collect();
    same(on, &web["albumOf"], "albumOf");
}

#[test]
fn an_album_and_an_artist_count_as_on_the_web() {
    let web = &WEB["library"];
    let per_artist = |make: fn(&Artist) -> Value| artists().iter().map(make).collect::<Value>();
    let by = per_artist(|artist| {
        albums_of_artist(&artist.id)
            .iter()
            .map(|album| json!(album.id))
            .collect()
    });
    same(by, &web["albumsOfArtist"], "albumsOfArtist");
    let counts = per_artist(|artist| json!(songs_of_artist(&artist.id).len()));
    same(counts, &web["songsOfArtist"], "songsOfArtist");
    let lasts = |album: &Album| length_of_songs(songs_of_album(&album.id));
    let long = albums().iter().map(lasts).collect();
    same(long, &web["lengthOfAlbums"], "lengthOfAlbums");
    let long = albums().iter().map(|album| json!(minutes(lasts(album)))).collect();
    same(long, &web["albumMinutes"], "albumMinutes");
    let long = each("minutes", |seconds| json!(minutes(seconds.as_f64().unwrap())));
    same(long, &web["minutes"], "minutes");
    let sizes = songs()[..12].iter().map(bytes_of).collect();
    same(sizes, &web["bytesOf"], "bytesOf");
    let sizes = each("bytes", |bytes| json!(format_bytes(bytes.as_f64().unwrap())));
    same(sizes, &web["formatBytes"], "formatBytes");
}

#[test]
fn the_words_and_their_times_are_the_webs() {
    let on_air = stations()
        .iter()
        .flat_map(|station| (0..4).map(|at| radio_song(station, at)));
    let sung = songs().iter().step_by(3).cloned().chain(on_air);
    for (song, theirs) in sung.zip(list(&WEB["lyrics"])) {
        let mut ours = json!({ "id": song.id, "text": null });
        if let Some(text) = lyrics_of(&song, &[]) {
            let parsed = parse_lyrics(&text);
            let lines = parsed.lines.iter().map(|line| match line.time {
                Some(time) => json!({ "text": line.text, "time": time }),
                None => json!({ "text": line.text }),
            });
            let at = each("lyricPositions", |position| {
                let line = lyric_line_at(&parsed.lines, position.as_f64().unwrap());
                json!(line.map_or(-1, |line| line as i64))
            });
            ours = json!({
                "id": song.id, "text": text, "at": at,
                "parsed": { "lines": lines.collect::<Value>(), "timed": parsed.timed, "tags": parsed.tags },
            });
        }
        same(ours, theirs, "lyrics");
    }
}

#[test]
fn a_search_finds_what_the_webs_does() {
    for (query, theirs) in list(&INPUTS["queries"]).iter().zip(list(&WEB["search"])) {
        let found = find(text(query));
        let ids = json!({
            "artists": found.artists.iter().map(|one| json!(one.id)).collect::<Value>(),
            "albums": found.albums.iter().map(|one| json!(one.id)).collect::<Value>(),
            "songs": found.songs.iter().map(|one| json!(one.id)).collect::<Value>(),
        });
        same(ids, &theirs["all"], text(query));
        let groups = groups(text(query)).into_iter().map(|group| {
            let result = |one: &sokkel_gpui::SearchResult| {
                json!({ "id": one.id, "title": one.title, "detail": one.detail, "round": group.kind == "artists" })
            };
            json!({
                "kind": group.kind, "title": group.title, "total": group.total,
                "results": group.results.iter().map(result).collect::<Value>(),
            })
        });
        same(groups.collect(), &theirs["groups"], text(query));
    }
}

#[test]
fn the_looks_and_the_settings_are_the_webs() {
    let web = &WEB["looks"];
    fn table<T: serde::Serialize>(each: &[(T, &str)], key: &str) -> Value {
        each.iter()
            .map(|(one, label)| json!({ key: one, "label": label }))
            .collect()
    }
    same(table(&LOOKS, "id"), &web["looks"], "looks");
    same(table(&RAMPS, "value"), &web["ramps"], "ramps");
    same(table(&EFFECTS, "value"), &web["effects"], "effects");
    same(settings(&Settings::default()), &WEB["defaults"]["settings"], "settings");
    same(left(&Left::default()), &WEB["defaults"]["player"], "player");
}

#[test]
fn what_is_kept_reads_back_and_what_is_missing_is_as_it_starts() {
    let library = Library::default();
    let kept: Library = serde_json::from_str(&serde_json::to_string(&library).unwrap()).unwrap();
    assert_eq!(kept, library);
    let old: Settings = serde_json::from_value(json!({ "volume": 0.3 })).unwrap();
    assert_eq!((old.volume, old.resume), (0.3, true));
}

fn kind<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("a kind")
}

fn settings(one: &Settings) -> Value {
    let mut written = json!(one);
    written["id"] = json!("settings");
    written
}

fn source(one: Option<&Source>) -> Value {
    one.map_or(
        Value::Null,
        |one| json!({ "label": one.label, "href": one.path.as_ref().map(|path| format!("/{path}")) }),
    )
}

/// The web's player row without what kind of thing its source is, which only this tells apart by
/// its address.
fn left(one: &Left) -> Value {
    json!({
        "entries": one.queue.items(), "order": one.queue.order(), "at": one.queue.at(), "shuffle": one.queue.shuffle(),
        "repeat": one.queue.repeat(), "position": one.position, "source": source(one.source.as_ref()),
        "radio": one.radio, "id": "now",
    })
}

struct Room {
    library: Library,
    player: Player,
    random: Seeded,
    /// When the downloads next move on.
    due: Option<i64>,
}

impl Room {
    /// Lets the downloads come in until `now`, as the web's interval has them do.
    fn wait(&mut self, now: i64) {
        while let Some(at) = self.due.filter(|at| *at <= now) {
            self.due = (self.library.coming_in() > 0).then(|| at + PER_SONG.as_millis() as i64);
            self.library.download_on(at);
        }
    }

    fn look(&self) -> Map<String, Value> {
        let (library, player) = (&self.library, &self.player);
        let favorite = |row: &music::data::Favorite| json!([row.kind, row.of]);
        let download = |row: &music::data::Download| {
            json!({
                "id": row.album, "state": if row.kept() { "kept" } else { "running" }, "done": row.done,
                "total": row.total, "bytes": row.bytes, "at": row.at,
            })
        };
        let made = |row: &music::data::MadeStation| {
            let mut written = station(&row.station().expect("a station"));
            written["from"] = json!([row.kind, row.of]);
            written
        };
        let song = player.song(library);
        let look = json!({
            "favorites": library.favorites.iter().map(favorite).collect::<Value>(),
            "playlists": library.playlists,
            "downloads": library.downloads.iter().map(download).collect::<Value>(),
            "stations": library.stations.iter().map(made).collect::<Value>(),
            "played": library.history.len(),
            "history": library.history.iter().take(3).map(|row| json!(row)).collect::<Value>(),
            "settings": settings(&library.settings),
            "queue": player.queue,
            "source": source(player.source.as_ref()),
            "radio": player.radio,
            "playing": player.playing,
            "duration": song.as_ref().map_or(0.0, |song| song.duration),
            "position": player.position,
            "song": song.map(|song| song.id),
            "hasNext": player.queue.next().is_some(),
            "upNext": player.queue.up_next().iter().map(|entry| entry.position).collect::<Vec<_>>(),
            "kept": left(&library.left),
        });
        match plain(look) {
            Value::Object(look) => look,
            _ => unreachable!(),
        }
    }

    fn songs_for(&self, step: &Value) -> (Vec<SharedString>, Source) {
        let ids = |songs: Vec<&'static Song>| songs.into_iter().map(|song| song.id.clone()).collect();
        if let Some(id) = step["album"].as_str() {
            let title = &album_by_id(id).expect("an album").title;
            return (ids(songs_of_album(id)), Source::new(title, format!("albums/{id}")));
        }
        if let Some(id) = step["artist"].as_str() {
            let name = &artist_by_id(id).expect("an artist").name;
            return (ids(songs_of_artist(id)), Source::new(name, format!("artists/{id}")));
        }
        let playlist = self.library.playlist(text(&step["playlist"])).expect("a playlist");
        let songs = playlist.entries.iter().map(|entry| entry.song.clone()).collect();
        (songs, Source::new(&playlist.name, playlist.path()))
    }

    fn take(&mut self, step: &Value, now: i64) {
        let texts = |value: &Value| -> Vec<SharedString> { list(value).iter().map(|one| text(one).into()).collect() };
        let (library, player) = (&mut self.library, &mut self.player);
        let random = &mut self.random;
        match text(&step["op"]) {
            "fav" => library.star(
                kind::<FavoriteKind>(&step["kind"]),
                text(&step["ref"]),
                step["on"] == true,
            ),
            "createPlaylist" => drop(library.create_playlist(text(&step["name"]), &texts(&step["songs"]), now)),
            "addToPlaylist" => library.add_to_playlist(text(&step["id"]), &texts(&step["songs"]), now),
            "renamePlaylist" => library.rename_playlist(text(&step["id"]), text(&step["name"]), now),
            "describePlaylist" => library.describe_playlist(text(&step["id"]), text(&step["description"]), now),
            "movePlaylist" => {
                library.move_in_playlist(text(&step["id"]), index(&step["from"]), index(&step["to"]), now)
            }
            "removeFromPlaylist" => {
                let id = text(&step["id"]);
                let key = library.playlist(id).expect("a playlist").entries[index(&step["index"])]
                    .key
                    .clone();
                library.remove_from_playlist(id, &key, now);
            }
            "deletePlaylist" => library.delete_playlist(text(&step["id"])),
            "download" => {
                library.download(text(&step["album"]), now);
                self.due.get_or_insert(now + PER_SONG.as_millis() as i64);
            }
            "removeDownload" => library.remove_download(text(&step["album"])),
            "removeAllDownloads" => library.downloads.clear(),
            "settings" => {
                let mut written = json!(library.settings);
                for (key, value) in step["patch"].as_object().expect("a patch") {
                    written[key] = value.clone();
                }
                library.settings = serde_json::from_value(written).expect("settings");
            }
            "clearHistory" => library.history.clear(),
            "startRadio" => {
                let made = library.start_station(kind::<StationKind>(&step["kind"]), text(&step["ref"]), now);
                if let Some(station) = made {
                    player.play_station(library, &station, now);
                }
            }
            "playSongs" => {
                let (songs, source) = self.songs_for(step);
                let start = match step["shuffle"].as_bool() {
                    Some(true) => Start::Shuffled,
                    Some(false) => Start::InOrder(index(&step["start"])),
                    None => Start::At(index(&step["start"])),
                };
                let random = || self.random.next_f64();
                self.player
                    .play_songs(&mut self.library, &songs, source, start, now, random);
            }
            "playStation" => {
                let station = station_of(text(&step["id"]), &library.stations).expect("a station");
                player.play_station(library, &station, now);
            }
            "next" => player.next(library, now),
            "previous" => player.previous(library, now),
            "seek" => player.seek(library, step["to"].as_f64().unwrap(), now),
            "seekBy" => player.seek_by(library, step["by"].as_f64().unwrap(), now),
            "toggle" => player.set_playing(library, !player.playing, now),
            "shuffle" => player.shuffle(library, step["on"] == true, now, || random.next_f64()),
            "repeat" => player.repeat(library, kind(&step["mode"]), now),
            "enqueue" => {
                let place = if step["where"] == "next" {
                    QueueWhere::Next
                } else {
                    QueueWhere::End
                };
                player.enqueue(library, &texts(&step["songs"]), place, now);
            }
            "dequeue" => {
                let places: Vec<usize> = list(&step["positions"]).iter().map(index).collect();
                player.dequeue(library, &places, now);
            }
            "move" => player.move_in_queue(library, index(&step["from"]), index(&step["to"]), now),
            "clearUpNext" => player.clear_up_next(library, now),
            "playIndex" => {
                let place = player.queue.order().iter().position(|at| *at == index(&step["index"]));
                player.play_at(library, place.expect("a place"), now);
            }
            "playPosition" => player.play_at(library, index(&step["at"]), now),
            "ended" => player.ended(library, now),
            "restore" => {
                let row = &step["row"];
                let entries: Vec<Entry> = kind(&row["entries"]);
                let mut queue = row.clone();
                queue["items"] = json!(entries);
                let queue: Queue<Entry> = kind(&queue);
                // what is kept is not written by a start
                let kept = library.left.clone();
                library.left = Left {
                    queue,
                    position: row["position"].as_f64().unwrap(),
                    source: row["source"]["label"].as_str().map(|label| Source {
                        label: label.to_owned().into(),
                        path: None,
                    }),
                    radio: kind(&row["radio"]),
                };
                *player = Player::new(library, step["resume"] == true);
                library.left = kept;
            }
            other => panic!("no op {other}"),
        }
    }
}

#[test]
fn a_session_goes_as_the_webs_step_by_step() {
    let start = INPUTS["now"].as_i64().unwrap();
    let library = Library::default();
    let mut room = Room {
        player: Player::new(&library, true),
        library,
        random: Seeded::new(seed(&INPUTS["random"])),
        due: None,
    };
    let mut before = room.look();
    let check = |room: &Room, before: &Map<String, Value>, theirs: &Value, what: String| {
        let ours = room.look();
        for (key, value) in &ours {
            // the web's look holds only what changed since the step before
            let web = theirs.get(key).unwrap_or(before.get(key).expect("every look has it"));
            if let Some(found) = first_difference(value, web, &format!("{what}.{key}")) {
                panic!("{found}");
            }
        }
        ours
    };
    let web = list(&WEB["steps"]);
    check(&room, &before, &web[0], "the start".to_owned());
    for (at, step) in list(&INPUTS["steps"]).iter().enumerate() {
        let now = start + step["at"].as_i64().unwrap();
        room.wait(now);
        room.take(step, now);
        room.wait(now + 900);
        before = check(
            &room,
            &before,
            &web[at + 1],
            format!("steps[{}] ({})", at + 1, step["op"]),
        );
    }
}

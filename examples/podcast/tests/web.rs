//! The data layer held against the web's own: `web/data.json` is what the web example's modules give
//! for the inputs in `web/inputs.json`, the zone UTC, the clock and the timers held and
//! `Math.random` a seeded run. Each test builds the same JSON here and asks for it to be equal, the
//! voices' sound to the bit.

use std::fmt::Debug;
use std::path::Path;
use std::sync::LazyLock;

use gpui::SharedString;
use podcast::backend::{Listen, Prefs, day, size_of};
use podcast::catalog::{Category, Host, SHOWS, episodes};
use podcast::discover::{find, matches};
use podcast::parts::{ago, megabytes, spoken};
use podcast::script::{Seeded, Syllable, length_of, script_of, spoken_script, voice_of};
use podcast::state::{Podcasts, Told, Where};
use podcast::stats::{Bar, Stats};
use podcast::voice::{LEVELS, levels_of, render};
use podcast::{Podcast, RATES};
use serde_json::{Map, Value, json};
use sokkel_gpui::Zone;
use sokkel_gpui_media::{
    MediaChapter, SleepTimer, TranscriptLine, chapter_index, chapter_span, chapter_starts, next_chapter_start,
    previous_chapter_start, transcript_line_at,
};
use tidevann_shared::Demo as _;

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The web's answers.
static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

/// A value as the web's JSON writes it: a whole number without its point.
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

fn float(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn whole(value: &Value) -> i64 {
    value.as_i64().expect("a whole number")
}

/// What `make` gives for each of the inputs of a name.
fn each(name: &str, make: impl Fn(&Value) -> Value) -> Value {
    list(&INPUTS[name]).iter().map(make).collect()
}

/// The demo as it starts, at the web's held moment in its zone.
fn fresh() -> Podcasts {
    Podcasts::new(whole(&INPUTS["now"]), Zone::utc())
}

/// A name as the web writes it, which has these in lower case.
fn low(name: impl Debug) -> String {
    format!("{name:?}").to_lowercase()
}

fn host(name: &Value) -> Host {
    Host::ALL
        .into_iter()
        .find(|host| host.name() == text(name))
        .expect("a host")
}

/// FNV-1a over words of 32 bits, as the web's answers are hashed.
fn hashed(words: impl IntoIterator<Item = u32>) -> u32 {
    words
        .into_iter()
        .fold(0x811c_9dc5, |hash, word| (hash ^ word).wrapping_mul(0x0100_0193))
}

#[test]
fn the_catalog_is_the_webs() {
    let web = &WEB["library"];
    same(json!(Host::ALL.map(Host::name)), &web["hosts"], "hosts");
    let categories = Category::ALL.map(|one| json!({ "id": one.id(), "label": one.label() }));
    same(json!(categories), &web["categories"], "categories");
    for (at, show) in SHOWS.iter().enumerate() {
        let cover = show.cover;
        let ours = json!({
            "id": show.id,
            "title": show.title,
            "hosts": show.host_names(),
            "category": show.category.id(),
            "blurb": show.blurb,
            "about": show.about,
            "cover": { "motif": low(cover.motif), "from": low(cover.from), "to": low(cover.to) },
            "jingle": show.jingle,
            "talk": low(show.talk),
        });
        same(ours, &web["shows"][at], show.id);
    }
    assert_eq!(list(&web["shows"]).len(), SHOWS.len());
    let made: Vec<Value> = episodes()
        .iter()
        .map(|episode| {
            let mut made = json!({
                "id": &*episode.id,
                "show": episode.show,
                "number": episode.number,
                "title": episode.title,
                "summary": episode.summary,
                "place": episode.place,
                "chapters": episode.chapters,
            });
            if let Some(age) = episode.age {
                made["age"] = json!(age);
            }
            made
        })
        .collect();
    same(json!(made), &web["episodes"], "episodes");
    let of = |show: &podcast::catalog::Show| -> Value { show.episodes().iter().map(|one| json!(&*one.id)).collect() };
    same(SHOWS.iter().map(of).collect(), &web["episodesOf"], "episodesOf");
    let hosts = SHOWS.iter().map(|show| json!(show.hosts_said()));
    same(hosts.collect(), &web["hostsOf"], "hostsOf");
    same(json!(Podcast::THEMES), &web["themes"], "themes");
    same(json!(RATES), &web["rates"], "rates");
}

#[test]
fn the_seeds_are_the_webs() {
    let web = &WEB["seeds"];
    let now = whole(&INPUTS["now"]);
    same(prefs(&Prefs::default()), &web["prefs"], "prefs");
    let days = each("dayOffsets", |offset| json!(day(whole(offset), now, &Zone::utc())));
    same(days, &web["days"], "days");
    let from = each("dayFroms", |pair| {
        json!(day(whole(&pair[0]), whole(&pair[1]), &Zone::utc()))
    });
    same(from, &web["daysFrom"], "daysFrom");
    let ids = episodes().iter().map(|episode| &*episode.id).chain(["nowhere-1"]);
    same(ids.map(|id| json!(size_of(id))).collect(), &web["sizes"], "sizes");
}

#[test]
fn the_words_are_the_webs() {
    let web = &WEB["words"];
    let podcasts = fresh();
    let agos = each("ago", |since| json!(ago(podcasts.now - whole(since), &podcasts)));
    same(agos, &web["ago"], "ago");
    same(
        each("spoken", |one| json!(spoken(float(one)))),
        &web["spoken"],
        "spoken",
    );
    let sizes = each("megabytes", |one| json!(megabytes(float(one))));
    same(sizes, &web["megabytes"], "megabytes");
}

fn chapters(chapters: &[MediaChapter]) -> Value {
    let chapter = |one: &MediaChapter| json!({ "title": &*one.title, "start": one.start });
    chapters.iter().map(chapter).collect()
}

fn lines(lines: &[TranscriptLine]) -> Value {
    let line =
        |one: &TranscriptLine| json!({ "start": one.start, "speaker": one.speaker.as_deref(), "text": &*one.text });
    lines.iter().map(line).collect()
}

fn syllables(syllables: &[Syllable]) -> Value {
    let syllable = |one: &Syllable| {
        json!({
            "at": one.at,
            "length": one.length,
            "vowel": low(one.vowel),
            "onset": low(one.onset),
            "pitch": one.pitch,
            "pitchEnd": one.pitch_end,
            "gain": one.gain,
            "last": one.last,
            "voice": one.voice.name(),
        })
    };
    syllables.iter().map(syllable).collect()
}

/// Every syllable of an episode in a few numbers.
fn digest(syllables: &[Syllable]) -> Value {
    let numbers = syllables.iter().flat_map(|one| {
        let numbers = [one.at, one.length, one.pitch, one.pitch_end, one.gain];
        numbers
            .map(f64::to_bits)
            .into_iter()
            .flat_map(|bits| [bits as u32, (bits >> 32) as u32])
    });
    let word = |one: &Syllable| {
        let last = u8::from(one.last);
        format!("{}{} {last}{}", low(one.vowel), low(one.onset), one.voice.name())
    };
    let words: Vec<String> = syllables.iter().map(word).collect();
    json!({
        "count": syllables.len(),
        "numbers": hashed(numbers),
        "words": hashed(words.join(",").bytes().map(u32::from)),
    })
}

#[test]
fn the_scripts_are_the_webs() {
    let web = &WEB["scripts"];
    let random = each("randomSeeds", |seed| {
        let mut random = Seeded::new(text(seed));
        (0..6).map(|_| json!(random.next_f64())).collect()
    });
    same(random, &web["random"], "random");
    for one in Host::ALL {
        let voice = voice_of(one);
        let ours = json!({ "pitch": voice.pitch, "syllable": voice.syllable, "formant": voice.formant });
        same(ours, &web["voices"][one.name()], one.name());
    }
    for (at, episode) in episodes().iter().enumerate() {
        let script = script_of(&episode.id).unwrap();
        let cues = script
            .cues
            .iter()
            .map(|cue| json!({ "at": cue.at, "notes": cue.notes, "step": cue.step }));
        let ours = json!({
            "id": &*episode.id,
            "duration": script.duration,
            "length": length_of(&episode.id),
            "chapters": chapters(&script.chapters),
            "lines": lines(&script.lines),
            "cues": cues.collect::<Value>(),
            "syllables": digest(&script.syllables),
        });
        same(ours, &web["episodes"][at], &episode.id);
    }
    let first = each("fullSyllables", |id| {
        syllables(&script_of(text(id)).unwrap().syllables[..60])
    });
    same(first, &web["syllables"], "syllables");
    let summaries = each("spokenScripts", |case| {
        let script = spoken_script(text(&case[0]), host(&case[1]), text(&case[2]));
        json!({
            "duration": script.duration,
            "lines": lines(&script.lines),
            "syllables": syllables(&script.syllables),
        })
    });
    same(summaries, &web["spoken"], "spoken");
    assert!(script_of("nowhere-1").is_none());
}

#[test]
fn the_sound_is_the_webs() {
    let made = each("renders", |case| {
        let samples = match text(&case[0]) {
            "episode" => render(&script_of(text(&case[1])).unwrap()),
            _ => render(&spoken_script(text(&case[1]), host(&case[2]), text(&case[3]))),
        };
        let picked = [0, 1000, 40_000, 100_000, samples.len() - 1].map(|at| samples.get(at));
        json!({
            "length": samples.len(),
            "hash": hashed(samples.iter().map(|sample| sample.to_bits())),
            "samples": picked.map(|sample| sample.map(|one| f64::from(*one))),
            "levels": levels_of(&samples, LEVELS),
            "coarse": levels_of(&samples, 7),
        })
    });
    same(made, &WEB["renders"], "renders");
}

#[test]
fn the_librarys_chapters_and_lines_are_the_webs() {
    let made = each("chapterCases", |case| {
        let script = script_of(text(&case[0])).unwrap();
        let starts = chapter_starts(&script.chapters);
        let at = |give: &dyn Fn(f64) -> Value| -> Value { list(&case[1]).iter().map(|one| give(float(one))).collect() };
        let spans = (0..starts.len()).map(|nth| {
            let (start, end) = chapter_span(&starts, nth, script.duration);
            json!({ "start": start, "end": end })
        });
        json!({
            "starts": starts,
            // the web has -1 for none
            "index": at(&|to| json!(chapter_index(&starts, to).map_or(-1, |nth| nth as i64))),
            "previous": at(&|to| json!(previous_chapter_start(&starts, to))),
            "next": at(&|to| json!(next_chapter_start(&starts, to))),
            "spans": spans.collect::<Value>(),
            "line": at(&|to| json!(transcript_line_at(&script.lines, to).map_or(-1, |nth| nth as i64))),
        })
    });
    same(made, &WEB["media"], "media");
}

#[test]
fn the_search_is_the_webs() {
    let podcasts = fresh();
    let found = each("queries", |query| {
        let (shows, episodes) = find(text(query), |id| podcasts.is_out(id));
        json!({
            "shows": shows.iter().map(|show| show.id).collect::<Vec<_>>(),
            "episodes": episodes.iter().map(|episode| &*episode.id).collect::<Vec<_>>(),
        })
    });
    same(found, &WEB["found"], "found");
    let matched = each("matches", |case| {
        let texts: Vec<&str> = list(&case[1]).iter().map(text).collect();
        json!(matches(text(&case[0]), &texts))
    });
    same(matched, &WEB["matched"], "matched");
}

fn prefs(prefs: &Prefs) -> Value {
    let mut made = json!(prefs);
    made["id"] = json!("prefs");
    made
}

fn bars(label: &str, bars: &[Bar], chosen: usize) -> Value {
    let most = bars.iter().map(|(.., seconds)| *seconds).max().unwrap_or(0).max(1) as f64;
    let share = |seconds: i64| seconds as f64 / most;
    let items = bars.iter().enumerate().map(|(nth, (id, label, seconds))| {
        json!({ "id": &**id, "label": &**label, "value": share(*seconds), "chosen": nth == chosen })
    });
    let written = bars.iter().map(|(.., seconds)| json!(spoken(share(*seconds) * most)));
    json!({ "label": label, "items": items.collect::<Value>(), "written": written.collect::<Value>() })
}

/// The Stats page, as the web's answers read it from what is drawn.
fn stats(podcasts: &Podcasts) -> Value {
    let stats = Stats::of(&podcasts.listens, podcasts.now, &podcasts.zone);
    if stats.total == 0 {
        return json!({ "tiles": [], "bars": [], "nothing": true });
    }
    let tile = |label: &str, value: Value, note: &str| json!({ "label": label, "value": value, "note": note });
    let episodes = if stats.finished == 1 { "episode" } else { "episodes" };
    json!({
        "tiles": [
            tile("Listened", json!(spoken(stats.total as f64)), "in all"),
            tile("This week", json!(spoken(stats.this_week as f64)), "the last seven days"),
            tile("Finished", json!(stats.finished), episodes),
            tile("Saved by speed", json!(spoken(stats.saved as f64)), "playing faster than 1x"),
        ],
        "bars": [
            bars("Time listened by show", &stats.shows, 0),
            bars("Time listened by day", &stats.days, 6),
        ],
        "nothing": false,
    })
}

fn by_id(rows: Value) -> Value {
    let id = |row: &Value| text(&row["id"]).to_owned();
    list(&rows).iter().map(|row| (id(row), row.clone())).collect()
}

/// Everything the listener's podcasts hold and have told, `answers` being what the calls gave.
fn seen(podcasts: &mut Podcasts, mut answers: Vec<Value>) -> Map<String, Value> {
    let mut toasts = Vec::new();
    for told in std::mem::take(&mut podcasts.told) {
        match told {
            Told::Toast(title, detail) => toasts.push(json!({ "title": title, "description": &*detail })),
            Told::Checked { count, .. } => answers.push(json!(count)),
            // the app says so once it has shut its question
            Told::StatsCleared => {}
        }
    }
    let mut player = json!(podcasts.player);
    player["id"] = json!("player");
    let listen = |row: &Listen| {
        let mut made = json!(row);
        made["id"] = json!(format!("{}:{}", row.day, row.show));
        made
    };
    let sleep = podcasts.sleep();
    let timer = match sleep.timer() {
        None => Value::Null,
        Some(SleepTimer::Minutes(minutes)) => json!(minutes),
        Some(timer) => json!(low(timer)),
    };
    let seen = json!({
        "shows": by_id(json!(podcasts.shows)),
        "episodes": by_id(json!(podcasts.episodes)),
        "player": [player],
        "prefs": [prefs(&podcasts.prefs)],
        "listens": podcasts.listens.iter().map(listen).collect::<Value>(),
        "current": podcasts.current().map(|id| &**id),
        "playing": podcasts.playing,
        "position": podcasts.position(),
        "media": podcasts.sounds(),
        "waveform": podcasts.sounds().then_some(LEVELS),
        "sleep": { "timer": timer, "remaining": sleep.remaining() },
        "stats": stats(podcasts),
        "toasts": toasts,
        "answers": answers,
    });
    match plain(seen) {
        Value::Object(seen) => seen,
        _ => unreachable!("an object"),
    }
}

/// What changed since `last`, shows and episodes by their rows.
fn changed(last: &Map<String, Value>, seen: &Map<String, Value>) -> Value {
    let differs = |(key, value): &(&String, &Value)| last.get(*key) != Some(*value);
    let rows = |(key, value): (&String, &Value)| {
        let value = match (key.as_str(), value, &last[key]) {
            ("shows" | "episodes", Value::Object(now), Value::Object(was)) => now
                .iter()
                .filter(|(id, row)| was.get(*id) != Some(*row))
                .map(|(id, row)| (id.clone(), row.clone()))
                .collect(),
            _ => value.clone(),
        };
        (key.clone(), value)
    };
    seen.iter().filter(differs).map(rows).collect()
}

fn set(prefs: &mut Prefs, patch: &Value) {
    let mut now = json!(prefs);
    for (key, value) in patch.as_object().unwrap() {
        now[key] = value.clone();
    }
    *prefs = serde_json::from_value(now).unwrap();
}

/// Has the podcasts do a step; what the web's call answers, where it answers.
fn does(podcasts: &mut Podcasts, step: &Value) -> Option<Value> {
    let id = || SharedString::from(text(&step["id"]).to_owned());
    let on = |field: &str| step[field].as_bool().unwrap();
    let place = |field: &str| whole(&step[field]) as usize;
    match text(&step["op"]) {
        "play" => podcasts.play(&id(), step["from"].as_f64()),
        "setPlaying" => podcasts.set_playing(on("on")),
        "seek" => podcasts.seek(float(&step["to"])),
        "skip" => podcasts.skip(float(&step["by"])),
        "rate" => podcasts.set_rate(float(&step["rate"])),
        "volume" => podcasts.set_volume(float(&step["volume"])),
        "muted" => podcasts.player.muted = on("muted"),
        "playNext" => return Some(json!(podcasts.play_next())),
        "queueAdd" => {
            let place = if step["where"] == "next" {
                Where::Next
            } else {
                Where::End
            };
            podcasts.queue_add(&id(), place);
        }
        "queueRemove" => podcasts.queue_remove(&id()),
        // the web's list drops a move to a place it does not have, as the library's does
        "queueMove" if whole(&step["from"]) >= 0 && whole(&step["to"]) >= 0 => {
            podcasts.queue_move(place("from"), place("to"));
        }
        "queueMove" => {}
        "queueClear" => podcasts.player.queue.clear(),
        "markPlayed" => podcasts.mark_played(&id(), on("played")),
        "star" => podcasts.star(&id(), on("starred")),
        "archive" => podcasts.archive(&id()),
        "archiveAll" => podcasts.archive_all(),
        "download" => podcasts.download(&id()),
        "removeDownload" => podcasts.remove_download(&id()),
        "removeAllDownloads" => podcasts.remove_all_downloads(),
        "checkForNew" => podcasts.check_for_new(true),
        "subscribe" => podcasts.subscribe(&id()),
        "unsubscribe" => podcasts.unsubscribe(&id()),
        "prefs" => set(&mut podcasts.prefs, &step["patch"]),
        "clearStats" => podcasts.clear_stats(),
        "sleep" => podcasts.set_sleep(match &step["timer"] {
            Value::Number(minutes) => Some(SleepTimer::Minutes(minutes.as_u64().unwrap() as u32)),
            Value::String(kind) if kind == "chapter" => Some(SleepTimer::Chapter),
            Value::String(_) => Some(SleepTimer::End),
            _ => None,
        }),
        "played" => podcasts.played_to(float(&step["to"])),
        "ended" => podcasts.ended(),
        "away" => podcasts.away(),
        other => panic!("no step {other}"),
    }
    None
}

#[test]
fn every_step_of_a_listener_is_the_webs() {
    let mut podcasts = fresh();
    let start = podcasts.now;
    podcasts.advance(start + 900);
    let mut last = seen(&mut podcasts, Vec::new());
    same(Value::Object(last.clone()), &WEB["steps"][0], "the start");
    for (nth, step) in list(&INPUTS["steps"]).iter().enumerate() {
        let at = start + whole(&step["at"]);
        podcasts.advance(at);
        let answer = does(&mut podcasts, step);
        podcasts.advance(at + step["wait"].as_i64().unwrap_or(900));
        let now = seen(&mut podcasts, answer.into_iter().collect());
        let what = format!("step {} ({} at {})", nth + 1, step["op"], step["at"]);
        same(changed(&last, &now), &WEB["steps"][nth + 1], &what);
        last = now;
    }
}

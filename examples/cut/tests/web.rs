//! The editor's sums held against the web's own. `web/data.json` is what the web's modules gave for
//! `web/inputs.json` under bun, the clock held: `model.ts`, `seed.ts`, `media.ts`, `sound.ts`,
//! `render.ts`, `export.ts` and the hooks that hold the history and the playhead. Its `looks`, what
//! the projects are after each thing done to them, are held in `window.rs`.

use cut::export::{file_name, frames_of, told_at};
use cut::history::History;
use cut::media::{SOURCES, source_of};
use cut::model::{
    Clip, ClipIds, Edit, ExportSize, Prefs, Project, default_tracks, length_text, on_frame, parse_time, placed_length,
    timecode,
};
use cut::playback::Playback;
use cut::render::{picture_at, titles_at};
use cut::seed;
use cut::sound::mixdown;
use serde_json::{Map, Value, json};
use sokkel_gpui_media::{ClipChange, TrackChange};
use std::sync::LazyLock;

static WEB: LazyLock<Value> = LazyLock::new(|| read(include_str!("web/data.json")));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read(include_str!("web/inputs.json")));

/// How far two samples of sound may be apart: a sine is not the same to the last bit on every
/// machine.
const NEAR: f64 = 1e-6;

fn read(text: &str) -> Value {
    serde_json::from_str(text).expect("JSON")
}

fn now() -> i64 {
    INPUTS["now"].as_i64().expect("now")
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().expect("a list")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("words")
}

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn numbers(value: &Value) -> Vec<f64> {
    list(value).iter().map(number).collect()
}

fn ids(value: &Value) -> Vec<gpui::SharedString> {
    let ids = value.as_array().into_iter().flatten();
    ids.map(|id| text(id).to_owned().into()).collect()
}

fn to_json(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("JSON")
}

/// Fails at the first place two values differ. A switch the web writes as off is left out here.
fn same(ours: &Value, web: &Value, at: &str) {
    match (ours, web) {
        (Value::Object(a), Value::Object(b)) => {
            let off = |key: &str| ["muted", "locked", "hidden"].contains(&key);
            for (key, web) in b.iter().filter(|(key, web)| !(off(key) && **web == json!(false))) {
                same(a.get(key).unwrap_or(&Value::Null), web, &format!("{at}.{key}"));
            }
            if let Some(more) = a.keys().find(|key| !b.contains_key(*key)) {
                panic!("{at}.{more}: the web has none");
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for (nth, (ours, web)) in a.iter().zip(b).enumerate() {
                same(ours, web, &format!("{at}[{nth}]"));
            }
            assert_eq!(a.len(), b.len(), "how many at {at}");
        }
        (Value::Number(a), Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64(), "{at}"),
        _ => assert_eq!(ours, web, "{at}"),
    }
}

/// Every so many samples, as the web's answer keeps them.
fn near(ours: &[f32], web: &Value, at: &str) {
    let every = INPUTS["stride"].as_u64().expect("stride") as usize;
    let ours: Vec<f64> = ours.iter().step_by(every).map(|one| f64::from(*one)).collect();
    near_all(&ours, web, at);
}

fn near_all(ours: &[f64], web: &Value, at: &str) {
    let web = numbers(web);
    assert_eq!(ours.len(), web.len(), "how many at {at}");
    for (nth, (ours, web)) in ours.iter().zip(web).enumerate() {
        assert!((ours - web).abs() < NEAR, "{at}[{nth}]: ours {ours}, the web's {web}");
    }
}

fn project(id: &Value) -> Project {
    let mut all = seed::projects(now()).into_iter();
    all.find(|project| project.id == text(id)).expect("a project")
}

#[test]
fn the_seed_the_bin_and_the_preferences() {
    same(&to_json(&seed::projects(now())), &WEB["projects"], "projects");
    let sources = SOURCES.map(|source| {
        let (hue, accent, seed) = source.look;
        json!({
            "id": source.id,
            "name": source.name,
            "kind": source.kind.key(),
            "scene": format!("{:?}", source.scene).to_lowercase(),
            "hue": hue,
            "accent": accent,
            "seed": seed,
            "duration": source.duration,
            "place": source.place,
            "color": format!("{:?}", source.color).to_lowercase(),
        })
    });
    same(&json!(sources), &WEB["sources"], "sources");
    same(&to_json(&Prefs::default()), &WEB["prefs"], "prefs");
    let sizes = ExportSize::ALL.map(|size| {
        let (width, height) = size.pixels();
        let of = json!({ "label": size.label(), "width": width, "height": height });
        (size.key().to_owned(), of)
    });
    let sizes: Map<String, Value> = sizes.into_iter().collect();
    same(&Value::Object(sizes), &WEB["exportSizes"], "sizes");
    same(&to_json(&default_tracks()), &WEB["tracks"], "tracks");
}

#[test]
fn times_names_and_what_stands_where() {
    let web = &WEB["words"];
    let projects = seed::projects(now());
    let (times, moments) = (numbers(&INPUTS["times"]), numbers(&INPUTS["moments"]));
    let words = |write: fn(f64) -> String| json!(times.iter().map(|t| write(*t)).collect::<Vec<_>>());
    same(&words(timecode), &web["timecodes"], "timecodes");
    same(&words(length_text), &web["lengths"], "lengths");
    let framed: Vec<f64> = times.iter().map(|t| on_frame(*t)).collect();
    same(&json!(framed), &web["onFrame"], "on a frame");
    let typed: Vec<_> = list(&INPUTS["typed"])
        .iter()
        .map(|typed| parse_time(text(typed)))
        .collect();
    same(&json!(typed), &web["parsed"], "typed");

    for (title, web) in list(&INPUTS["titles"]).iter().zip(list(&web["fileNames"])) {
        let web = text(web).strip_suffix(".webm").expect("a movie of the web's");
        assert_eq!(file_name(text(title)), format!("{web}.mov"), "{title}");
    }

    let clips = projects.iter().flat_map(|project| &project.edit.clips);
    let names: Vec<_> = clips.map(|clip| clip.title().to_string()).collect();
    same(&json!(names), &web["names"], "names");
    let lengths: Vec<_> = projects.iter().map(|project| project.edit.length()).collect();
    same(&json!(lengths), &web["lengthOf"], "lengths of edits");
    same(
        &json!(SOURCES.map(|source| placed_length(&source))),
        &web["placed"],
        "placed",
    );
    let specs = SOURCES.map(|source| {
        let spec = source.spec();
        json!({
            "kind": format!("{:?}", spec.kind).to_lowercase(),
            "hue": spec.hue,
            "accent": spec.accent,
            "seed": spec.seed,
            "title": spec.title,
            "channel": spec.channel,
            "duration": spec.duration,
        })
    });
    same(&json!(specs), &web["specs"], "scenes");

    let name = |clip: Option<&Clip>| clip.map(|clip| clip.id.to_string());
    for (nth, project) in projects.iter().enumerate() {
        let edit = &project.edit;
        let on = edit.tracks.iter().map(|track| {
            let there = moments.iter().map(|t| name(edit.clip_at(&track.id, *t)));
            there.collect::<Vec<_>>()
        });
        same(
            &json!(on.collect::<Vec<_>>()),
            &web["clipAt"][nth],
            "clips under a moment",
        );
        let pictures: Vec<_> = moments.iter().map(|t| name(picture_at(edit, *t))).collect();
        same(&json!(pictures), &web["pictures"][nth], "pictures");
        let titles = moments.iter().map(|t| {
            let titles = titles_at(edit, *t).map(|clip| clip.id.to_string());
            titles.collect::<Vec<_>>()
        });
        same(&json!(titles.collect::<Vec<_>>()), &web["titles"][nth], "titles");
    }
    let free = list(&INPUTS["freeStarts"]).iter().map(|one| {
        let but = one.get(3).map(text);
        projects[0]
            .edit
            .free_start(text(&one[0]), number(&one[1]), number(&one[2]), but)
    });
    same(&json!(free.collect::<Vec<_>>()), &web["freeStart"], "free starts");
}

/// What a step of `edits` makes of an edit: the next one, the id of a clip made, and the key the
/// change goes under. None changes nothing at all.
type Made = Option<(Option<Edit>, Option<gpui::SharedString>, Option<String>)>;

fn make(step: &Value, edit: &Edit, made: &mut ClipIds) -> Made {
    let id = || text(&step["id"]);
    let t = || number(&step["t"]);
    let source = || source_of(text(&step["source"])).expect("a source");
    let whole = |next: Option<Edit>| Some((next, None, None));
    let placed = |placed: Option<(Edit, gpui::SharedString)>| placed.map(|(next, id)| (Some(next), Some(id), None));
    let given = |of: &Value, key: &str| of.get(key).and_then(Value::as_f64);
    let words = |of: &Value, key: &str| {
        of.get(key)
            .map(|words| gpui::SharedString::from(text(words).to_owned()))
    };
    match text(&step["op"]) {
        "patch" => {
            let to = &step["patch"];
            let next = edit.patch(id(), |clip| {
                clip.start = given(to, "start").unwrap_or(clip.start);
                clip.duration = given(to, "duration").unwrap_or(clip.duration);
                clip.in_point = given(to, "inPoint").unwrap_or(clip.in_point);
                clip.volume = given(to, "volume").or(clip.volume);
                clip.name = words(to, "name").or(clip.name.take());
                clip.text = words(to, "text").or(clip.text.take());
            });
            let key = format!("{}:{}", id(), text(&step["field"]));
            Some((Some(next), None, Some(key)))
        }
        "split" => whole(edit.split_all(t(), &ids(&step["only"]), made)),
        "splitClip" => {
            let (next, tail) = edit.split(id(), t(), made).unzip();
            Some((next, tail, Some(format!("split:{}", t()))))
        }
        "delete" => whole(Some(edit.delete(&ids(&step["ids"]), step["ripple"] == json!(true)))),
        "changes" => {
            let changes = list(&step["changes"]).iter().map(|one| ClipChange {
                id: words(one, "id").expect("a clip"),
                start: given(one, "start"),
                duration: given(one, "duration"),
                in_point: given(one, "inPoint"),
                track: words(one, "track"),
            });
            whole(edit.apply(&changes.collect::<Vec<_>>()))
        }
        "addSource" => placed(edit.add_source(source(), t(), made)),
        "dropSource" => placed(edit.drop_source(source(), text(&step["track"]), t(), made)),
        "addTitle" => placed(edit.add_title(t(), text(&step["text"]), number(&step["duration"]), made)),
        "track" => {
            let (what, on) = step["change"]
                .as_object()
                .and_then(|change| change.iter().next())
                .expect("a change");
            let on = *on == json!(true);
            let change = match what.as_str() {
                "muted" => TrackChange::Muted(on),
                "hidden" => TrackChange::Hidden(on),
                _ => TrackChange::Locked(on),
            };
            whole(Some(edit.turn_track(id(), change)))
        }
        _ => None,
    }
}

#[test]
fn every_edit_with_its_undo_and_redo() {
    let mut made = ClipIds::default();
    for (run, web) in list(&INPUTS["edits"]).iter().zip(list(&WEB["edits"])) {
        let mut history = History::new(project(&run["project"]).edit);
        for (nth, (step, web)) in list(&run["steps"]).iter().zip(list(web)).enumerate() {
            made.now = now() + step["at"].as_i64().expect("at");
            let mut id = None;
            match text(&step["op"]) {
                "undo" => history.undo(),
                "redo" => history.redo(),
                _ => {
                    if let Some((next, clip, key)) = make(step, &history.edit().clone(), &mut made) {
                        id = clip;
                        history.apply(next, key, made.now);
                    }
                }
            }
            let after = match text(&step["op"]) {
                "copy" => history.edit().copy(&mut made),
                _ => Edit::clone(history.edit()),
            };
            let ours = json!({
                "edit": to_json(&after),
                "canUndo": history.can_undo(),
                "canRedo": history.can_redo(),
                "made": id.map(|id| id.to_string()),
                "length": history.edit().length(),
            });
            same(&ours, web, &format!("{}, step {nth}", run["project"]));
        }
    }
}

#[test]
fn the_playhead_at_its_rates() {
    for (run, web) in list(&INPUTS["playback"]).iter().zip(list(&WEB["playback"])) {
        let mut edit = Edit::clone(&project(&run["project"]).edit);
        let mut looping = false;
        let mut playback = Playback::new(edit.length(), looping);
        for (nth, (step, web)) in list(&run["steps"]).iter().zip(list(web)).enumerate() {
            let at = number(&step["at"]);
            match text(&step["op"]) {
                "frame" => playback.advance(at),
                "toggle" => playback.toggle(at),
                "pause" => playback.pause(),
                "forward" => playback.forward(at),
                "backward" => playback.backward(at),
                "step" => playback.step(number(&step["frames"])),
                "seek" => playback.seek(number(&step["t"]), at),
                "loop" => looping = step["loop"] == json!(true),
                "delete" => edit = edit.delete(&ids(&step["ids"]), false),
                "mute" => {
                    let muted = TrackChange::Muted(step["muted"] == json!(true));
                    edit = edit.turn_track(text(&step["track"]), muted);
                }
                other => panic!("no step {other}"),
            }
            playback.follow(edit.length(), looping, at);
            let ours = json!({
                "playhead": playback.playhead,
                "rate": playback.rate,
                "playing": playback.playing(),
                "waiting": usize::from(playback.playing()),
            });
            same(&ours, web, &format!("{}, step {nth}", run["project"]));
        }
    }
}

#[test]
fn what_is_heard_of_a_source_and_of_an_edit() {
    for (source, web) in SOURCES.iter().zip(list(&WEB["sound"])) {
        let (left, right) = source.sound();
        assert_eq!(left.len() as f64, number(&web["frames"]), "{}", source.id);
        near(&left, &web["left"], source.id);
        near(&right, &web["right"], source.id);
        if !web["peaks"].is_null() {
            near_all(&source.levels(), &web["peaks"], source.id);
        }
    }
    for (project, web) in seed::projects(now()).iter().zip(list(&WEB["mixes"])) {
        let (left, right) = mixdown(&project.edit);
        assert_eq!(left.len() as f64, number(&web["frames"]), "{}", project.id);
        near(&left, &web["left"], &project.id);
        near(&right, &web["right"], &project.id);
    }
}

#[test]
fn how_an_export_counts_its_frames() {
    for web in list(&WEB["exports"]) {
        let total = frames_of(&project(&web["project"]).edit);
        assert_eq!(total as f64, number(&web["frames"]), "{}", web["project"]);
        let ours: Vec<_> = (0..total).filter_map(|nth| told_at(nth, total)).collect();
        // the web's answer is of a browser that cannot write a movie, where the frames are the whole
        // work, and its last word is that they are done
        let (_, web) = list(&web["calls"]).split_last().expect("calls");
        assert_eq!(ours.len(), web.len());
        for (ours, web) in ours.iter().zip(web) {
            assert_eq!(ours.frames as f64, number(&web[1]));
            assert!((ours.share - number(&web[0]) * 0.9).abs() < NEAR);
        }
    }
}

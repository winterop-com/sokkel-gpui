//! The scene's logic held against the web's own: `web/data.json` is what the web example's modules
//! (`seed.ts`, `model.ts`, `history.ts`, `play.ts`, `lua.ts`, `assistant.ts`, `console.ts`) give
//! under bun for the inputs in `web/inputs.json`, the clock held and the zone UTC. Each test builds
//! the same JSON here and asks for it to be equal.

use std::path::Path;
use std::sync::LazyLock;

use scene_editor::assistant::{Answer, answer, answer_all};
use scene_editor::console::stamp;
use scene_editor::history::{SceneHistory, Snapshot, changed_sources, patch_thing};
use scene_editor::lua::{LuaError, Pose, Run, Work, Xyz, local_number, parse, problem_of, set_local_number};
use scene_editor::model::{
    Ids, PrefabId, Prefs, Script, Thing, copy_of, free_name, round, round_vector, scene_objects, thing_of,
};
use scene_editor::play::{Player, STEP};
use scene_editor::seed::{seed_scenes, seed_scripts};
use serde_json::{Value, json};
use sokkel_gpui::{LogLine, Zone};
use sokkel_gpui_scene::{SceneMesh, SceneShape, ShapeKind};

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

fn web() -> &'static Value {
    &WEB
}

fn inputs() -> &'static Value {
    &INPUTS
}

fn now() -> i64 {
    inputs()["now"].as_i64().expect("now")
}

/// A value as the web's JSON writes it: a whole number without its point, and what is not a
/// finite number as null.
fn norm(value: Value) -> Value {
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() && float.fract() == 0.0 && float.abs() < 9_007_199_254_740_992.0 => {
                json!(float as i64)
            }
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(norm).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, norm(value))).collect()),
        other => other,
    }
}

fn to_json(value: &impl serde::Serialize) -> Value {
    norm(serde_json::to_value(value).expect("JSON"))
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
            a.keys()
                .find(|key| !b.contains_key(*key))
                .map(|key| format!("{path}.{key}: the web has none"))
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

fn same(ours: &Value, theirs: &Value, what: &str) {
    if let Some(found) = first_difference(ours, theirs, what) {
        panic!("{found}");
    }
}

fn f(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn vector(value: &Value) -> [f64; 3] {
    let items = value.as_array().expect("a vector");
    [f(&items[0]), f(&items[1]), f(&items[2])]
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

/// The web's shapes as the canvas takes them.
fn shapes_of(value: &Value) -> Vec<SceneShape> {
    let vector = |value: &Value, missing: [f32; 3]| {
        if value.is_null() {
            missing
        } else {
            vector(value).map(|n| n as f32)
        }
    };
    let shapes = value.as_array().expect("shapes").iter();
    shapes
        .map(|web| {
            let shape = match text(&web["kind"]) {
                "mesh" => {
                    let numbers = |key: &str| web["mesh"][key].as_array().expect("numbers").iter();
                    let positions: Vec<f32> = numbers("positions").map(|n| f(n) as f32).collect();
                    let indices: Vec<u32> = numbers("indices").map(|n| f(n) as u32).collect();
                    SceneShape::mesh(SceneMesh::new(positions, indices))
                }
                kind => {
                    let kinds = [
                        ShapeKind::Box,
                        ShapeKind::Sphere,
                        ShapeKind::Cylinder,
                        ShapeKind::Cone,
                        ShapeKind::Torus,
                    ];
                    SceneShape::new(kinds.into_iter().find(|one| one.name() == kind).expect("a kind"))
                }
            };
            shape
                .position(vector(&web["position"], [0.0; 3]))
                .rotation(vector(&web["rotation"], [0.0; 3]))
                .scale(vector(&web["scale"], [1.0; 3]))
                .color(text(&web["color"]).to_owned())
        })
        .collect()
}

fn things_of(value: &Value) -> Vec<Thing> {
    serde_json::from_value(value.clone()).expect("things")
}

/// The ids made so far, counted on to where the web's count stood at its probe.
fn ids_at(probe: &Value) -> Ids {
    let probe = probe.as_str().expect("a probe id");
    let count: usize = probe.rsplit('-').next().and_then(|n| n.parse().ok()).expect("a count");
    let mut ids = Ids::new(now());
    let mut last = String::new();
    for _ in 0..count {
        last = ids.next("probe");
    }
    assert_eq!(last, probe);
    ids
}

fn seed_things() -> Vec<Thing> {
    seed_scenes().remove(0).things
}

#[test]
fn the_seed_and_the_model() {
    let web = &web()["model"];
    same(&to_json(&seed_scenes()), &web["scenes"], "scenes");
    same(&to_json(&seed_scripts()), &web["scripts"], "scripts");
    same(&to_json(&Prefs::default()), &web["defaultPrefs"], "defaultPrefs");
    for (id, web) in PrefabId::ALL.iter().zip(web["prefabs"].as_array().expect("prefabs")) {
        let prefab = id.prefab();
        assert_eq!(
            (id.id(), prefab.name, prefab.color),
            (text(&web["id"]), text(&web["name"]), text(&web["color"]))
        );
        assert_eq!(
            prefab.shapes(prefab.color),
            shapes_of(&web["shapes"]),
            "{}",
            prefab.name
        );
        assert_eq!(prefab.shapes("#123456"), shapes_of(&web["tinted"]), "{}", prefab.name);
    }

    let mut things = seed_things();
    let mut hidden = things[0].clone();
    hidden.id = "hidden".into();
    hidden.visible = false;
    things.push(hidden);
    let objects: Vec<Value> = scene_objects(&things)
        .iter()
        .map(|object| {
            let thing = things
                .iter()
                .find(|one| one.id == object.id.as_ref())
                .expect("its thing");
            let transform = object.transform();
            assert_eq!(transform.position, thing.position.map(|n| n as f32));
            assert_eq!(transform.rotation, thing.rotation.map(|n| n as f32));
            assert_eq!(transform.scale, thing.scale.map(|n| n as f32));
            norm(json!({
                "id": thing.id,
                "name": object.name.as_ref(),
                "kind": "group",
                "position": thing.position,
                "rotation": thing.rotation,
                "scale": thing.scale,
                "children": object.shape.children.len(),
            }))
        })
        .collect();
    same(&Value::Array(objects), &web["sceneObjects"], "sceneObjects");

    let named = things_of(&inputs()["namedThings"]);
    let names: Vec<Value> = inputs()["names"]
        .as_array()
        .expect("names")
        .iter()
        .map(|name| json!(free_name(name.as_str().expect("a name"), &named)))
        .collect();
    same(&Value::Array(names), &web["freeNames"], "freeNames");
    let rounds: Vec<Value> = inputs()["rounds"]
        .as_array()
        .expect("rounds")
        .iter()
        .map(|n| norm(json!(round(f(n)))))
        .collect();
    same(&Value::Array(rounds), &web["rounds"], "rounds");
    let vectors: Vec<Value> = inputs()["vectors"]
        .as_array()
        .expect("vectors")
        .iter()
        .map(|v| norm(json!(round_vector(vector(v)))))
        .collect();
    same(&Value::Array(vectors), &web["roundVectors"], "roundVectors");
}

#[test]
fn new_objects_and_copies() {
    let web = &web()["made"];
    let mut ids = ids_at(&web["probe"]);
    let named = things_of(&inputs()["namedThings"]);
    let made: Vec<Value> = inputs()["prefabsMade"]
        .as_array()
        .expect("prefabs made")
        .iter()
        .map(|one| {
            let prefab = PrefabId::of(one[0].as_str().expect("a prefab")).expect("a prefab");
            let at = if one[1].is_null() { [0.0; 3] } else { vector(&one[1]) };
            to_json(&thing_of(prefab, &named, at, &mut ids))
        })
        .collect();
    same(&Value::Array(made), &web["thingOf"], "thingOf");
    let copies: Vec<Value> = named
        .iter()
        .map(|thing| to_json(&copy_of(thing, &named, &mut ids)))
        .collect();
    same(&Value::Array(copies), &web["copyOf"], "copyOf");
}

fn error_json(error: &LuaError) -> Value {
    json!({ "message": error.message, "line": error.line })
}

fn pose_of(value: &Value) -> Pose {
    let xyz = |v: &Value| Xyz {
        x: f(&v["x"]),
        y: f(&v["y"]),
        z: f(&v["z"]),
    };
    Pose {
        position: xyz(&value["position"]),
        rotation: xyz(&value["rotation"]),
        scale: xyz(&value["scale"]),
    }
}

fn pose_json(pose: &Pose) -> Value {
    let xyz = |v: &Xyz| json!({ "x": v.x, "y": v.y, "z": v.z });
    norm(json!({
        "position": xyz(&pose.position),
        "rotation": xyz(&pose.rotation),
        "scale": xyz(&pose.scale),
    }))
}

#[test]
fn lua_reads_and_runs_as_the_web() {
    let inputs = inputs();
    let mut cases: Vec<(String, Value, Value)> = seed_scripts()
        .into_iter()
        .map(|script| (script.source, inputs["pose"].clone(), inputs["luaSteps"].clone()))
        .collect();
    for one in inputs["lua"].as_array().expect("lua") {
        cases.push((
            one["source"].as_str().expect("a source").to_owned(),
            if one["pose"].is_null() {
                inputs["pose"].clone()
            } else {
                one["pose"].clone()
            },
            if one["steps"].is_null() {
                inputs["luaSteps"].clone()
            } else {
                one["steps"].clone()
            },
        ));
    }
    let out: Vec<Value> = cases
        .iter()
        .map(|(source, pose, steps)| {
            if let Some(problem) = problem_of(source) {
                return json!({ "problem": error_json(&problem) });
            }
            let mut run = Run::new(parse(source).expect("it reads"), pose_of(pose));
            let start = run
                .start(&mut Work::default())
                .err()
                .map_or(Value::Null, |e| error_json(&e));
            let start_printed = std::mem::take(&mut run.printed);
            let ran: Vec<Value> = steps
                .as_array()
                .expect("steps")
                .iter()
                .map(|step| {
                    run.time = f(&step["time"]);
                    let error = run
                        .update(f(&step["dt"]), &mut Work::default())
                        .err()
                        .map_or(Value::Null, |e| error_json(&e));
                    json!({
                        "error": error,
                        "printed": std::mem::take(&mut run.printed),
                        "pose": pose_json(&run.pose),
                    })
                })
                .collect();
            json!({
                "problem": null,
                "start": start,
                "startPrinted": start_printed,
                "hasUpdate": run.has_update(),
                "steps": ran,
            })
        })
        .collect();
    same(&Value::Array(out), &web()["lua"], "lua");

    let locals: Vec<Value> = inputs["locals"]
        .as_array()
        .expect("locals")
        .iter()
        .map(|one| {
            let (source, name) = (one[0].as_str().expect("a source"), one[1].as_str().expect("a name"));
            let number = local_number(source, name).map_or(Value::Null, |n| {
                // JSON writes NaN as null, as the web's does
                if n.is_finite() { norm(json!(n)) } else { Value::Null }
            });
            json!({ "number": number, "set": set_local_number(source, name, f(&one[2])) })
        })
        .collect();
    same(&Value::Array(locals), &web()["locals"], "locals");
}

#[test]
fn the_console_stamps() {
    let stamps: Vec<Value> = inputs()["stamps"]
        .as_array()
        .expect("stamps")
        .iter()
        .map(|ms| json!(stamp(ms.as_i64().expect("ms"), &Zone::utc())))
        .collect();
    same(&Value::Array(stamps), &web()["stamps"], "stamps");
    same(&norm(json!(STEP)), &web()["step"], "step");
}

fn sources_json(sources: &[(String, String)]) -> Value {
    Value::Array(sources.iter().map(|(id, source)| json!([id, source])).collect())
}

#[test]
fn the_history_of_objects_and_scripts() {
    let runs: Vec<Value> = inputs()["histories"]
        .as_array()
        .expect("histories")
        .iter()
        .map(|sequence| {
            let steps = sequence.as_array().expect("steps");
            let brief = steps.len() > 100;
            let mut history = SceneHistory::new(seed_things());
            let out: Vec<Value> = steps
                .iter()
                .map(|step| {
                    let at = now() + step["at"].as_i64().expect("at");
                    let merge = step["merge"].as_str();
                    let heard = match step["op"].as_str().expect("an op") {
                        "patch" => {
                            let id = step["id"].as_str().expect("an id");
                            let patch = step["patch"].as_object().expect("a patch").clone();
                            let next = patch_thing(history.things(), id, |thing| {
                                let mut value = serde_json::to_value(&*thing).expect("JSON");
                                for (key, field) in &patch {
                                    value[key] = field.clone();
                                }
                                *thing = serde_json::from_value(value).expect("a thing");
                            });
                            history.apply(Some(next), merge, at)
                        }
                        "remove" => {
                            let id = step["id"].as_str().expect("an id");
                            let next = history.things().iter().filter(|one| one.id != id).cloned().collect();
                            history.apply(Some(next), merge, at)
                        }
                        "none" | "same" => history.apply(None, merge, at),
                        "source" => history.apply_source(
                            step["id"].as_str().expect("an id"),
                            step["before"].as_str().expect("before"),
                            step["after"].as_str().expect("after"),
                            merge,
                            at,
                        ),
                        "undo" => history.undo(),
                        "redo" => history.redo(),
                        other => panic!("no op {other}"),
                    };
                    if brief {
                        let rock = history.things().iter().find(|one| one.id == "rock").expect("the rock");
                        return norm(json!({
                            "rock": rock.position,
                            "canUndo": history.can_undo(),
                            "canRedo": history.can_redo(),
                        }));
                    }
                    json!({
                        "things": to_json(&history.things()),
                        "sources": sources_json(history.sources()),
                        "canUndo": history.can_undo(),
                        "canRedo": history.can_redo(),
                        "heard": sources_json(&heard),
                    })
                })
                .collect();
            Value::Array(out)
        })
        .collect();
    same(&Value::Array(runs), &web()["history"], "history");

    let changed: Vec<Value> = inputs()["changed"]
        .as_array()
        .expect("changed")
        .iter()
        .map(|pair| {
            let snapshot = |value: &Value| Snapshot {
                things: Vec::new(),
                sources: value
                    .as_object()
                    .expect("sources")
                    .iter()
                    .map(|(id, source)| (id.clone(), source.as_str().expect("a source").to_owned()))
                    .collect(),
            };
            sources_json(&changed_sources(&snapshot(&pair[0]), &snapshot(&pair[1])))
        })
        .collect();
    same(&Value::Array(changed), &web()["changed"], "changed");
}

fn line_json(line: &LogLine) -> Value {
    json!({
        "at": line.at.as_deref(),
        "level": line.level.map(|level| level.key()),
        "source": line.source.as_deref(),
        "text": line.text.as_ref(),
    })
}

#[test]
fn the_scene_plays_as_the_web() {
    let plays: Vec<Value> = inputs()["plays"]
        .as_array()
        .expect("plays")
        .iter()
        .map(|play| {
            let mut scripts = seed_scripts();
            if !play["scripts"].is_null() {
                let more: Vec<Script> = serde_json::from_value(play["scripts"].clone()).expect("scripts");
                scripts.extend(more);
            }
            let mut things = seed_things();
            if !play["things"].is_null() {
                things.extend(things_of(&play["things"]));
            }
            let scale = f(&play["timeScale"]);
            let steps = play["steps"].as_array().expect("steps");
            let mut player = Player::default();
            let mut at = now();
            let out: Vec<Value> = steps
                .iter()
                .map(|step| {
                    at += 17;
                    let stamp = &stamp(at, &Zone::utc());
                    let lines = match step["op"].as_str().expect("an op") {
                        "play" => player.play(&things, &scripts, stamp),
                        "pause" => {
                            player.pause();
                            Vec::new()
                        }
                        "stop" => player.stop(stamp),
                        "step" => player.step(&things, &scripts, scale, stamp),
                        "frame" => player.frame(f(&step["seconds"]), scale, stamp),
                        other => panic!("no op {other}"),
                    };
                    let posed = match &player.posed {
                        None => Value::Null,
                        Some(posed) if steps.len() > 50 => {
                            to_json(&posed.iter().filter(|one| one.id == "trawler").collect::<Vec<_>>())
                        }
                        Some(posed) => to_json(posed),
                    };
                    norm(json!({
                        "state": player.state.name(),
                        "posed": posed,
                        "time": player.time,
                        "lines": lines.iter().map(line_json).collect::<Vec<_>>(),
                    }))
                })
                .collect();
            Value::Array(out)
        })
        .collect();
    same(&Value::Array(plays), &web()["plays"], "plays");
}

fn answer_json(reply: &Answer) -> Value {
    let select = match &reply.select {
        None => json!("unset"),
        Some(None) => Value::Null,
        Some(Some(id)) => json!(id),
    };
    json!({
        "text": reply.text,
        "things": reply.things.as_ref().map_or(Value::Null, to_json),
        "script": reply.script.as_ref().map_or(Value::Null, to_json),
        "select": select,
    })
}

#[test]
fn the_assistant_answers_as_the_web() {
    let mut ids = ids_at(&web()["probeAssistant"]);
    let things = seed_things();
    let mut scripts = seed_scripts();
    let extra: Vec<Script> = serde_json::from_value(inputs()["extraScripts"].clone()).expect("scripts");
    scripts.extend(extra);
    let answers: Vec<Value> = inputs()["prompts"]
        .as_array()
        .expect("prompts")
        .iter()
        .map(|one| {
            let prompt = one[0].as_str().expect("a prompt");
            let context = one[1].as_str();
            let all = one[2].as_bool().expect("all");
            // the skiff runs a script with nothing to speed up
            let shown: Vec<Thing> = if context == Some("skiff") {
                things
                    .iter()
                    .map(|thing| {
                        let mut thing = thing.clone();
                        if thing.id == "skiff" {
                            thing.script = Some("still.lua".into());
                        }
                        thing
                    })
                    .collect()
            } else {
                things.clone()
            };
            let about = context.and_then(|id| shown.iter().find(|thing| thing.id == id));
            let reply = if all {
                answer_all(prompt, about, &shown, &scripts, &mut ids)
            } else {
                answer(prompt, about, &shown, &scripts, &mut ids)
            };
            answer_json(&reply)
        })
        .collect();
    same(&Value::Array(answers), &web()["answers"], "answers");
}

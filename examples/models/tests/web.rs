//! The data and the engine held against the web's own: `web/data.json` is what the web example's
//! modules give for the inputs in `web/inputs.json`, the zone UTC, the clock and the timers moved by
//! hand and the backend answering at once. Each test builds the same JSON here and asks for it to be
//! equal: every pull, load, log line and word of an answer at the web's own millisecond.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use models::data::catalog::{
    CatalogQuery, QUANTS, catalog, entry_of, files_of, model_id, search_catalog, search_delay,
};
use models::data::disk::{disk_of, path_of, usage_of, valid_root};
use models::data::format::{bytes, clock, context, counted, day, params, remaining, speed, uptime};
use models::data::model::{
    Attachment, Feedback, FileRole, Format, Message, Model, Prefs, Sampling, Source, default_prefs,
};
use models::data::seed::{
    Ids, model_memory, seed_comparisons, seed_conversations, seed_events, seed_loaded, seed_models, seed_runner,
};
use models::engine::generate::{Ask, pieces, plan, title_of, tokens};
use models::engine::{Engine, Notice};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use sokkel_gpui::Zone;

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The web's answers.
static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

fn now() -> i64 {
    INPUTS["now"].as_i64().unwrap()
}

fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

fn list(name: &str) -> &'static [Value] {
    INPUTS[name].as_array().unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// The first place two values differ, and what each holds there. Numbers may differ by a rounding
/// of the last bits, as the two languages' sines do.
fn first_difference(ours: &Value, webs: &Value, path: &str) -> Option<String> {
    match (ours, webs) {
        (Value::Object(a), Value::Object(b)) => {
            let missing = b.keys().find(|key| !a.contains_key(*key));
            let more = a.keys().find(|key| !b.contains_key(*key));
            if let Some(key) = missing.or(more) {
                return Some(format!("{path}: only one has {key}"));
            }
            a.iter()
                .find_map(|(key, one)| first_difference(one, &b[key], &format!("{path}.{key}")))
        }
        (Value::Array(a), Value::Array(b)) => {
            let differs = a
                .iter()
                .zip(b)
                .enumerate()
                .find_map(|(at, (one, other))| first_difference(one, other, &format!("{path}[{at}]")));
            differs.or_else(|| (a.len() != b.len()).then(|| format!("{path}: {} for {}", a.len(), b.len())))
        }
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            ((a - b).abs() > 1e-9 * b.abs()).then(|| format!("{path}: {a} for {b}"))
        }
        _ => (ours != webs).then(|| format!("{path}: {ours} for {webs}")),
    }
}

#[track_caller]
fn same(name: &str, ours: impl Serialize) {
    let ours = serde_json::to_value(ours).unwrap();
    if let Some(differs) = first_difference(&ours, &WEB[name], name) {
        panic!("{differs}");
    }
}

fn without_id(value: impl Serialize) -> Value {
    let mut value = serde_json::to_value(value).unwrap();
    value.as_object_mut().unwrap().remove("id");
    value
}

fn talk_without_ids(value: impl Serialize) -> Value {
    let mut talk = without_id(value);
    for message in talk["messages"].as_array_mut().unwrap() {
        message.as_object_mut().unwrap().remove("id");
    }
    talk
}

#[test]
fn the_catalog() {
    same("catalog", catalog());
    same("quants", QUANTS);
    let role = |role: FileRole| role.key();
    let files: Vec<Vec<String>> = catalog()
        .iter()
        .flat_map(|entry| entry.variants.iter().map(move |variant| (entry, variant)))
        .map(|(entry, variant)| {
            let files = files_of(entry, variant);
            let said = files
                .iter()
                .map(|file| format!("{} {} {}", file.name, file.size, role(file.role)));
            std::iter::once(model_id(&entry.name, &variant.quant))
                .chain(said)
                .collect()
        })
        .collect();
    same("files", files);
    let found: Vec<Value> = list("queries")
        .iter()
        .map(|asked| {
            let query = CatalogQuery {
                text: text(&asked[0]).to_owned(),
                source: Source::from_key(text(&asked[1])),
                format: Format::from_key(text(&asked[2])),
            };
            let ids: Vec<&String> = search_catalog(&query).iter().map(|entry| &entry.id).collect();
            json!({ "ids": ids, "took": search_delay(&query) })
        })
        .collect();
    same("queries", found);
}

#[test]
fn what_the_demo_starts_with() {
    let models = seed_models(now());
    let mut ids = Ids::default();
    same("models", &models);
    same("memory", models.iter().map(model_memory).collect::<Vec<_>>());
    let talks = seed_conversations(&mut ids, &models, now());
    same("conversations", talks.iter().map(talk_without_ids).collect::<Vec<_>>());
    same("comparisons", seed_comparisons(&mut ids, &models, now()));
    same("loaded", seed_loaded(&models, now()));
    same("runner", seed_runner(now()));
    same("events", seed_events(now()));
    same("defaults", default_prefs());
}

#[test]
fn answers_are_planned() {
    let models = seed_models(now());
    let plans: Vec<Value> = list("plans")
        .iter()
        .map(|one| {
            let ask = Ask {
                prompt: text(&one["prompt"]).to_owned(),
                model: models
                    .iter()
                    .find(|model| model.id == text(&one["model"]))
                    .unwrap()
                    .clone(),
                settings: read(&one["settings"]),
                attachments: read(&one["attachments"]),
                history: one["history"].as_f64().unwrap(),
                attempt: one["attempt"].as_i64().unwrap(),
            };
            serde_json::to_value(plan(&ask)).unwrap()
        })
        .collect();
    same("plans", plans);
    let titles: Vec<&str> = list("titles").iter().map(text).collect();
    same("titles", titles.iter().map(|one| title_of(one)).collect::<Vec<_>>());
    same("tokens", titles.iter().map(|one| tokens(one)).collect::<Vec<_>>());
    same("pieces", titles.iter().map(|one| pieces(one)).collect::<Vec<_>>());
}

#[test]
fn sizes_counts_and_times() {
    let numbers = |name| list(name).iter().map(|one| one.as_f64().unwrap_or(f64::INFINITY));
    same("bytes", numbers("bytes").map(bytes).collect::<Vec<_>>());
    same("speeds", numbers("bytes").map(speed).collect::<Vec<_>>());
    same("contexts", numbers("contexts").map(context).collect::<Vec<_>>());
    same("params", numbers("params").map(params).collect::<Vec<_>>());
    same("seconds", numbers("seconds").map(remaining).collect::<Vec<_>>());
    same("uptimes", numbers("uptimes").map(uptime).collect::<Vec<_>>());
    let counts = list("counts").iter();
    let counts = counts.map(|one| counted(one[0].as_f64().unwrap(), text(&one[1])));
    same("counts", counts.collect::<Vec<_>>());
    let moments = || list("moments").iter().map(|one| one.as_i64().unwrap());
    same("days", moments().map(|at| day(at, &Zone::utc())).collect::<Vec<_>>());
    same(
        "clocks",
        moments().map(|at| clock(at, &Zone::utc())).collect::<Vec<_>>(),
    );
    let models = seed_models(now());
    let first = &models[0];
    let roots = list("roots").iter().map(text).map(|root| {
        let path = path_of(root, first.source, &first.publisher, &first.name, &first.quant);
        json!([valid_root(root), disk_of(root), path])
    });
    same("roots", roots.collect::<Vec<_>>());
    same("usage", usage_of("/Volumes/models", &models, &[]));
}

/// The engine led through one of the runs, writing down what the web's script does.
struct Led {
    engine: Engine,
    fresh: String,
    seen: usize,
    last: Map<String, Value>,
    watched: BTreeMap<String, Value>,
    said: Vec<Value>,
    told: Vec<String>,
    snaps: Vec<Value>,
}

impl Led {
    fn new() -> Self {
        let engine = Engine::new(now());
        Self {
            seen: engine.events.rows().len(),
            engine,
            fresh: String::new(),
            last: Map::new(),
            watched: BTreeMap::new(),
            said: Vec::new(),
            told: Vec::new(),
            snaps: Vec::new(),
        }
    }

    fn since(&self) -> i64 {
        self.engine.now() - now()
    }

    fn talk(&self, id: &str) -> String {
        if id == "new" { self.fresh.clone() } else { id.to_owned() }
    }

    /// The id of a conversation's question or answer, by its place among them.
    fn message(&self, talk: &str, at: usize, answers: bool) -> String {
        let messages = &self.engine.conversations.get(talk).unwrap().messages;
        let mut of = messages
            .iter()
            .filter(|one| matches!(one, Message::Assistant(_)) == answers);
        of.nth(at).unwrap().id().to_owned()
    }

    fn model(&self, id: &str) -> Model {
        self.engine.model(id).unwrap().clone()
    }

    /// A key by the places of what it names, as the ids are the engine's own.
    fn named(&self, key: &str) -> String {
        let parts: Vec<&str> = key.split(':').collect();
        let from_last = |at: usize, all: usize| all - 1 - at;
        if parts[0] == "cmp" {
            let all = self.engine.comparisons.rows();
            let at = all.iter().position(|one| one.id == parts[1]).unwrap();
            return format!("cmp:{}:{}", from_last(at, all.len()), parts[2]);
        }
        let all = self.engine.conversations.rows();
        let at = all.iter().position(|one| one.id == parts[1]).unwrap();
        let message = all[at].messages.iter().position(|one| one.id() == parts[2]).unwrap();
        format!("chat:{}:{message}:{}", from_last(at, all.len()), parts[3])
    }

    fn watch(&mut self) {
        let since = self.since();
        let live = self.engine.live().iter();
        let lines: Vec<(String, Value)> = live
            .map(|(key, one)| {
                let key = self.named(key);
                let lengths = [&one.reasoning, &one.text].map(|text| text.encode_utf16().count());
                let line = json!([since, key, one.phase, one.output, lengths[0], lengths[1]]);
                (key, line)
            })
            .collect();
        for (key, line) in &lines {
            let before = self.watched.get(key);
            if before.is_none_or(|before| before.as_array().unwrap()[2..] != line.as_array().unwrap()[2..]) {
                self.watched.insert(key.clone(), line.clone());
                self.said.push(line.clone());
            }
        }
        let gone: Vec<String> = self.watched.keys().cloned().collect();
        for key in gone.into_iter().filter(|key| lines.iter().all(|(one, _)| one != key)) {
            self.watched.remove(&key);
            self.said.push(json!([since, key, "gone"]));
        }
    }

    fn snap(&mut self) {
        let engine = &self.engine;
        let events = engine.events.rows();
        let fresh = &events[..events.len() - self.seen];
        let events = fresh.iter().map(|one| {
            let level = serde_json::to_value(one.level).unwrap();
            format!(
                "{} {} {} {}",
                one.time - now(),
                text(&level),
                one.source.key(),
                one.text
            )
        });
        let mut snap = Map::from_iter([("events".to_owned(), events.collect())]);
        self.seen = engine.events.rows().len();
        let live = engine.live().iter().map(|(key, one)| (self.named(key), json!(one)));
        let models = engine
            .models
            .rows()
            .iter()
            .map(|one| json!([one.id, one.used, one.added]));
        let parts = [
            ("now", json!(self.since())),
            ("runner", json!(engine.runner)),
            ("loaded", json!(engine.loaded.rows())),
            ("downloads", engine.downloads.rows().iter().map(without_id).collect()),
            ("live", Value::Object(live.collect())),
            (
                "talks",
                engine.conversations.rows().iter().map(talk_without_ids).collect(),
            ),
            (
                "comparisons",
                engine.comparisons.rows().iter().map(without_id).collect(),
            ),
            ("models", models.collect()),
            ("prefs", json!(engine.prefs)),
        ];
        for (name, value) in parts {
            if self.last.get(name) != Some(&value) {
                snap.insert(name.to_owned(), value.clone());
                self.last.insert(name.to_owned(), value);
            }
        }
        self.snaps.push(Value::Object(snap));
    }

    fn step(&mut self, step: &Value) {
        let (a, b, c) = (&step[1], &step[2], &step[3]);
        let words = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let place = |value: &Value| value.as_u64().unwrap_or_default() as usize;
        let talk = self.talk(&words(a));
        let pull = |led: &Self| led.engine.downloads.rows()[place(a)].id.clone();
        let compared = |led: &Self| led.engine.comparisons.rows()[place(a)].id.clone();
        match text(&step[0]) {
            "wait" => self.engine.advance(self.engine.now() + a.as_i64().unwrap()),
            "watch" => {
                let until = self.engine.now() + a.as_i64().unwrap();
                while self.engine.now() < until {
                    self.watch();
                    self.engine.advance(until.min(self.engine.now() + 5));
                }
            }
            "send" => self.engine.send(&talk, text(b), read::<Vec<Attachment>>(c)),
            "start" => self.fresh = self.engine.start_conversation(&self.model(text(a))),
            "stop" => self.engine.stop_conversation(&talk),
            "regenerate" => self.engine.regenerate(&talk, &self.message(&talk, place(b) - 1, true)),
            "version" => {
                let message = self.message(&talk, place(b) - 1, true);
                self.engine.show_version(&talk, &message, place(c));
            }
            "feedback" => {
                let message = self.message(&talk, place(b) - 1, true);
                self.engine.give_feedback(&talk, &message, read::<Option<Feedback>>(c));
            }
            "react" => {
                let message = self.message(&talk, place(b), false);
                self.engine.react(&talk, &message, text(c), text(&step[4]));
            }
            "settings" => {
                let settings = &self.engine.conversations.get(&talk).unwrap().settings;
                let settings: Sampling = merged(settings, b);
                self.engine
                    .conversations
                    .update(&talk, |one| one.settings = settings)
                    .unwrap();
            }
            "prefs" => self.engine.prefs = merged::<Prefs>(&self.engine.prefs, a),
            "delete" => {
                let gone: Vec<Model> = read::<Vec<String>>(a).iter().map(|id| self.model(id)).collect();
                self.engine.delete_models(&gone);
            }
            "compare" => {
                let models: Vec<String> = read(b);
                let (temperature, most) = (c.as_f64().unwrap(), step[4].as_f64().unwrap());
                self.engine.compare(text(a), &models, temperature, most);
            }
            "stopColumn" => self.engine.stop_column(&compared(self), place(b)),
            "stopComparison" => self.engine.stop_comparison(&compared(self)),
            "rerun" => self.engine.rerun_column(&compared(self), place(b)),
            "pull" => {
                let entry = entry_of(text(a)).unwrap();
                let variant = entry.variants.iter().find(|one| one.quant == text(b)).unwrap();
                self.told.extend(self.engine.pull(entry, variant).err());
            }
            "pullAll" => {
                for entry in catalog() {
                    for variant in &entry.variants {
                        self.told.extend(self.engine.pull(entry, variant).err());
                    }
                }
            }
            "pause" => self.engine.pause_pull(&pull(self)),
            "resume" => self.engine.resume_pull(&pull(self)),
            "cancel" => self.engine.cancel_pull(&pull(self)),
            "retry" => self.engine.retry_pull(&pull(self)),
            "clear" => self.engine.clear_ended(),
            "load" => self.engine.load(&self.model(text(a))),
            "unload" => self.engine.unload(text(a), ""),
            "startRunner" => self.engine.start_runner(),
            "stopRunner" => self.engine.stop_runner(),
            "probe" => self.engine.probe(),
            "snap" => self.snap(),
            other => unreachable!("no step {other}"),
        }
        for notice in self.engine.take_notices() {
            self.told.push(match notice {
                Notice::Pulled(one) => format!("pulled {} {}", one.name, one.quant),
                Notice::NotLoaded { problem, .. } => problem,
            });
        }
        if text(&step[0]) != "wait" {
            self.watch();
        }
    }
}

/// A value with some of its fields as `change` has them.
fn merged<T: Serialize + DeserializeOwned>(value: &T, change: &Value) -> T {
    let mut value = serde_json::to_value(value).unwrap();
    for (key, one) in change.as_object().unwrap() {
        value[key] = one.clone();
    }
    read(&value)
}

fn run(at: usize) {
    let run = &INPUTS["runs"][at];
    let mut led = Led::new();
    for step in run["steps"].as_array().unwrap() {
        led.step(step);
    }
    let ours = json!({ "snaps": led.snaps, "watched": led.said, "told": led.told });
    if let Some(differs) = first_difference(&ours, &WEB["runs"][at], text(&run["name"])) {
        panic!("{differs}");
    }
}

#[test]
fn a_chat_answered_asked_again_and_stopped() {
    run(0);
}

#[test]
fn a_new_chat_loads_its_model() {
    run(1);
}

#[test]
fn a_model_that_is_gone() {
    run(2);
}

#[test]
fn models_compared() {
    run(3);
}

#[test]
fn pulls_queued_paused_and_landed() {
    run(4);
}

#[test]
fn a_disk_too_full() {
    run(5);
}

#[test]
fn the_runner_stopped_started_and_idle() {
    run(6);
}

#[test]
fn an_answer_cut_off_by_the_runner() {
    run(7);
}

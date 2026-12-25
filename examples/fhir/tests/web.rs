//! The data layer held against the web's own: `web/data.json` is what the web app's modules give
//! for the inputs in `web/inputs.json`, run under bun with the zone UTC and the clock held. Each
//! test builds the same JSON here and asks for it to be equal; a long answer is held by its length
//! and a hash.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

use fhir::data::evaluate::{describe_word, element_names, evaluate, functions, variables_offered};
use fhir::data::model::{
    Issue, Part, Refused, Severity, concept_text, from_base64, human_name, issue_path, key_of, outcome, quantity_text,
    reference_text, to_base64,
};
use fhir::data::search::{RESULT_PARAMS, params_of, read_query, search};
use fhir::data::seed::{VITALS, seed, template};
use fhir::data::server::{Backend, ME, SERVER_ADDRESS, SERVER_BASE, SERVER_NAME, SERVER_VERSION, parse, pointing_at};
use fhir::data::types::{TYPE_NAMES, matches_pattern, schema_for, types};
use fhir::data::validate::{cql_header, validate};
use fhir::json::stringify;
use serde_json::{Value, json};
use sokkel_gpui::dates::Zone;
use sokkel_gpui::{DiffKind, DiffLine, DiffRow, diff_lines, fold_diff};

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

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// An answer as the web's file holds it: a long one by its length in UTF-16 units and an FNV-1a
/// hash of its UTF-8.
fn short(value: &Value, most: usize) -> Value {
    let text = stringify(value);
    let length = text.encode_utf16().count();
    if length <= most {
        return value.clone();
    }
    let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    json!({ "length": length, "hash": hash })
}

/// Both as text, so that a whole number is the same however it is held.
fn same(ours: &Value, web: &Value) -> bool {
    stringify(ours) == stringify(web)
}

/// Asks for two lists to be equal, and names every place they are not by what was asked there.
fn all_same(what: &str, asked: &[Value], ours: impl IntoIterator<Item = Value>, web: &Value) {
    let web = web.as_array().unwrap();
    let ours: Vec<Value> = ours.into_iter().collect();
    assert_eq!(ours.len(), web.len(), "{what}: lengths");
    let mut wrong = Vec::new();
    for (at, (ours, web)) in ours.iter().zip(web).enumerate() {
        if !same(ours, web) {
            let asked = asked.get(at).map(stringify).unwrap_or_default();
            wrong.push(format!(
                "{asked}\n    ours {}\n    web  {}",
                stringify(ours),
                stringify(web)
            ));
        }
    }
    assert!(wrong.is_empty(), "{what}: {} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// A resource an input names: the seed's with fields set and dropped, or one written in full.
fn resource_of(input: &Value) -> Value {
    if let Some(raw) = input.get("raw") {
        return raw.clone();
    }
    let mut out = input
        .get("base")
        .map_or_else(|| json!({}), |key| by_key(text(key)).unwrap());
    let fields = out.as_object_mut().unwrap();
    for (name, value) in input.get("set").and_then(Value::as_object).into_iter().flatten() {
        fields.insert(name.clone(), value.clone());
    }
    for name in input.get("drop").and_then(Value::as_array).into_iter().flatten() {
        fields.shift_remove(text(name));
    }
    out
}

fn by_key(key: &str) -> Option<Value> {
    seed()
        .into_iter()
        .map(|one| one.resource)
        .find(|one| key_of(one) == key)
}

fn bundle() -> Value {
    let entry: Vec<Value> = seed()
        .into_iter()
        .map(|one| json!({ "resource": one.resource }))
        .collect();
    json!({ "resourceType": "Bundle", "id": "server", "type": "collection", "total": entry.len(), "entry": entry })
}

fn names() -> Vec<&'static str> {
    TYPE_NAMES.iter().copied().chain(["Nothing"]).collect()
}

fn issues_of(value: &Value) -> Vec<Issue> {
    let issues = value.as_array().unwrap().iter().map(|issue| {
        let severity = match text(&issue["severity"]) {
            "error" => Severity::Error,
            "warning" => Severity::Warning,
            _ => Severity::Information,
        };
        let code: &'static str = Box::leak(text(&issue["code"]).to_owned().into_boxed_str());
        let path = issue.get("path").map(path_of);
        Issue::new(severity, code, path, text(&issue["message"]))
    });
    issues.collect()
}

fn path_of(value: &Value) -> Vec<Part> {
    let parts = value.as_array().unwrap().iter().map(|part| match part.as_u64() {
        Some(index) => Part::from(index as usize),
        None => Part::from(text(part)),
    });
    parts.collect()
}

#[test]
fn the_model() {
    let web = &WEB["model"];
    let paths = list(&INPUTS, "issuePaths");
    let ours = paths.iter().map(|one| {
        let path = one[1].as_array().map(|_| path_of(&one[1]));
        json!(issue_path(text(&one[0]), path.as_deref()))
    });
    all_same("paths", paths, ours, &web["issuePaths"]);
    let ours = outcome("Patient", &issues_of(&INPUTS["outcomeIssues"]));
    assert!(same(&ours, &web["outcome"]), "outcome");
    let refusals = list(&INPUTS, "refusals");
    let ours = refusals.iter().map(|one| {
        let status = one[0].as_u64().unwrap() as u16;
        json!(Refused::new(status, issues_of(&one[1])).message())
    });
    all_same("refusals", refusals, ours, &web["refused"]);
    for (key, read) in [
        ("concepts", concept_text as fn(&Value) -> String),
        ("names", human_name),
        ("quantities", quantity_text),
        ("references", reference_text),
    ] {
        let asked = list(&INPUTS, key);
        all_same(key, asked, asked.iter().map(|one| json!(read(one))), &web[key]);
    }
    let texts = list(&INPUTS, "texts");
    let ours = texts.iter().map(|one| {
        let data = to_base64(text(one));
        json!([data, from_base64(&data)])
    });
    all_same("base64", texts, ours, &web["base64"]);
}

#[test]
fn the_types() {
    let web = &WEB["types"];
    assert!(same(&json!(TYPE_NAMES), &web["names"]), "names");
    let ours = types().into_iter().map(|one| {
        let elements = one.elements.iter().map(|element| {
            let mut out = json!({ "name": element.name, "type": element.kind, "doc": element.doc });
            for (key, on) in [("array", element.array), ("required", element.required)] {
                if on {
                    out[key] = json!(true);
                }
            }
            for (key, values) in [("codes", element.codes), ("targets", element.targets)] {
                if let Some(values) = values {
                    out[key] = json!(values);
                }
            }
            sorted(&out)
        });
        short(&json!([one.name, one.about, elements.collect::<Vec<_>>()]), 1200)
    });
    all_same("types", &[], ours, &web["types"]);
    let names: Vec<Value> = names().iter().map(|name| json!(name)).collect();
    let ours = names.iter().map(|name| short(&json!(schema_for(text(name))), 1200));
    all_same("schemas", &names, ours, &web["schemas"]);
    let patterns = list(&INPUTS, "patterns");
    let ours = patterns
        .iter()
        .map(|one| json!(matches_pattern(text(&one[0]), text(&one[1]))));
    // a type without a pattern, null there, takes any text here
    let web = list(web, "patterns").iter().map(|one| one.as_bool().unwrap_or(true));
    all_same("patterns", patterns, ours, &web.collect());
}

#[test]
fn a_resource_is_checked() {
    let web = &WEB["validate"];
    let keys: Vec<String> = seed().iter().map(|one| key_of(&one.resource)).collect();
    let exists = |key: &str| keys.iter().any(|one| one == key);
    let asked = list(&INPUTS, "validations");
    let ours = asked.iter().map(|one| {
        json!(validate(
            &resource_of(one),
            text(&one["type"]),
            one["id"].as_str(),
            &exists
        ))
    });
    all_same("validations", asked, ours, &web["given"]);
    let ours = seed().into_iter().flat_map(|one| {
        let kind = text(&one.resource["resourceType"]).to_owned();
        validate(&one.resource, &kind, one.resource["id"].as_str(), &exists)
    });
    all_same("seed", &[], ours.map(|issue| json!(issue)), &web["seed"]);
    let asked = list(&INPUTS, "cql");
    all_same(
        "headers",
        asked,
        asked.iter().map(|one| json!(cql_header(text(one)))),
        &web["headers"],
    );
}

#[test]
fn an_expression_is_evaluated() {
    let web = &WEB["fhirpath"];
    let bundle = bundle();
    let subjects: Vec<Value> = seed().into_iter().map(|one| one.resource).collect();
    let subject = |name: &str| match name {
        "bundle" => Some(&bundle),
        name => subjects.iter().find(|one| key_of(one) == name),
    };
    let stop = AtomicBool::new(false);
    let ask = |code: &str, subject: Option<&Value>| json!(evaluate(code, subject, now(), &Zone::utc(), &stop));
    let asked = list(&INPUTS, "fhirpath");
    let ours = asked
        .iter()
        .map(|one| short(&ask(text(&one[1]), subject(text(&one[0]))), 600));
    all_same("evaluations", asked, ours, &web["evaluations"]);
    assert!(same(&ask("id", None), &web["none"]), "no subject");
    all_same(
        "functions",
        &[],
        functions().iter().map(|one| json!(one)),
        &web["functions"],
    );
    all_same(
        "variables",
        &[],
        variables_offered().iter().map(|one| json!(one)),
        &web["variables"],
    );
    let asked = list(&INPUTS, "elementNames");
    let first = json!(subjects[..80]);
    let ours = asked.iter().map(|name| {
        let subject = if text(name) == "bundle" {
            Some(&first)
        } else {
            subject(text(name))
        };
        let names = element_names(subject.unwrap_or(&Value::Null));
        names.into_iter().map(|one| one.label).collect()
    });
    all_same("element names", asked, ours, &web["elementNames"]);
    let asked = list(&INPUTS, "words");
    all_same(
        "words",
        asked,
        asked.iter().map(|one| json!(describe_word(text(one)))),
        &web["words"],
    );
}

#[test]
fn a_search_is_answered() {
    let web = &WEB["search"];
    let names: Vec<Value> = names().iter().map(|name| json!(name)).collect();
    all_same(
        "params",
        &names,
        names.iter().map(|name| json!(params_of(text(name)))),
        &web["params"],
    );
    assert!(same(&json!(RESULT_PARAMS), &web["resultParams"]), "result params");
    let asked = list(&INPUTS, "queries");
    let ours = asked.iter().map(|one| {
        let (kind, params) = read_query(text(one));
        json!({ "type": kind, "params": params })
    });
    all_same("queries", asked, ours, &web["queries"]);
    let server = Backend::default();
    let asked = list(&INPUTS, "searches");
    let ours = asked.iter().map(|one| {
        let found = search(server.resources.rows(), text(&one[0]), one[1].as_f64().unwrap());
        json!({
            "type": found.kind,
            "query": found.query,
            "total": found.total,
            "matches": found.matches.iter().map(|row| &row.id).collect::<Vec<_>>(),
            "issues": found.issues,
            "bundle": short(&found.bundle, 400),
            "offset": fhir::json::json_number(found.offset),
            "count": fhir::json::json_number(found.count),
        })
    });
    let ours: Vec<Value> = ours.map(|one| sorted(&one)).collect();
    let web = web["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(sorted)
        .collect::<Vec<_>>();
    all_same("searches", asked, ours, &json!(web));
}

/// An object with its keys in order, for two that name the same in another.
fn sorted(value: &Value) -> Value {
    let mut fields: Vec<_> = value.as_object().unwrap().iter().collect();
    fields.sort_by_key(|(key, _)| key.as_str());
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

#[test]
fn a_text_is_read_as_json() {
    let asked = list(&INPUTS, "json");
    let ours = asked.iter().map(|one| match parse(text(one)) {
        Ok(value) => json!({ "ok": value }),
        Err(refused) => json!({ "refused": refused }),
    });
    all_same("json", asked, ours, &WEB["parsed"]);
}

#[test]
fn the_server_starts_with_the_web_s_seed() {
    let web = &WEB["seed"];
    assert!(same(
        &json!([SERVER_NAME, SERVER_BASE, SERVER_ADDRESS, SERVER_VERSION]),
        &json!([
            WEB["server"]["name"],
            WEB["server"]["base"],
            WEB["server"]["address"],
            WEB["server"]["version"],
        ])
    ));
    assert_eq!(WEB["me"], ME);
    assert!(same(&json!(VITALS), &web["vitals"]), "vitals");
    let names: Vec<Value> = names().iter().map(|name| json!(name)).collect();
    all_same(
        "templates",
        &names,
        names.iter().map(|name| short(&template(text(name)), 1200)),
        &web["templates"],
    );
    let ours = seed().into_iter().map(|one| {
        let mut whole = json!({ "resource": one.resource });
        if !one.earlier.is_empty() {
            let earlier = one
                .earlier
                .iter()
                .map(|(at, resource)| json!({ "at": at, "resource": resource }));
            whole["earlier"] = earlier.collect();
        }
        json!([key_of(&one.resource), short(&whole, 0)])
    });
    all_same("seed", &[], ours, &web["seeded"]);
    let server = Backend::default();
    assert_eq!(server.resources.rows().len(), list(web, "seeded").len());
    let asked = list(&INPUTS, "pointing");
    let ours = asked
        .iter()
        .map(|key| json!(pointing_at(server.resources.rows(), text(key))));
    all_same("pointing", asked, ours, &web["pointing"]);
}

#[test]
fn the_server_keeps_versions() {
    let mut server = Backend::default();
    let mut at = now();
    let steps = list(&INPUTS, "serverSteps");
    let mut ours = Vec::new();
    for step in steps {
        at += 60_000;
        let kind = step["type"].as_str().unwrap_or_default();
        let answer = match text(&step["op"]) {
            "update" => {
                let read_at = step["readAt"].as_f64().unwrap();
                let resource = resource_of(&step["resource"]);
                server
                    .update(kind, text(&step["id"]), &resource, read_at, at)
                    .map(|kept| json!(kept))
            }
            "create" => server
                .create(kind, &resource_of(&step["resource"]), at)
                .map(|kept| json!(kept)),
            _ => server.remove(text(&step["key"]), at).map(|()| Value::Null),
        };
        ours.push(match answer {
            Ok(kept) => json!({ "kept": kept }),
            Err(refused) => {
                json!({ "status": refused.status, "issues": refused.issues, "message": refused.message() })
            }
        });
    }
    all_same("steps", steps, ours, &WEB["steps"]);
    let ours = server.history.rows().iter().take(8).map(|one| {
        let mut one = json!(one);
        one["resource"] = short(&one["resource"], 1200);
        sorted(&one)
    });
    let web: Vec<Value> = list(&WEB["after"], "history").iter().map(sorted).collect();
    all_same("history", &[], ours, &json!(web));
}

#[test]
fn two_texts_are_compared() {
    let asked = list(&INPUTS, "diffs");
    let ours = asked.iter().map(|one| {
        let lines = diff_lines(text(&one[0]), text(&one[1]));
        let said = |line: &DiffLine| {
            let kind = match line.kind {
                DiffKind::Same => "same",
                DiffKind::Added => "added",
                DiffKind::Removed => "removed",
            };
            json!({ "kind": kind, "text": line.text.to_string() })
        };
        let rows = fold_diff(&lines, one[2].as_u64().unwrap() as usize, &BTreeSet::new());
        let rows = rows.iter().map(|row| match *row {
            DiffRow::Line(at) => json!({ "kind": "line", "line": said(&lines[at]), "index": at }),
            DiffRow::Fold { start, count } => json!({ "kind": "fold", "start": start, "count": count }),
        });
        json!({ "lines": lines.iter().map(said).collect::<Vec<_>>(), "rows": rows.collect::<Vec<_>>() })
    });
    all_same("diffs", asked, ours, &WEB["diffs"]);
}

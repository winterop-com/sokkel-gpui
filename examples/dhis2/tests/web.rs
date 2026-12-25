//! The data layer held against the web's own: `web/data.json` is what the web example's modules give
//! for the inputs in `web/inputs.json`, run under bun with the clock held and the zone UTC.

use std::path::Path;
use std::sync::LazyLock;

use dhis2::data::check::{CheckContext, Finding, Tone, check, item_name};
use dhis2::data::evaluate::{self, EVALUATED, evaluate};
use dhis2::data::expression::{
    DEEPEST, ExpressionError, ItemKind, LONGEST, Language, NodeId, NodeKind, Span, Tree, describe, parse,
};
use dhis2::data::metadata::{self, TODAY};
use dhis2::data::program::{self, ACTION_TYPES, FormValues, ProgramRule};
use dhis2::data::server::{self, INDICATOR_TYPES, OPERATORS, STRATEGIES, ValidationRule};
use dhis2::data::values::{data_value, reports};
use dhis2::data::versions::{LATEST, VERSIONS, Version, names_of};
use serde::Serialize;
use serde_json::{Value, json};

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The web's answers.
static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

/// The first place two values differ, and what each holds there.
fn first_difference(ours: &Value, theirs: &Value, path: &str) -> Option<String> {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            let missing = a.keys().find(|key| !b.contains_key(*key));
            let differs = b.iter().find_map(|(key, value)| {
                let inner = format!("{path}.{key}");
                match a.get(key) {
                    Some(mine) => first_difference(mine, value, &inner),
                    None => Some(format!("{inner}: ours has none, the web's {value}")),
                }
            });
            differs.or(missing.map(|key| format!("{path}.{key}: the web has none")))
        }
        (Value::Array(a), Value::Array(b)) => {
            let mut both = a.iter().zip(b).enumerate();
            both.find_map(|(at, (mine, web))| first_difference(mine, web, &format!("{path}[{at}]")))
                .or_else(|| (a.len() != b.len()).then(|| format!("{path}: {} items, the web's {}", a.len(), b.len())))
        }
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => None,
        _ => (ours != theirs).then(|| format!("{path}: ours {ours}, the web's {theirs}")),
    }
}

/// `ours` is what the web gives under `name`.
fn held(name: &str, ours: impl Serialize) {
    if let Some(found) = first_difference(&json!(ours), &WEB[name], name) {
        panic!("{found}");
    }
}

/// What each source under `inputs` gives is what the web's gives under `name`.
fn each<T: Serialize>(inputs: &str, name: &str, give: impl Fn(&str) -> T) {
    let sources = INPUTS[inputs].as_array().expect(inputs);
    let theirs = WEB[name].as_array().expect(name);
    assert_eq!(sources.len(), theirs.len());
    let differs: Vec<String> = sources
        .iter()
        .zip(theirs)
        .filter_map(|(source, theirs)| {
            let source = source.as_str().unwrap();
            let found = first_difference(&json!(give(source)), theirs, "")?;
            Some(format!("{source:?}{found}"))
        })
        .collect();
    assert!(differs.is_empty(), "{name}:\n{}", differs.join("\n"));
}

fn tree_json(tree: &Tree, id: NodeId) -> Value {
    let node = tree.node(id);
    let inner = |id: &NodeId| tree_json(tree, *id);
    let inners = |ids: &[NodeId]| ids.iter().map(inner).collect::<Vec<_>>();
    let span = |span: &Span| json!({ "from": span.from, "to": span.to });
    let mut out = match &node.kind {
        NodeKind::Number(value) => json!({ "type": "number", "value": value }),
        NodeKind::Text(value) => json!({ "type": "string", "value": value }),
        NodeKind::Boolean(value) => json!({ "type": "boolean", "value": value }),
        NodeKind::Item { kind, body } => json!({ "type": "item", "kind": kind.key(), "body": body }),
        NodeKind::Name(name) => json!({ "type": "name", "name": name }),
        NodeKind::Call { name, args, name_span } => {
            json!({ "type": "call", "name": name, "args": inners(args), "nameSpan": span(name_span) })
        }
        NodeKind::After {
            name,
            target,
            args,
            name_span,
        } => json!({
            "type": "after", "name": name, "target": inner(target), "args": inners(args), "nameSpan": span(name_span),
        }),
        NodeKind::Unary { op, arg } => json!({ "type": "unary", "op": op.sign(), "arg": inner(arg) }),
        NodeKind::Binary { op, left, right } => {
            json!({ "type": "binary", "op": op.sign(), "left": inner(left), "right": inner(right) })
        }
    };
    out["from"] = json!(node.span.from);
    out["to"] = json!(node.span.to);
    out
}

fn read(source: &str) -> Value {
    match parse(source) {
        Ok(tree) => json!({ "tree": tree_json(&tree, tree.root()) }),
        Err(ExpressionError { message, span }) => json!({ "message": message, "from": span.from, "to": span.to }),
    }
}

fn context(language: Language, version: Version) -> CheckContext {
    match language {
        Language::Rule => program::rule_context(version),
        Language::Expression => CheckContext {
            version,
            variables: Vec::new(),
            evaluated_variables: Vec::new(),
            indicators: server::indicator_seed().into_iter().map(|one| one.id).collect(),
        },
    }
}

fn finding(one: &Finding) -> Value {
    let tone = match one.tone {
        Tone::Error => "error",
        Tone::Warning => "warning",
    };
    json!({ "from": one.from, "to": one.to, "tone": tone, "message": one.message })
}

/// What each version finds in a source.
fn found(source: &str, language: Language) -> Vec<Vec<Value>> {
    let one = |version| check(source, language, &context(language, version));
    let found = VERSIONS.map(|version| one(version).findings.iter().map(finding).collect());
    found.to_vec()
}

/// The tree of a source the latest version runs.
fn runnable(source: &str, language: Language) -> Option<Tree> {
    let checked = check(source, language, &context(language, LATEST));
    if checked.has_error() { None } else { checked.tree }
}

fn value(value: &evaluate::Value) -> Value {
    match value {
        evaluate::Value::Null => Value::Null,
        evaluate::Value::Number(number) => json!(number),
        evaluate::Value::Text(text) => json!(text),
        evaluate::Value::Bool(on) => json!(on),
    }
}

/// A form as the inputs write it: pairs of a variable and its value.
fn form(pairs: &Value) -> FormValues {
    let pairs = pairs.as_array().unwrap().iter().map(|pair| {
        let value = match &pair[1] {
            Value::Number(number) => evaluate::Value::Number(number.as_f64().unwrap()),
            Value::String(text) => evaluate::Value::Text(text.clone()),
            Value::Bool(on) => evaluate::Value::Bool(*on),
            _ => evaluate::Value::Null,
        };
        (pair[0].as_str().unwrap().to_owned(), value)
    });
    FormValues(pairs.collect())
}

#[test]
fn the_uids() {
    let words = INPUTS["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one.as_str().unwrap());
    let ours: Vec<_> = words.map(|one| (metadata::uid(one), metadata::hashed(one))).collect();
    held("uids", ours);
}

#[test]
fn the_versions_and_what_each_knows() {
    let names = |version: Version| {
        let names = names_of(version);
        json!({ "functions": names.functions, "variables": names.variables })
    };
    held("versions", VERSIONS.map(names));
    let evaluated: Vec<_> = EVALUATED.iter().collect();
    held("evaluated", evaluated);
}

#[test]
fn the_metadata() {
    let units = metadata::org_units();
    held("units", units);
    let codes = |units: Vec<&metadata::OrgUnit>| units.iter().map(|one| one.code.clone()).collect::<Vec<_>>();
    let paths: Vec<_> = units
        .iter()
        .map(|one| {
            let sites = metadata::sites_under(&one.id).len();
            (
                codes(metadata::path_of(&one.id)),
                codes(metadata::children_of(&one.id)),
                sites,
            )
        })
        .collect();
    held("paths", paths);
    held("elements", metadata::data_elements());
    held("combos", metadata::category_combos());
    held("set", metadata::data_set());
    held("constants", metadata::constants());
    let shifts: Vec<f64> = INPUTS["shifts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    let periods = metadata::periods().iter().map(|one| {
        let shifted: Vec<_> = shifts.iter().map(|by| metadata::shift_period(one, *by)).collect();
        (one, metadata::period_label(one), metadata::days_in(one), shifted)
    });
    held("periods", periods.collect::<Vec<_>>());
}

#[test]
fn the_values_and_the_reports() {
    let combos = |element: &metadata::DataElement| {
        let combos = element.category_combo.combos.iter().map(|one| Some(one.id.clone()));
        std::iter::once(None).chain(combos).collect::<Vec<_>>()
    };
    let of_unit = |unit: &str| {
        let elements = metadata::data_elements();
        let lists = elements
            .iter()
            .flat_map(|element| combos(element).into_iter().map(move |combo| (element, combo)));
        lists
            .map(|(element, combo)| {
                let periods = metadata::periods().iter();
                let values = periods.map(|period| data_value(&element.id, combo.as_deref(), unit, period));
                values.collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let units = metadata::org_units();
    held("values", units.iter().map(|unit| of_unit(&unit.id)).collect::<Vec<_>>());
    let of_unit = |unit: &str| {
        metadata::periods()
            .iter()
            .map(|period| reports(unit, period))
            .collect::<Vec<_>>()
    };
    held(
        "reports",
        units.iter().map(|unit| of_unit(&unit.id)).collect::<Vec<_>>(),
    );
}

#[test]
fn the_seeds_and_their_choices() {
    held("indicators", server::indicator_seed());
    held("validationRules", server::rules_seed());
    held("programRules", program::rule_seed());
    let (name, address) = server::SERVER;
    held("server", json!({ "name": name, "address": address }));
    let types = INDICATOR_TYPES.map(|one| {
        let shape = json!({ "label": one.label(), "factor": one.factor(), "unit": one.unit() });
        (one.key(), shape)
    });
    held("types", types);
    let operators = OPERATORS.map(|one| (one.key(), json!({ "label": one.label(), "sign": one.sign() })));
    held("operators", operators);
    let strategies = STRATEGIES.map(|one| {
        let shape = json!({ "label": one.label(), "description": one.description() });
        (one.key(), shape)
    });
    held("strategies", strategies);
    let actions = ACTION_TYPES.map(|one| {
        let of = one.shape();
        let shape = json!({ "label": of.label, "field": of.field, "data": of.data, "content": of.content });
        (one.key(), shape)
    });
    held("actions", actions);
    let program = program::program();
    let ours = json!({
        "id": program.id, "name": program.name, "stage": program.stage, "fields": program::fields(),
        "evaluated": program::rule_context(LATEST).evaluated_variables,
    });
    held("program", ours);
}

#[test]
fn expressions_read_as_on_the_web() {
    each("expressions", "read", read);
    each("rules", "readRules", read);
}

#[test]
fn findings_are_the_webs_on_every_version() {
    each("expressions", "found", |source| found(source, Language::Expression));
    each("rules", "foundRules", |source| found(source, Language::Rule));
}

#[test]
fn expressions_say_what_they_read() {
    each("expressions", "described", |source| describe(source, item_name));
}

#[test]
fn expressions_give_the_webs_values() {
    let places = INPUTS["places"].as_array().unwrap();
    each("expressions", "worked", |source| {
        let tree = runnable(source, Language::Expression)?;
        let at = |place: &Value| server::aggregate(&tree, place[0].as_str().unwrap(), place[1].as_str().unwrap());
        Some(places.iter().map(at).collect::<Vec<_>>())
    });
    let values = form(&INPUTS["forms"][1]);
    each("rules", "onForm", |source| {
        let tree = runnable(source, Language::Rule)?;
        let scope = |kind: ItemKind, body: &str, _: f64| match kind {
            ItemKind::Hash | ItemKind::A => values.get(body.trim()).clone(),
            ItemKind::C => metadata::constant(body.trim()).map(|one| one.value).into(),
            ItemKind::V if body == "event_date" => evaluate::Value::Text("2026-11-02".into()),
            ItemKind::V if body == "current_date" => evaluate::Value::Text(TODAY.into()),
            _ => evaluate::Value::Null,
        };
        let given = evaluate(&tree, &scope);
        Some(json!({ "value": value(&given.value), "items": given.items, "missing": given.missing }))
    });
}

#[test]
fn indicators_give_the_webs_values() {
    let period = metadata::latest_period();
    let seed = server::indicator_seed();
    let values = seed.iter().map(|one| {
        let top = check(
            &one.numerator,
            Language::Expression,
            &context(Language::Expression, LATEST),
        )
        .tree?;
        let bottom = check(
            &one.denominator,
            Language::Expression,
            &context(Language::Expression, LATEST),
        )
        .tree?;
        let units = metadata::org_units().iter();
        let values = units.map(|unit| server::indicator_value(&top, &bottom, one.kind, &unit.id, period));
        Some(values.collect::<Vec<_>>())
    });
    held("indicatorValues", values.collect::<Vec<_>>());
}

fn run(rule: &ValidationRule) -> server::RuleOutcome {
    let side = |source: &str| check(source, Language::Expression, &context(Language::Expression, LATEST)).tree;
    let (left, right) = (side(&rule.left).unwrap(), side(&rule.right).unwrap());
    let sites = metadata::sites_under(metadata::root());
    let sites: Vec<&str> = sites.iter().map(|one| one.id.as_str()).collect();
    server::run_rule(rule, &left, &right, &sites, metadata::periods())
}

#[test]
fn validation_rules_find_the_webs_violations() {
    let told = |found: &[server::Violation]| {
        let rows = found
            .iter()
            .map(|one| json!([one.unit, one.period, one.left, one.right]));
        rows.collect::<Vec<_>>()
    };
    let as_written = server::rules_seed().iter().map(run).collect::<Vec<_>>();
    let as_written = as_written
        .iter()
        .map(|one| json!({ "violations": told(&one.violations), "tried": one.tried, "skipped": one.skipped }));
    held("asWritten", as_written.collect::<Vec<_>>());
    let each_way = |rule: ValidationRule| {
        let ways = OPERATORS
            .iter()
            .flat_map(|operator| STRATEGIES.iter().map(move |strategy| (*operator, *strategy)));
        let runs = ways.map(|(operator, strategy)| {
            let one = run(&ValidationRule {
                operator,
                left_strategy: strategy,
                right_strategy: STRATEGIES[2],
                ..rule.clone()
            });
            let first = &one.violations[..one.violations.len().min(3)];
            json!([one.tried, one.skipped, one.violations.len(), told(first)])
        });
        runs.collect::<Vec<_>>()
    };
    held(
        "violations",
        server::rules_seed().into_iter().map(each_way).collect::<Vec<_>>(),
    );
}

#[test]
fn program_rules_run_as_on_the_web() {
    let ran = |rules: &[ProgramRule], values: &Value, version: Version| {
        let run = program::run_rules(rules, &form(values), "2026-11-02", version);
        let assigned: Vec<_> = run
            .assigned
            .0
            .iter()
            .map(|(name, given)| json!([name, value(given)]))
            .collect();
        json!({ "hidden": run.hidden, "assigned": assigned, "effects": run.effects, "broken": run.broken })
    };
    let forms = INPUTS["forms"].as_array().unwrap();
    let seed = program::rule_seed();
    let runs = VERSIONS.map(|version| forms.iter().map(|form| ran(&seed, form, version)).collect::<Vec<_>>());
    held("runs", runs);
    let odd: Vec<ProgramRule> = serde_json::from_value(INPUTS["odd"].clone()).unwrap();
    held(
        "oddRuns",
        forms.iter().map(|form| ran(&odd, form, LATEST)).collect::<Vec<_>>(),
    );
}

/// What a person can type or paste is read, checked, worked out and said without a panic, in a time
/// that does not grow out of hand, on a stack no larger than the least a system gives.
#[test]
fn any_text_is_answered() {
    let small = std::thread::Builder::new().stack_size(1 << 20);
    let answered = small.spawn(answer_any_text).expect("a thread");
    answered.join().expect("every text is answered");
}

fn answer_any_text() {
    let deep = |open: &str, close: &str, times: usize| format!("{}1{}", open.repeat(times), close.repeat(times));
    let mut odd = vec![
        deep("(", ")", DEEPEST - 1),
        deep("(", ")", 9_000),
        deep("if(1,", ",2)", 2_000),
        "(".repeat(LONGEST),
        "-".repeat(LONGEST - 1) + "1",
        "!".repeat(10_000),
        format!("1{}", "+1".repeat(9_000)),
        format!("1{}", "^1".repeat(9_000)),
        format!("(1){}", ".periodOffset(1)".repeat(1_200)),
        "x ".repeat(9_000),
        format!("if({}1)", "nope(1),".repeat(2_000)),
        "1".repeat(LONGEST + 1),
        "\u{1f4a7}".repeat(300),
        "d2:left('a', 1e308) + d2:right('a', -1e308) + d2:substring('a', 1e300, -1e300)".into(),
        "d2:addDays('9999-12-31', 1e300)".into(),
        "d2:round(1, 1e300) + d2:round(1, -1e300)".into(),
        "d2:monthsBetween('0000-00-00', '9999-99-99')".into(),
        format!("d2:validatePattern('{}', '(a*)*b')", "a".repeat(5_000)),
        format!("#{{{}}}.periodOffset(1e300)", metadata::de().visits.id),
        format!("#{{{}}}.periodOffset(-1e300)", metadata::de().visits.id),
        format!("[days].periodOffset({})", "9".repeat(400)),
    ];
    // every beginning of an expression, as it stands while it is typed
    for one in [
        "if(isNull(#{ab.c}), 'x\u{e5}', -1.5e-3) /* a */ && d2:round(2, 1) // b",
        "(1).periodOffset(-1)",
    ] {
        odd.extend(one.char_indices().map(|(at, _)| one[..at].to_owned()));
    }
    for source in &odd {
        for language in [Language::Expression, Language::Rule] {
            let checked = check(source, language, &context(language, LATEST));
            let units = source.encode_utf16().count();
            assert!(
                checked
                    .findings
                    .iter()
                    .all(|one| one.from <= one.to && one.to <= units + 1)
            );
            assert!(checked.findings.len() <= 100);
            if let Some(tree) = &checked.tree {
                let given = server::aggregate(tree, metadata::root(), metadata::latest_period());
                assert!(given.value.is_none_or(f64::is_finite));
            }
        }
        describe(source, item_name);
    }
}

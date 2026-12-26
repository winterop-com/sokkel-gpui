//! The check of a value against a JSON Schema (2020-12), after sokkel-ui's ajv check. It gives every issue at its
//! place, and for a choice only the issues of the branch that fits.
//!
//! A schema comes from outside, so a check always has an end, for any schema. If the check cannot decide about a value,
//! it reports that and does not accept the value.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Global, SharedString};
use serde_json::{Map, Value};

use super::MarkTone;
use super::document::{ReadDocument, Spans, child, path_of};
use super::regex::Regex;
use super::schema::{get, has_type, reference, resolve_ref, same, subschemas, value_at};
use crate::{Arg, IssueTone};

/// The rule that a value breaks. The form and the editor put it in words.
#[derive(Clone, Debug, PartialEq)]
pub enum SchemaIssueKind {
    Required,
    Type {
        expected: String,
    },
    Enum {
        values: Vec<Value>,
    },
    Const {
        value: Value,
    },
    Minimum {
        limit: f64,
        exclusive: bool,
    },
    Maximum {
        limit: f64,
        exclusive: bool,
    },
    MinLength {
        limit: u64,
    },
    MaxLength {
        limit: u64,
    },
    Pattern {
        pattern: String,
    },
    Format {
        format: String,
        /// The words of the [`SchemaFormat`], if it has any.
        words: Option<SharedString>,
    },
    MinItems {
        limit: u64,
    },
    MaxItems {
        limit: u64,
    },
    UniqueItems,
    Deprecated,
    /// The object has a property that the schema does not allow. The issue is at the object.
    Additional {
        property: String,
    },
    /// The check cannot decide about the value. Examples are a pattern that the engine cannot read (a look-around or a
    /// back-reference), and a reference to nothing. A form then has this one issue, at its root, so that the user
    /// cannot send it.
    Unchecked {
        reason: String,
    },
    /// A rule that has no words of its own. The words are those of the checker.
    Other {
        message: String,
    },
}

/// One issue that a schema finds in a value: its place, its severity and its rule. If there is a clear value that
/// satisfies the rule, the issue also has that value.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaIssue {
    pub kind: SchemaIssueKind,
    /// The place in the value, as a JSON Pointer. The root is the empty string.
    pub at: String,
    pub tone: IssueTone,
    pub fix: Option<Value>,
}

impl SchemaIssue {
    pub(crate) fn unchecked(reason: String) -> Self {
        Self {
            kind: SchemaIssueKind::Unchecked { reason },
            at: String::new(),
            tone: IssueTone::Critical,
            fix: None,
        }
    }
}

/// A string format of the app's own. Its name is the value of `format` in a schema.
#[derive(Clone)]
pub struct SchemaFormat {
    test: Rc<dyn Fn(&str) -> bool>,
    words: Option<SharedString>,
}

impl SchemaFormat {
    pub fn new(test: impl Fn(&str) -> bool + 'static) -> Self {
        Self {
            test: Rc::new(test),
            words: None,
        }
    }

    /// The text of an issue with this format, such as "Expected a duration such as 30s or 5m".
    pub fn words(mut self, words: impl Into<SharedString>) -> Self {
        self.words = Some(words.into());
        self
    }
}

#[derive(Clone, Default)]
struct Formats(HashMap<SharedString, SchemaFormat>);

impl Global for Formats {}

/// Adds string formats to every schema check, in the form and in the code editor. A format with a name that exists
/// already replaces the old one, also if the old one is a standard format. A format that is not standard and not given
/// here is not checked.
pub fn set_schema_formats(cx: &mut App, formats: impl IntoIterator<Item = (impl Into<SharedString>, SchemaFormat)>) {
    let all = formats.into_iter().map(|(name, format)| (name.into(), format));
    cx.default_global::<Formats>().0.extend(all);
}

/// What a schema's checks share from one to the next: its patterns compiled, and the app's formats.
#[derive(Default)]
pub(crate) struct Rules {
    patterns: RefCell<HashMap<String, Option<Regex>>>,
    formats: Formats,
}

impl Rules {
    pub fn new(cx: &App) -> Self {
        Self {
            patterns: RefCell::default(),
            formats: cx.try_global::<Formats>().cloned().unwrap_or_default(),
        }
    }

    fn pattern(&self, pattern: &str) -> Option<Regex> {
        if let Some(known) = self.patterns.borrow().get(pattern) {
            return known.clone();
        }
        let read = Regex::new(pattern, false);
        self.patterns.borrow_mut().insert(pattern.to_owned(), read.clone());
        read
    }

    /// Whether `text` matches `pattern`, or why it cannot be told.
    pub fn matches(&self, pattern: &str, text: &str) -> Result<bool, String> {
        let regex = self.pattern(pattern).ok_or_else(|| unreadable(pattern))?;
        let found = regex.is_match(text);
        found.ok_or_else(|| format!("the pattern {pattern} took too long to check"))
    }

    /// Whether a string holds a format; true for one not known here, which is passed over.
    fn holds(&self, format: &str, text: &str) -> bool {
        match self.formats.0.get(format) {
            Some(own) => (own.test)(text),
            None => format_holds(format, text).unwrap_or(true),
        }
    }

    /// The first thing in a schema that no value could be checked by, wherever it stands.
    pub fn fault(&self, schema: &Value) -> Option<String> {
        self.fault_in(schema, schema, 0)
    }

    fn fault_in(&self, schema: &Value, root: &Value, depth: usize) -> Option<String> {
        if depth > NESTED {
            return Some(TOO_DEEP.into());
        }
        let map = schema.as_object()?;
        let patterns = map.get("patternProperties").and_then(Value::as_object);
        let patterns = patterns.into_iter().flat_map(Map::keys).map(String::as_str);
        let unread = map.get("pattern").and_then(Value::as_str);
        if let Some(pattern) = unread
            .into_iter()
            .chain(patterns)
            .find(|one| self.pattern(one).is_none())
        {
            return Some(unreadable(pattern));
        }
        if let Some(name) = reference(schema).filter(|name| resolve_ref(root, name).is_none()) {
            return Some(nowhere(name));
        }
        if let Some(kind) = kinds(map)
            .into_iter()
            .find(|kind| has_type(&Value::Null, kind).is_none())
        {
            return Some(unknown(kind));
        }
        subschemas(map)
            .into_iter()
            .find_map(|one| self.fault_in(one, root, depth + 1))
    }
}

const TOO_DEEP: &str = "it nests too deep";

fn unreadable(pattern: &str) -> String {
    format!("the pattern {pattern} cannot be read by this checker")
}

fn nowhere(name: &str) -> String {
    format!("the reference {name} leads nowhere")
}

fn unknown(kind: &str) -> String {
    format!("the type {kind} is not known to this checker")
}

fn kinds(map: &Map<String, Value>) -> Vec<&str> {
    match map.get("type") {
        Some(Value::String(kind)) => vec![kind],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The value with every empty string property taken out, so a cleared field reads as absent.
fn prune(value: &Value) -> Value {
    match value {
        Value::Array(list) => Value::Array(list.iter().map(prune).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(_, v)| v.as_str() != Some(""))
                .map(|(k, v)| (k.clone(), prune(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The deepest a check goes, through the value and the schema's references and choices.
const NESTED: usize = 128;
/// The most schemas a check tries, and the longest it goes on: a schema whose choices double at
/// each step has no end of its own.
const STEPS: usize = 500_000;
const CHECK: Duration = Duration::from_millis(500);
/// The most issues a value is told of.
pub(crate) const ISSUES: usize = 1000;

/// Everything a schema says is wrong with a value, each at its place, and, as warnings, the
/// deprecated fields it sets.
pub(crate) fn validate(schema: &Value, value: &Value, rules: &Rules) -> Vec<SchemaIssue> {
    let document = prune(value);
    let checker = Checker {
        root: schema,
        rules,
        refs: RefCell::default(),
        steps: Cell::new(0),
        until: Instant::now() + CHECK,
        unchecked: RefCell::default(),
    };
    let mut found = Vec::new();
    checker.check(schema, &document, &At::ROOT, &mut found, 0);
    let formats: HashSet<String> = found
        .iter()
        .filter(|issue| matches!(issue.kind, SchemaIssueKind::Format { .. }))
        .map(|issue| issue.at.clone())
        .collect();
    // a pattern where a format failed on the same value says nothing more
    found.retain(|issue| !matches!(issue.kind, SchemaIssueKind::Pattern { .. }) || !formats.contains(&issue.at));
    checker.deprecated(schema, &document, &At::ROOT, &mut found, 0);
    let mut kept: Vec<SchemaIssue> = checker.unchecked.take();
    for issue in found {
        if !kept.contains(&issue) {
            kept.push(issue);
        }
    }
    kept
}

/// A place in the value on the way down to it, written out only where there is an issue.
struct At<'p> {
    up: Option<&'p At<'p>>,
    part: Part<'p>,
}

enum Part<'p> {
    Root,
    Key(&'p str),
    Item(usize),
}

impl At<'_> {
    const ROOT: At<'static> = At {
        up: None,
        part: Part::Root,
    };

    fn key<'p>(&'p self, key: &'p str) -> At<'p> {
        At {
            up: Some(self),
            part: Part::Key(key),
        }
    }

    fn item(&self, index: usize) -> At<'_> {
        At {
            up: Some(self),
            part: Part::Item(index),
        }
    }

    fn pointer(&self) -> String {
        let up = self.up.map(At::pointer).unwrap_or_default();
        match self.part {
            Part::Root => up,
            Part::Key(key) => child(&up, key),
            Part::Item(index) => format!("{up}/{index}"),
        }
    }
}

type Issues = Vec<SchemaIssue>;

struct Checker<'a> {
    root: &'a Value,
    rules: &'a Rules,
    refs: RefCell<HashMap<&'a str, Option<&'a Value>>>,
    steps: Cell<usize>,
    until: Instant,
    /// What could not be told, apart from the issues: a `not` or a choice around it must not take it
    /// for a value that fails.
    unchecked: RefCell<Issues>,
}

impl<'a> Checker<'a> {
    fn say(&self, kind: SchemaIssueKind, at: &At, out: &mut Issues) {
        if out.len() < ISSUES {
            let tone = match kind {
                SchemaIssueKind::Deprecated => IssueTone::Warning,
                _ => IssueTone::Critical,
            };
            out.push(SchemaIssue {
                kind,
                at: at.pointer(),
                tone,
                fix: None,
            });
        }
    }

    fn other(&self, message: impl Into<String>, at: &At, out: &mut Issues) {
        self.say(
            SchemaIssueKind::Other {
                message: message.into(),
            },
            at,
            out,
        );
    }

    /// Says once why something is left unchecked, where that was first met.
    fn leave(&self, reason: String, at: &At) {
        let mut unchecked = self.unchecked.borrow_mut();
        let kind = SchemaIssueKind::Unchecked { reason };
        if unchecked.len() < 20 && !unchecked.iter().any(|one| one.kind == kind) {
            self.say(kind, at, &mut unchecked);
        }
    }

    /// Counts work done; false once there was too much.
    fn step(&self, work: usize, at: &At) -> bool {
        let steps = self.steps.get().saturating_add(work + 1);
        self.steps.set(steps);
        let on = steps <= STEPS && Instant::now() < self.until;
        if !on {
            self.steps.set(usize::MAX);
            self.leave("it takes too long".into(), at);
        }
        on
    }

    /// The schema a schema's reference names, when it has one.
    fn followed(&self, schema: &'a Value, at: &At) -> Option<&'a Value> {
        let name = reference(schema)?;
        let known = self.refs.borrow().get(name).copied();
        let target = known.unwrap_or_else(|| {
            let target = resolve_ref(self.root, name);
            self.refs.borrow_mut().insert(name, target);
            target
        });
        if target.is_none() {
            self.leave(nowhere(name), at);
        }
        target
    }

    fn passes(&self, schema: &'a Value, value: &Value, at: &At, depth: usize) -> bool {
        let mut out = Vec::new();
        self.check(schema, value, at, &mut out, depth);
        out.is_empty()
    }

    /// Whether text matches a pattern; none, and said, where that cannot be told.
    fn matches(&self, pattern: &str, text: &str, at: &At) -> Option<bool> {
        if !self.step(text.len() / 64, at) {
            return None;
        }
        let found = self.rules.matches(pattern, text);
        found.map_err(|reason| self.leave(reason, at)).ok()
    }

    fn check(&self, schema: &'a Value, value: &Value, at: &At, out: &mut Issues, depth: usize) {
        if depth > NESTED {
            return self.leave(TOO_DEEP.into(), at);
        }
        if !self.step(0, at) {
            return;
        }
        let map = match schema {
            Value::Bool(true) => return,
            Value::Bool(false) => return self.other("boolean schema is false", at, out),
            Value::Object(map) => map,
            _ => return self.leave("a schema in it is none".into(), at),
        };
        if let Some(target) = self.followed(schema, at) {
            self.check(target, value, at, out, depth + 1);
        }
        let kinds = kinds(map);
        let fits = |kind: &&str| match has_type(value, kind) {
            Some(fits) => fits,
            None => {
                self.leave(unknown(kind), at);
                true
            }
        };
        if !kinds.is_empty() && !kinds.iter().any(fits) {
            // what may be null is asked for by its other type
            let named = kinds.iter().find(|kind| **kind != "null").unwrap_or(&kinds[0]);
            let expected = (*named).to_owned();
            self.say(SchemaIssueKind::Type { expected }, at, out);
        }
        if let Some(Value::Array(values)) = map.get("enum")
            && self.step(values.len(), at)
            && !values.iter().any(|one| same(one, value))
        {
            self.say(SchemaIssueKind::Enum { values: values.clone() }, at, out);
        }
        if let Some(constant) = map.get("const")
            && !same(constant, value)
        {
            let value = constant.clone();
            self.say(SchemaIssueKind::Const { value }, at, out);
        }
        match value {
            Value::Object(object) => self.object(schema, value, object, at, out, depth),
            Value::Array(list) => self.array(map, list, at, out, depth),
            Value::String(text) => self.string(map, text, at, out),
            Value::Number(n) => self.number(map, n.as_f64().unwrap_or(0.0), at, out),
            _ => {}
        }
        for part in listed(map, "allOf") {
            self.check(part, value, at, out, depth + 1);
        }
        for (word, exactly_one) in [("anyOf", false), ("oneOf", true)] {
            if let Some(Value::Array(branches)) = map.get(word) {
                self.choice(branches, value, at, out, depth, exactly_one);
            }
        }
        if let Some(not) = map.get("not")
            && self.passes(not, value, at, depth + 1)
        {
            self.other("must NOT be valid", at, out);
        }
        if let Some(test) = map.get("if") {
            let branch = match self.passes(test, value, at, depth + 1) {
                true => map.get("then"),
                false => map.get("else"),
            };
            if let Some(branch) = branch {
                self.check(branch, value, at, out, depth + 1);
            }
        }
    }

    /// A failed `anyOf` or `oneOf` narrowed to the branch that fits the value: the one whose fixed
    /// properties match it, else the one with the fewest issues, a branch of the value's type first
    /// and one that is only `null` last.
    fn choice(&self, branches: &'a [Value], value: &Value, at: &At, out: &mut Issues, depth: usize, one: bool) {
        let mut found: Vec<Issues> = Vec::with_capacity(branches.len());
        for branch in branches {
            let mut issues = Vec::new();
            self.check(branch, value, at, &mut issues, depth + 1);
            found.push(issues);
        }
        let passing = found.iter().filter(|issues| issues.is_empty()).count();
        if passing > 1 && one {
            return self.other("must match exactly one schema in oneOf", at, out);
        }
        if passing > 0 || branches.is_empty() {
            return;
        }
        let record = value.as_object();
        let fixed: Vec<Vec<(&str, &Value)>> = branches.iter().map(|branch| self.fixed(branch, at, 0)).collect();
        let holds =
            |(key, want): &(&str, &Value)| record.and_then(|r| r.get(*key)).is_some_and(|held| same(held, want));
        let fits: Vec<usize> = (0..branches.len())
            .filter(|i| !fixed[*i].is_empty() && fixed[*i].iter().all(holds))
            .collect();
        if fits.is_empty()
            && let Some(record) = record
        {
            // a property every branch fixes and the value holds, to none of theirs
            let everywhere = |key: &str| fixed.iter().all(|props| props.iter().any(|(k, _)| *k == key));
            let shared = fixed[0].iter().map(|(key, _)| *key);
            if let Some(shared) = shared
                .filter(|key| record.contains_key(*key) && self.step(fixed.len(), at))
                .find(|key| everywhere(key))
            {
                let mut values: Vec<Value> = Vec::new();
                for (_, want) in fixed
                    .iter()
                    .filter_map(|props| props.iter().find(|(key, _)| *key == shared))
                {
                    if self.step(values.len(), at) && !values.iter().any(|one| same(one, want)) {
                        values.push((*want).clone());
                    }
                }
                return self.say(SchemaIssueKind::Enum { values }, &at.key(shared), out);
            }
        }
        let here = at.pointer();
        let rank = |i: &usize| {
            let wrong = found[*i].iter().find_map(|issue| match &issue.kind {
                SchemaIssueKind::Type { expected } if issue.at == here => Some(expected == "null"),
                _ => None,
            });
            (wrong == Some(true), wrong.is_some(), found[*i].len())
        };
        let best = match fits.is_empty() {
            true => (0..branches.len()).min_by_key(rank),
            false => fits.into_iter().min_by_key(rank),
        };
        for issue in best.into_iter().flat_map(|best| found.swap_remove(best)) {
            if out.len() < ISSUES {
                out.push(issue);
            }
        }
    }

    /// The properties a branch fixes to one value, by `const` or a one-value `enum`, in it, in what
    /// it refers to or in its `allOf`.
    fn fixed(&self, branch: &'a Value, at: &At, depth: usize) -> Vec<(&'a str, &'a Value)> {
        let mut out = Vec::new();
        let Some(map) = branch.as_object().filter(|_| depth < 8 && self.step(0, at)) else {
            return out;
        };
        if let Some(target) = self.followed(branch, at) {
            out.extend(self.fixed(target, at, depth + 1));
        }
        for (key, property) in map.get("properties").and_then(Value::as_object).into_iter().flatten() {
            let mut property = property;
            for _ in 0..8 {
                match (get(property, "const"), get(property, "enum").and_then(Value::as_array)) {
                    (Some(value), _) => out.push((key, value)),
                    (_, Some(values)) if values.len() == 1 => out.push((key, &values[0])),
                    _ => match self.followed(property, at) {
                        Some(target) => {
                            property = target;
                            continue;
                        }
                        None => break,
                    },
                }
                break;
            }
            if !self.step(0, at) {
                break;
            }
        }
        for part in listed(map, "allOf") {
            out.extend(self.fixed(part, at, depth + 1));
        }
        out
    }

    /// The keys a schema accounts for in an object, for `unevaluatedProperties`; its own does not
    /// count where it is the one asking.
    fn accounted<'v>(&self, schema: &'a Value, value: &'v Value, at: &At, seen: &mut HashSet<&'v str>, depth: usize) {
        let (Some(map), Some(object)) = (schema.as_object(), value.as_object()) else {
            return;
        };
        if depth > NESTED {
            return self.leave(TOO_DEEP.into(), at);
        }
        if !self.step(object.len(), at) {
            return;
        }
        let all = || object.keys().map(String::as_str);
        if let Some(target) = self.followed(schema, at) {
            self.all_accounted(target, value, at, seen, depth + 1);
        }
        if let Some(properties) = map.get("properties").and_then(Value::as_object) {
            seen.extend(all().filter(|key| properties.contains_key(*key)));
        }
        for pattern in map
            .get("patternProperties")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(Map::keys)
        {
            // a key left untold is said already
            seen.extend(all().filter(|key| self.matches(pattern, key, at).unwrap_or(true)));
        }
        if map.contains_key("additionalProperties") {
            seen.extend(all());
        }
        for part in listed(map, "allOf") {
            self.all_accounted(part, value, at, seen, depth + 1);
        }
        for part in listed(map, "anyOf").chain(listed(map, "oneOf")) {
            if self.passes(part, value, at, depth + 1) {
                self.all_accounted(part, value, at, seen, depth + 1);
            }
        }
        if let Some(test) = map.get("if") {
            let branch = match self.passes(test, value, at, depth + 1) {
                true => {
                    self.all_accounted(test, value, at, seen, depth + 1);
                    map.get("then")
                }
                false => map.get("else"),
            };
            if let Some(branch) = branch {
                self.all_accounted(branch, value, at, seen, depth + 1);
            }
        }
    }

    fn all_accounted<'v>(
        &self,
        schema: &'a Value,
        value: &'v Value,
        at: &At,
        seen: &mut HashSet<&'v str>,
        depth: usize,
    ) {
        match (get(schema, "unevaluatedProperties"), value) {
            (Some(Value::Object(_) | Value::Bool(true)), Value::Object(object)) => {
                seen.extend(object.keys().map(String::as_str));
            }
            _ => self.accounted(schema, value, at, seen, depth),
        }
    }

    fn object(
        &self,
        schema: &'a Value,
        value: &Value,
        object: &Map<String, Value>,
        at: &At,
        out: &mut Issues,
        depth: usize,
    ) {
        let Some(map) = schema.as_object() else { return };
        let missing = |key: &Value, out: &mut Issues| {
            if let Some(key) = key.as_str().filter(|key| !object.contains_key(*key)) {
                self.say(SchemaIssueKind::Required, &at.key(key), out);
            }
        };
        for key in listed(map, "required") {
            missing(key, out);
        }
        for (key, needs) in named(map, "dependentRequired") {
            if object.contains_key(key) {
                for need in needs.as_array().into_iter().flatten() {
                    missing(need, out);
                }
            }
        }
        for (key, schema) in named(map, "dependentSchemas") {
            if object.contains_key(key) {
                self.check(schema, value, at, out, depth + 1);
            }
        }
        let properties = map.get("properties").and_then(Value::as_object);
        for (key, held) in object {
            let here = at.key(key);
            let mut known = false;
            if let Some(schema) = properties.and_then(|p| p.get(key)) {
                known = true;
                self.check(schema, held, &here, out, depth + 1);
            }
            for (pattern, schema) in named(map, "patternProperties") {
                match self.matches(pattern, key, &here) {
                    Some(false) => {}
                    Some(true) => {
                        known = true;
                        self.check(schema, held, &here, out, depth + 1);
                    }
                    // whether the key is allowed cannot be told either, which is said already
                    None => known = true,
                }
            }
            match map.get("additionalProperties") {
                Some(Value::Bool(false)) if !known => {
                    let property = key.clone();
                    self.say(SchemaIssueKind::Additional { property }, at, out);
                }
                Some(schema) if !known => self.check(schema, held, &here, out, depth + 1),
                _ => {}
            }
            if let Some(names) = map.get("propertyNames")
                && !self.passes(names, &Value::String(key.clone()), at, depth + 1)
            {
                self.other(format!("property name '{key}' is invalid"), at, out);
            }
        }
        if let Some(unevaluated) = map.get("unevaluatedProperties") {
            let mut seen = HashSet::new();
            self.accounted(schema, value, at, &mut seen, depth);
            for (key, held) in object.iter().filter(|(key, _)| !seen.contains(key.as_str())) {
                if unevaluated == &Value::Bool(false) {
                    let property = key.clone();
                    self.say(SchemaIssueKind::Additional { property }, at, out);
                } else {
                    self.check(unevaluated, held, &at.key(key), out, depth + 1);
                }
            }
        }
        let count = object.len() as u64;
        if let Some(min) = whole(map, "minProperties").filter(|min| count < *min) {
            self.other(format!("must NOT have fewer than {min} properties"), at, out);
        }
        if let Some(max) = whole(map, "maxProperties").filter(|max| count > *max) {
            self.other(format!("must NOT have more than {max} properties"), at, out);
        }
    }

    fn array(&self, map: &'a Map<String, Value>, list: &[Value], at: &At, out: &mut Issues, depth: usize) {
        // older drafts write the first items' schemas as a list under `items`
        let items = map.get("items");
        let (first, items) = match items {
            Some(Value::Array(first)) => (first.as_slice(), map.get("additionalItems")),
            _ => (
                map.get("prefixItems")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice),
                items,
            ),
        };
        for (index, (schema, item)) in first.iter().zip(list).enumerate() {
            self.check(schema, item, &at.item(index), out, depth + 1);
        }
        if let Some(items) = items {
            for (index, item) in list.iter().enumerate().skip(first.len()) {
                self.check(items, item, &at.item(index), out, depth + 1);
            }
        }
        if map
            .get("unevaluatedItems")
            .is_some_and(|rule| rule != &Value::Bool(true))
        {
            self.leave("the rule unevaluatedItems is not known to this checker".into(), at);
        }
        let len = list.len() as u64;
        if let Some(limit) = whole(map, "minItems").filter(|min| len < *min) {
            self.say(SchemaIssueKind::MinItems { limit }, at, out);
        }
        if let Some(limit) = whole(map, "maxItems").filter(|max| len > *max) {
            self.say(SchemaIssueKind::MaxItems { limit }, at, out);
        }
        if map.get("uniqueItems") == Some(&Value::Bool(true)) && self.step(list.len(), at) {
            let mut seen = HashSet::with_capacity(list.len());
            if !list.iter().all(|item| seen.insert(canonical(item))) {
                self.say(SchemaIssueKind::UniqueItems, at, out);
            }
        }
        if let Some(contains) = map.get("contains") {
            let hits = list
                .iter()
                .enumerate()
                .filter(|(index, item)| self.passes(contains, item, &at.item(*index), depth + 1))
                .count() as u64;
            let min = whole(map, "minContains").unwrap_or(1);
            if hits < min {
                self.other(format!("must contain at least {min} valid item(s)"), at, out);
            }
            if let Some(max) = whole(map, "maxContains").filter(|max| hits > *max) {
                self.other(format!("must contain at most {max} valid item(s)"), at, out);
            }
        }
    }

    fn string(&self, map: &Map<String, Value>, text: &str, at: &At, out: &mut Issues) {
        let len = || text.chars().count() as u64;
        if let Some(limit) = whole(map, "minLength").filter(|min| len() < *min) {
            self.say(SchemaIssueKind::MinLength { limit }, at, out);
        }
        if let Some(limit) = whole(map, "maxLength").filter(|max| len() > *max) {
            self.say(SchemaIssueKind::MaxLength { limit }, at, out);
        }
        if let Some(pattern) = map.get("pattern").and_then(Value::as_str)
            && self.matches(pattern, text, at) == Some(false)
        {
            let pattern = pattern.to_owned();
            self.say(SchemaIssueKind::Pattern { pattern }, at, out);
        }
        if let Some(format) = map.get("format").and_then(Value::as_str)
            && !self.rules.holds(format, text)
        {
            let words = self.rules.formats.0.get(format).and_then(|own| own.words.clone());
            let format = format.to_owned();
            self.say(SchemaIssueKind::Format { format, words }, at, out);
        }
    }

    fn number(&self, map: &Map<String, Value>, n: f64, at: &At, out: &mut Issues) {
        let limit = |key: &str| map.get(key).and_then(Value::as_f64);
        for (key, exclusive) in [("minimum", false), ("exclusiveMinimum", true)] {
            if let Some(limit) = limit(key).filter(|min| n < *min || (exclusive && n == *min)) {
                self.say(SchemaIssueKind::Minimum { limit, exclusive }, at, out);
            }
        }
        for (key, exclusive) in [("maximum", false), ("exclusiveMaximum", true)] {
            if let Some(limit) = limit(key).filter(|max| n > *max || (exclusive && n == *max)) {
                self.say(SchemaIssueKind::Maximum { limit, exclusive }, at, out);
            }
        }
        if let Some(step) = limit("multipleOf").filter(|step| *step > 0.0) {
            let times = n / step;
            if (times - times.round()).abs() > 1e-9 {
                self.other(format!("must be multiple of {step}"), at, out);
            }
        }
    }

    /// The deprecated fields a value sets, through references and `allOf` but no choice.
    fn deprecated(&self, schema: &'a Value, value: &Value, at: &At, out: &mut Issues, depth: usize) {
        let Some(map) = schema.as_object() else { return };
        if value.is_null() || value.as_str() == Some("") || depth > NESTED || !self.step(0, at) {
            return;
        }
        if map.get("deprecated") == Some(&Value::Bool(true)) {
            self.say(SchemaIssueKind::Deprecated, at, out);
        }
        if let Some(target) = self.followed(schema, at) {
            self.deprecated(target, value, at, out, depth + 1);
        }
        for part in listed(map, "allOf") {
            self.deprecated(part, value, at, out, depth + 1);
        }
        if let (Value::Array(list), Some(items)) = (value, map.get("items")) {
            for (index, item) in list.iter().enumerate() {
                self.deprecated(items, item, &at.item(index), out, depth + 1);
            }
        }
        if let Value::Object(object) = value {
            for (key, schema) in named(map, "properties") {
                if let Some(held) = object.get(key) {
                    self.deprecated(schema, held, &at.key(key), out, depth + 1);
                }
            }
        }
    }
}

/// The members of a list under a schema's key.
fn listed<'s>(map: &'s Map<String, Value>, key: &str) -> impl Iterator<Item = &'s Value> + use<'s> {
    map.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// The members of an object under a schema's key.
fn named<'s>(map: &'s Map<String, Value>, key: &str) -> impl Iterator<Item = (&'s String, &'s Value)> + use<'s> {
    map.get(key).and_then(Value::as_object).into_iter().flatten()
}

fn whole(map: &Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key)
        .and_then(Value::as_f64)
        .filter(|n| *n >= 0.0)
        .map(|n| n as u64)
}

/// A value written so that two a schema takes as one read the same: numbers by their worth, keys in
/// order.
pub(crate) fn canonical(value: &Value) -> String {
    match value {
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |n| format!("{n:?}")),
        Value::Array(list) => {
            let items: Vec<String> = list.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(map) => {
            let mut items: Vec<String> = map
                .iter()
                .map(|(key, value)| format!("{}:{}", Value::from(key.as_str()), canonical(value)))
                .collect();
            items.sort_unstable();
            format!("{{{}}}", items.join(","))
        }
        other => other.to_string(),
    }
}

/// Whether a string holds a format; `None` for a format not known here, which is passed over.
fn format_holds(format: &str, text: &str) -> Option<bool> {
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let date = |s: &str| {
        let parts: Vec<&str> = s.split('-').collect();
        parts.len() == 3 && digits(parts[0], 4) && digits(parts[1], 2) && digits(parts[2], 2) && {
            let year: u32 = parts[0].parse().unwrap_or(0);
            let month: u32 = parts[1].parse().unwrap_or(0);
            let day: u32 = parts[2].parse().unwrap_or(0);
            let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
            let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            (1..=12).contains(&month) && day >= 1 && day <= days[(month - 1) as usize]
        }
    };
    let time = |s: &str| {
        let (clock, zone) = match s.find(['Z', 'z', '+', '-']) {
            Some(i) => (&s[..i], Some(&s[i..])),
            None => (s, None),
        };
        let (clock, fraction) = clock.split_once('.').map_or((clock, None), |(a, b)| (a, Some(b)));
        let parts: Vec<&str> = clock.split(':').collect();
        let ok_clock = parts.len() == 3
            && parts.iter().all(|p| digits(p, 2))
            && parts[0].parse::<u32>().unwrap_or(99) < 24
            && parts[1].parse::<u32>().unwrap_or(99) < 60
            && parts[2].parse::<u32>().unwrap_or(99) <= 60;
        let ok_fraction = fraction.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()));
        let ok_zone = zone.is_some_and(|z| {
            z.eq_ignore_ascii_case("z") || {
                let rest = &z[1..];
                rest.is_ascii()
                    && rest.len() == 5
                    && digits(&rest[..2], 2)
                    && &rest[2..3] == ":"
                    && digits(&rest[3..], 2)
            }
        });
        ok_clock && ok_fraction && ok_zone
    };
    Some(match format {
        "date" => date(text),
        "time" => time(text),
        "date-time" => text
            .split_once(['T', 't', ' '])
            .is_some_and(|(d, t)| date(d) && time(t)),
        "email" => text.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !text.contains(char::is_whitespace)
        }),
        "uri" | "url" | "iri" => text.split_once(':').is_some_and(|(scheme, rest)| {
            scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                && !rest.is_empty()
                && !text.contains(char::is_whitespace)
        }),
        "uri-reference" | "iri-reference" | "uri-template" => !text.contains(char::is_whitespace),
        "uuid" => {
            let parts: Vec<&str> = text.split('-').collect();
            parts.len() == 5
                && [8, 4, 4, 4, 12]
                    .iter()
                    .zip(&parts)
                    .all(|(n, p)| p.len() == *n && p.bytes().all(|b| b.is_ascii_hexdigit()))
        }
        "ipv4" => {
            let parts: Vec<&str> = text.split('.').collect();
            parts.len() == 4
                && parts.iter().all(|p| {
                    !p.is_empty()
                        && p.len() <= 3
                        && p.bytes().all(|b| b.is_ascii_digit())
                        && p.parse::<u32>().unwrap_or(999) <= 255
                })
        }
        "ipv6" => text.parse::<std::net::Ipv6Addr>().is_ok(),
        "hostname" | "idn-hostname" => {
            !text.is_empty()
                && text.len() <= 253
                && text.split('.').all(|l| {
                    !l.is_empty()
                        && l.len() <= 63
                        && !l.starts_with('-')
                        && !l.ends_with('-')
                        && l.chars().all(|c| c.is_alphanumeric() || c == '-')
                })
        }
        "regex" => Regex::new(text, false).is_some(),
        "json-pointer" => text.is_empty() || text.starts_with('/'),
        "duration" => text.starts_with('P') && text.len() > 1,
        _ => return None,
    })
}

/// A value as a schema writes it: strings quoted, everything else as JSON.
pub(crate) fn literal(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// The catalog's message under an id with its arguments filled in.
pub(crate) type Say<'a> = &'a dyn Fn(&str, &[(&str, Arg)]) -> String;

/// The words with a capital first.
pub(crate) fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// An issue in a few words, as the editor says it.
fn say(issue: &SchemaIssue, words: Say) -> String {
    use SchemaIssueKind::*;
    let text = |id: &str, name: &str, value: &str| words(id, &[(name, value.into())]);
    let number = |id: &str, name: &str, value: f64| words(id, &[(name, value.into())]);
    match &issue.kind {
        Required => {
            let property = path_of(&issue.at).pop().unwrap_or_default();
            text("schema.required", "property", &property)
        }
        Additional { property } => text("schema.additional", "property", property),
        Type { expected } => text("schema.type", "expected", expected),
        Enum { values } => {
            let list = values.iter().map(literal).collect::<Vec<_>>().join(", ");
            text("schema.enum", "values", &list)
        }
        Const { value } => text("schema.const", "value", &literal(value)),
        Minimum { limit, exclusive } => {
            let id = match exclusive {
                true => "schema.exclusiveMinimum",
                false => "schema.minimum",
            };
            number(id, "limit", *limit)
        }
        Maximum { limit, exclusive } => {
            let id = match exclusive {
                true => "schema.exclusiveMaximum",
                false => "schema.maximum",
            };
            number(id, "limit", *limit)
        }
        MinLength { limit } => number("schema.minLength", "count", *limit as f64),
        MaxLength { limit } => number("schema.maxLength", "count", *limit as f64),
        Pattern { pattern } => text("schema.pattern", "pattern", pattern),
        Format { words: Some(own), .. } => own.to_string(),
        Format { format, .. } => text("schema.format", "format", format),
        MinItems { limit } => number("schema.minItems", "count", *limit as f64),
        MaxItems { limit } => number("schema.maxItems", "count", *limit as f64),
        UniqueItems => words("schema.uniqueItems", &[]),
        Deprecated => words("schema.deprecatedKey", &[]),
        Unchecked { reason } => text("schema.unchecked", "reason", reason),
        Other { message } => text("schema.other", "message", &sentence(message)),
    }
}

// --- Placing ----------------------------------------------------------------------------------

/// A schema's finding placed on the text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Finding {
    pub from: usize,
    pub to: usize,
    pub tone: MarkTone,
    pub message: String,
    /// The place of the value it is about; none for a syntax error.
    pub at: Option<String>,
}

/// The place around one, none around the root.
fn around(at: &str) -> Option<&str> {
    at.rfind('/').map(|end| &at[..end])
}

/// Where an issue sits: the value it names when that is one line, else its key, else the first
/// line of the nearest value written above it.
fn place(issue: &SchemaIssue, spans: &Spans, text: &str) -> (usize, usize) {
    let target = match &issue.kind {
        SchemaIssueKind::Additional { property } => child(&issue.at, property),
        SchemaIssueKind::Required => around(&issue.at).unwrap_or_default().to_owned(),
        _ => issue.at.clone(),
    };
    let whole = !matches!(
        issue.kind,
        SchemaIssueKind::Additional { .. } | SchemaIssueKind::Required
    );
    let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |end| at + end);
    let mut at = Some(target.as_str());
    while let Some(here) = at {
        if let Some(span) = spans.get(here) {
            let end = line_end(span.from);
            if whole && here == target && span.to <= end && !text[span.from..].starts_with(['[', '{']) {
                return (span.from, span.to);
            }
            return span.key.unwrap_or((span.from, span.to.min(end)));
        }
        at = around(here);
    }
    (0, line_end(0))
}

/// Where the value at a place is written, its key included.
pub(crate) fn path_range(read: &ReadDocument, at: &str) -> Option<(usize, usize)> {
    let span = read.spans.get(at)?;
    Some((span.key.map_or(span.from, |key| key.0), span.to))
}

/// Whether a value the app checks itself holds a place, or one around it does.
pub(crate) fn left_to_app(value: &Value, at: &str, deferred: &dyn Fn(&Value) -> bool) -> bool {
    let path = path_of(at);
    (0..=path.len()).any(|depth| value_at(value, &path[..depth]).is_some_and(deferred))
}

/// What a schema finds wrong with a document, placed on its text: the syntax error where the
/// text stops being the language, else each issue, each document of a stream on its own.
pub(crate) fn findings(
    text: &str,
    read: &ReadDocument,
    schema: &Value,
    language: &str,
    rules: &Rules,
    words: Say,
    deferred: Option<&dyn Fn(&Value) -> bool>,
) -> Vec<Finding> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    if let Some((from, to)) = read.broken {
        return vec![Finding {
            from,
            to,
            tone: MarkTone::Error,
            message: words("schema.syntax", &[("language", language.into())]),
            at: None,
        }];
    }
    let mut out = Vec::new();
    for (value, spans) in read.each() {
        for issue in validate(schema, value, rules) {
            if deferred.is_some_and(|deferred| left_to_app(value, &issue.at, deferred)) {
                continue;
            }
            let (from, to) = place(&issue, spans, text);
            out.push(Finding {
                from,
                to,
                tone: issue.tone.into(),
                message: say(&issue, words),
                at: Some(match &issue.kind {
                    SchemaIssueKind::Additional { property } => child(&issue.at, property),
                    _ => issue.at,
                }),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::document::{YamlVersion, read_json, read_yaml};
    use super::*;

    fn english(id: &str, args: &[(&str, crate::Arg)]) -> String {
        crate::words::fill(&crate::words::english()[id], args)
    }

    fn pipeline() -> Value {
        json!({
            "type": "object",
            "required": ["name", "steps"],
            "additionalProperties": false,
            "properties": {
                "name": {"type": "string", "pattern": "^[a-z][a-z0-9-]*$", "description": "The pipeline's name."},
                "schedule": {"type": "string", "pattern": "^\\S+( \\S+){4}$"},
                "project": {"enum": ["harbor", "juniper", "larkspur"]},
                "steps": {"type": "array", "minItems": 1, "items": {"$ref": "#/$defs/step"}}
            },
            "$defs": {
                "step": {
                    "type": "object",
                    "required": ["id", "kind"],
                    "additionalProperties": false,
                    "properties": {
                        "id": {"type": "string"},
                        "kind": {"enum": ["fetch", "upload"]},
                        "retries": {"type": "integer", "minimum": 0, "maximum": 5, "default": 0},
                        "old": {"type": "string", "deprecated": true}
                    }
                }
            }
        })
    }

    fn messages(text: &str, yaml: bool) -> Vec<(String, String)> {
        let read = if yaml {
            read_yaml(text, YamlVersion::V1_2)
        } else {
            read_json(text)
        };
        findings(
            text,
            &read,
            &pipeline(),
            if yaml { "yaml" } else { "json" },
            &Rules::default(),
            &english,
            None,
        )
        .into_iter()
        .map(|f| (text[f.from..f.to].to_owned(), f.message))
        .collect()
    }

    #[test]
    fn a_valid_document_has_no_problems() {
        assert!(
            messages(
                r#"{"name": "nightly-export", "steps": [{"id": "fetch", "kind": "fetch"}]}"#,
                false
            )
            .is_empty()
        );
        assert!(messages("name: nightly-export\nsteps:\n  - id: fetch\n    kind: fetch\n", true).is_empty());
    }

    #[test]
    fn json_problems_sit_on_their_values_and_keys() {
        let found = messages(
            r#"{"name": "Nightly", "project": "tidal", "retries": 1, "steps": [{"id": "fetch", "kind": "fetch", "retries": 9}]}"#,
            false,
        );
        assert!(
            found.contains(&("\"Nightly\"".into(), "Must match ^[a-z][a-z0-9-]*$".into())),
            "{found:?}"
        );
        assert!(found.contains(&(
            "\"tidal\"".into(),
            "Expected one of \"harbor\", \"juniper\", \"larkspur\"".into()
        )));
        assert!(found.contains(&("\"retries\"".into(), "retries is not a known property".into())));
        assert!(found.contains(&("9".into(), "Must be at most 5".into())));
    }

    #[test]
    fn yaml_problems_name_what_is_missing_and_wrong() {
        let found = messages(
            "name: nightly-export\nsteps:\n  - id: fetch\n    old: x\n  - kind: upload\n    id: 3\n",
            true,
        );
        assert!(found.contains(&("3".into(), "Expected a string".into())), "{found:?}");
        assert!(found.contains(&("id: fetch".into(), "Missing the property kind".into())));
        assert!(
            found
                .iter()
                .any(|(_, m)| m == "Deprecated: still accepted, and may be removed in a later version")
        );
        let empty = messages("name: x\nsteps: []\n", true);
        assert!(
            empty.contains(&("steps".into(), "Needs at least 1 item".into())),
            "{empty:?}"
        );
        let missing = messages("name: x\n", true);
        assert!(missing.iter().any(|(_, m)| m == "Missing the property steps"));
    }

    #[test]
    fn broken_text_is_one_syntax_problem() {
        let found = messages("{\"name\": }", false);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "Not valid JSON");
    }

    #[test]
    fn a_choice_reports_the_branch_that_fits() {
        let schema = json!({
            "oneOf": [
                {"type": "object", "properties": {"kind": {"const": "fetch"}, "url": {"type": "string"}}, "required": ["kind", "url"]},
                {"type": "object", "properties": {"kind": {"const": "upload"}, "bucket": {"type": "string"}}, "required": ["kind", "bucket"]}
            ]
        });
        let issues = validate(&schema, &json!({"kind": "upload"}), &Rules::default());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, SchemaIssueKind::Required);
        assert_eq!(issues[0].at, "/bucket");
        let wrong = validate(&schema, &json!({"kind": "notify"}), &Rules::default());
        assert_eq!(
            wrong[0].kind,
            SchemaIssueKind::Enum {
                values: vec![json!("fetch"), json!("upload")]
            }
        );
    }

    fn issues(schema: Value, value: Value) -> Vec<(String, SchemaIssueKind)> {
        let found = validate(&schema, &value, &Rules::default());
        found.into_iter().map(|issue| (issue.at, issue.kind)).collect()
    }

    fn typed(expected: &str) -> SchemaIssueKind {
        SchemaIssueKind::Type {
            expected: expected.into(),
        }
    }

    #[test]
    fn a_type_that_may_be_null_is_asked_for_by_its_other_name() {
        let wrong = |schema: Value| issues(schema, json!("abc"));
        assert_eq!(
            wrong(json!({"type": ["null", "integer"]})),
            [("".into(), typed("integer"))]
        );
        assert_eq!(wrong(json!({"type": "null"})), [("".into(), typed("null"))]);
        let choice = json!({"anyOf": [{"type": "null"}, {"type": "integer"}]});
        assert_eq!(wrong(choice), [("".into(), typed("integer"))]);
        assert!(issues(json!({"type": ["null", "integer"]}), Value::Null).is_empty());
    }

    #[test]
    fn what_cannot_be_checked_is_said() {
        let said = |schema: Value, value: Value| {
            let rules = Rules::default();
            let at_all = rules.fault(&schema);
            let found = validate(&schema, &value, &rules);
            let reason = found.into_iter().find_map(|issue| match issue.kind {
                SchemaIssueKind::Unchecked { reason } => Some(reason),
                _ => None,
            });
            assert!(at_all.is_none() || at_all == reason, "{at_all:?} {reason:?}");
            reason.unwrap_or_default()
        };
        assert!(said(json!({"$ref": "#/$defs/gone"}), json!(1)).contains("#/$defs/gone leads nowhere"));
        assert!(said(json!({"not": {"$ref": "elsewhere.json"}}), json!(1)).contains("elsewhere.json"));
        assert!(said(json!({"type": "strnig"}), json!("a")).contains("strnig"));
        assert!(said(json!({"patternProperties": {"(?=a)": false}}), json!({"b": 1})).contains("(?=a)"));
        assert!(said(json!({"$ref": "#"}), json!(1)).contains("deep"));
        let doubled = json!({"$defs": {"a": {"anyOf": [{"$ref": "#/$defs/b"}, {"$ref": "#/$defs/b"}]},
            "b": {"allOf": [{"$ref": "#/$defs/a"}, {"$ref": "#/$defs/a"}]}}, "$ref": "#/$defs/a"});
        assert!(!said(doubled, json!(1)).is_empty());
        assert_eq!(
            said(
                json!({"properties": {"type": {"default": {"pattern": "(?=a)"}}}}),
                json!({"type": 1})
            ),
            ""
        );
    }

    #[test]
    fn a_reference_finds_a_schema_by_its_id() {
        let schema = json!({
            "$id": "https://example.org/job.json",
            "$ref": "step.json#/$defs/name",
            "$defs": {"step": {"$id": "step.json", "$defs": {"name": {"type": "string"}}}}
        });
        assert_eq!(issues(schema, json!(1)), [("".into(), typed("string"))]);
        let own = json!({"$id": "job.json", "properties": {"at": {"$ref": "job.json#/$defs/at"}}, "$defs": {"at": {"type": "integer"}}});
        assert_eq!(issues(own, json!({"at": "x"})), [("/at".into(), typed("integer"))]);
    }

    #[test]
    fn a_schema_checked_against_its_own_language_passes() {
        let language: Value =
            serde_json::from_str(include_str!("../../../../tokens/json-schema-2020-12.json")).unwrap();
        assert_eq!(Rules::default().fault(&language), None);
        assert_eq!(issues(language.clone(), pipeline()), []);
        let wrong = issues(language, json!({"properties": {"a": {"minimum": "x"}}}));
        assert_eq!(wrong, [("/properties/a/minimum".into(), typed("number"))]);
    }

    #[test]
    fn a_time_with_letters_in_its_zone_is_wrong_and_no_more() {
        for text in ["10:00:00+1é12", "10:00:00é", "10:00:00+é1:0"] {
            assert_eq!(format_holds("time", text), Some(false), "{text}");
        }
        assert_eq!(format_holds("time", "10:00:00+01:00"), Some(true));
    }

    #[test]
    fn unevaluated_properties_count_what_the_rest_accounts_for() {
        let schema = json!({
            "allOf": [{"properties": {"a": true}}, {"patternProperties": {"^x-": true}}],
            "anyOf": [{"properties": {"b": {"type": "string"}}, "required": ["b"]}, true],
            "unevaluatedProperties": false
        });
        let found = issues(schema, json!({"a": 1, "x-b": 1, "b": "", "c": 1}));
        assert_eq!(
            found,
            [("".into(), SchemaIssueKind::Additional { property: "c".into() })]
        );
    }

    #[test]
    fn items_are_the_same_by_their_worth() {
        let unique = json!({"uniqueItems": true});
        assert_eq!(
            issues(unique.clone(), json!([{"a": 1, "b": 2}, {"b": 2.0, "a": 1}])).len(),
            1
        );
        assert!(issues(unique, json!([1, "1", true, null, [1], {"a": 1}])).is_empty());
    }

    #[test]
    fn an_app_s_own_format_is_checked_and_says_its_words() {
        let mut rules = Rules::default();
        let short = SchemaFormat::new(|text| text.ends_with('s')).words("Expected a duration such as 30s");
        rules.formats.0.insert("humane-duration".into(), short);
        let schema = json!({"format": "humane-duration"});
        assert!(validate(&schema, &json!("30s"), &rules).is_empty());
        let found = validate(&schema, &json!("5 minutter"), &rules);
        assert_eq!(
            found.iter().map(|issue| say(issue, &english)).collect::<Vec<_>>(),
            ["Expected a duration such as 30s"]
        );
        assert!(validate(&schema, &json!("5 minutter"), &Rules::default()).is_empty());
    }
}

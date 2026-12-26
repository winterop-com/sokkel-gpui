//! The issues that a schema finds in the value of a form, after sokkel-ui's `schema/validate.ts`, `schema/issues.ts`
//! and `schema/issue-words.ts`. They come from the checker of the code editor. Each issue is at its path, in words, and
//! has a correction if there is a clear one.

use std::collections::HashSet;

use gpui::App;
use serde_json::Value;

use super::read::{field_schema, schema_at, text, types};
use crate::widgets::chat::code::check::{ISSUES, Rules, Say, canonical, left_to_app, literal, sentence, validate};
use crate::widgets::chat::code::document::{child, path_of};
use crate::widgets::chat::code::schema::{get, value_at};
use crate::{Arg, IssueTone, SchemaIssue, SchemaIssueKind};

/// An issue in words: the message, and what to do when the message alone does not say it.
/// `schema` is the field's own.
pub(crate) fn say_issue(issue: &SchemaIssue, schema: &Value, words: Say) -> (String, Option<String>) {
    let said = |id: &str| words(&format!("schemaIssue.{id}"), &[]);
    let with = |id: &str, args: &[(&str, Arg)]| (words(&format!("schemaIssue.{id}"), args), None);
    let detailed = |id: &str| (said(id), Some(said(&format!("{id}Detail"))));
    let counted = |id: &str, count: u64| with(id, &[("count", (count as f64).into())]);
    match &issue.kind {
        SchemaIssueKind::Required if get(schema, "enum").is_some() => (said("choose"), None),
        SchemaIssueKind::Required => (said("enter"), None),
        SchemaIssueKind::Type { expected } => match expected.as_str() {
            "integer" => (said("wholeNumber"), None),
            "number" => (said("number"), None),
            other => with("type", &[("type", other.into())]),
        },
        SchemaIssueKind::Enum { values } => {
            let values: Vec<_> = values.iter().map(literal).collect();
            (said("oneOf"), Some(values.join(", ")))
        }
        SchemaIssueKind::Const { value } => with("must", &[("value", literal(value).into())]),
        SchemaIssueKind::Minimum { limit, exclusive } => with(
            if *exclusive { "moreThan" } else { "atLeast" },
            &[("limit", (*limit).into())],
        ),
        SchemaIssueKind::Maximum { limit, exclusive } => with(
            if *exclusive { "lessThan" } else { "atMost" },
            &[("limit", (*limit).into())],
        ),
        SchemaIssueKind::MinLength { limit } => counted("minLength", *limit),
        SchemaIssueKind::MaxLength { limit } => counted("maxLength", *limit),
        SchemaIssueKind::Pattern { pattern } => {
            let detail = match text(schema, "description") {
                Some(description) => description.to_owned(),
                None => words("schemaIssue.patternDetail", &[("pattern", pattern.as_str().into())]),
            };
            (said("pattern"), Some(detail))
        }
        SchemaIssueKind::Format { words: Some(own), .. } => (own.to_string(), None),
        SchemaIssueKind::Format { format, .. } => match format.as_str() {
            "uri" | "url" => detailed("address"),
            "date-time" => detailed("dateTime"),
            "email" | "date" | "time" | "uuid" | "hostname" | "ipv4" => detailed(format),
            other => with("format", &[("format", other.into())]),
        },
        SchemaIssueKind::MinItems { limit } => counted("minItems", *limit),
        SchemaIssueKind::MaxItems { limit } => counted("maxItems", *limit),
        SchemaIssueKind::UniqueItems => (said("unique"), None),
        SchemaIssueKind::Deprecated => detailed("deprecated"),
        SchemaIssueKind::Additional { property } => with("additional", &[("property", property.as_str().into())]),
        SchemaIssueKind::Unchecked { reason } => (said("unchecked"), Some(format!("{}.", sentence(reason)))),
        SchemaIssueKind::Other { message } => (sentence(message), None),
    }
}

/// A value that matches the pattern, made from the given one by the usual repairs, when one does.
fn repair(value: &str, pattern: &str, rules: &Rules) -> Option<String> {
    let trimmed = value.trim();
    let mut slug = String::new();
    for c in trimmed.to_lowercase().chars() {
        let c = if c.is_whitespace() || c == '_' { '-' } else { c };
        if c.is_ascii_lowercase() || c.is_ascii_digit() || (c == '-' && !slug.ends_with('-')) {
            slug.push(c);
        }
    }
    let slug = slug.trim_matches('-').to_owned();
    let parts: Vec<&str> = slug.split('-').collect();
    let lead = parts
        .iter()
        .position(|p| p.starts_with(|c: char| c.is_ascii_lowercase()));
    let rotated = match lead {
        Some(lead) if lead > 0 => [&parts[lead..], &parts[..lead]].concat().join("-"),
        _ => slug.clone(),
    };
    let unled = slug.trim_start_matches(|c: char| !c.is_ascii_lowercase()).to_owned();
    [trimmed.to_owned(), trimmed.to_lowercase(), slug, rotated, unled]
        .into_iter()
        .find(|candidate| !candidate.is_empty() && candidate != value && rules.matches(pattern, candidate) == Ok(true))
}

/// The places of a list's empty items, which the web's form reads as unset.
fn empty_items(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::Array(list) => {
            for (index, item) in list.iter().enumerate() {
                let at = format!("{at}/{index}");
                if item.is_null() || item.as_str() == Some("") {
                    out.push(at);
                } else {
                    empty_items(item, &at, out);
                }
            }
        }
        Value::Object(map) => {
            for (key, one) in map {
                empty_items(one, &child(at, key), out);
            }
        }
        _ => {}
    }
}

/// All the issues that a schema finds in a value, as a form shows them, each at its place. The deprecated fields that
/// have a value are also here, as warnings.
///
/// An empty string counts as absent, because a form leaves it in a field that the user cleared. An empty item of a list
/// counts as missing. Each issue has a correction if there is a clear one from the value and the rule. A schema that
/// cannot be checked gives one issue at the root, for any value.
pub fn schema_issues(schema: &Value, value: &Value, cx: &App) -> Vec<SchemaIssue> {
    let rules = Rules::new(cx);
    match rules.fault(schema) {
        Some(reason) => vec![SchemaIssue::unchecked(reason)],
        None => found_in(schema, value, &rules),
    }
}

/// The issues of a value whose schema has no fault.
pub(crate) fn found_in(schema: &Value, value: &Value, rules: &Rules) -> Vec<SchemaIssue> {
    let found = validate(schema, value, rules);
    if let Some(reason) = found.iter().find_map(|issue| match &issue.kind {
        SchemaIssueKind::Unchecked { reason } => Some(reason.clone()),
        _ => None,
    }) {
        return vec![SchemaIssue::unchecked(reason)];
    }
    let mut empties = Vec::new();
    empty_items(value, "", &mut empties);
    // an item left unset (null) is empty only where its schema refuses null
    let wrong: HashSet<&str> = found.iter().map(|issue| issue.at.as_str()).collect();
    empties.retain(|at| wrong.contains(at.as_str()) || value_at(value, &path_of(at)).is_some_and(|v| !v.is_null()));
    let unset: HashSet<&str> = empties.iter().map(String::as_str).collect();
    let mut out: Vec<SchemaIssue> = Vec::new();
    for mut issue in found {
        if unset.contains(issue.at.as_str()) {
            continue;
        }
        let path = path_of(&issue.at);
        let at = value_at(value, &path);
        if matches!(issue.kind, SchemaIssueKind::Type { .. }) && at.is_none() {
            issue.kind = SchemaIssueKind::Required;
        }
        issue.fix = fix(&issue.kind, at, rules);
        out.push(issue);
    }
    // an empty item of a list whose items have a type is one with nothing in it
    for at in empties.into_iter().take(ISSUES) {
        let item = schema_at(schema, &path_of(&at), schema);
        if !types(&item).0.is_empty() || get(&item, "enum").is_some() {
            out.push(SchemaIssue {
                kind: SchemaIssueKind::Required,
                at,
                tone: IssueTone::Critical,
                fix: None,
            });
        }
    }
    out
}

/// A value that satisfies a rule, when one is plain from the value that breaks it.
fn fix(kind: &SchemaIssueKind, at: Option<&Value>, rules: &Rules) -> Option<Value> {
    let written = at.and_then(Value::as_str);
    Some(match kind {
        SchemaIssueKind::Type { expected } if expected == "integer" => {
            let read = match written {
                Some(text) => text.trim().parse::<f64>().ok(),
                None => at.and_then(Value::as_f64),
            };
            Value::from(read.filter(|n| n.is_finite())?.round() as i64)
        }
        SchemaIssueKind::Const { value } => value.clone(),
        SchemaIssueKind::Minimum {
            limit,
            exclusive: false,
        }
        | SchemaIssueKind::Maximum {
            limit,
            exclusive: false,
        } => super::read::number_value(*limit),
        SchemaIssueKind::MaxLength { limit } => written?.chars().take(*limit as usize).collect::<String>().into(),
        SchemaIssueKind::Pattern { pattern } => repair(written?, pattern, rules)?.into(),
        SchemaIssueKind::Format { format, .. } if format == "uri" || format == "url" => {
            // a bare host, such as example.org/hooks, is an address once it says https://
            let written = written?.trim();
            let (head, rest) = written.split_once('.')?;
            let bare = !head.is_empty() && !head.contains(['/', ':']) && !rest.is_empty();
            if !bare || written.contains(char::is_whitespace) {
                return None;
            }
            format!("https://{written}").into()
        }
        SchemaIssueKind::MaxItems { limit } => at?.as_array()?.iter().take(*limit as usize).cloned().collect(),
        SchemaIssueKind::UniqueItems => {
            let mut seen = HashSet::new();
            let items = at?.as_array()?.iter();
            items.filter(|item| seen.insert(canonical(item))).cloned().collect()
        }
        _ => return None,
    })
}

/// The issues a check found, without those about a value `deferred` leaves unchecked or anything
/// inside one: a field holding `${steps.fetch.rows}` where a number goes is not an error, as it is
/// filled in later.
pub(crate) fn without_deferred(
    issues: Vec<SchemaIssue>,
    document: &Value,
    deferred: Option<&dyn Fn(&Value) -> bool>,
) -> Vec<SchemaIssue> {
    let Some(deferred) = deferred else {
        return issues;
    };
    let mut issues = issues;
    issues.retain(|issue| !left_to_app(document, &issue.at, deferred));
    issues
}

/// The field schema an issue is said against.
pub(crate) fn issue_schema(schema: &Value, issue: &SchemaIssue) -> Value {
    field_schema(&schema_at(schema, &path_of(&issue.at), schema), schema)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::words::{english, fill};

    fn schema_issues(schema: &Value, value: &Value) -> Vec<SchemaIssue> {
        let rules = Rules::default();
        match rules.fault(schema) {
            Some(reason) => vec![SchemaIssue::unchecked(reason)],
            None => found_in(schema, value, &rules),
        }
    }

    fn say(schema: &Value, issue: &SchemaIssue) -> (String, Option<String>) {
        let words = |id: &str, args: &[(&str, Arg)]| fill(&english()[id], args);
        say_issue(issue, &issue_schema(schema, issue), &words)
    }

    fn texts(schema: &Value, value: &Value) -> Vec<String> {
        let issues = schema_issues(schema, value);
        issues.iter().map(|issue| say(schema, issue).0).collect()
    }

    /// A value holding a live reference: `${...}` not escaped as `$${...}`.
    fn live(value: &Value) -> bool {
        value.as_str().is_some_and(|s| {
            let b = s.as_bytes();
            (0..b.len().saturating_sub(1)).any(|i| b[i] == b'$' && b[i + 1] == b'{' && (i == 0 || b[i - 1] != b'$'))
        })
    }

    fn at(at: &str, message: &str) -> SchemaIssue {
        SchemaIssue {
            kind: SchemaIssueKind::Other {
                message: message.into(),
            },
            at: at.into(),
            tone: IssueTone::Critical,
            fix: None,
        }
    }

    #[test]
    fn values_left_unchecked_drop_their_issues_and_keep_the_rest() {
        let issues = vec![
            at("/retries", "Expected an integer"),
            at("/config/rows/0", "Expected a number"),
            at("/code", "Must match ^[a-z]"),
        ];
        let document =
            json!({"retries": "${steps.fetch.retries}", "config": {"rows": "${steps.fetch.rows}"}, "code": "Nightly"});
        let kept = without_deferred(issues.clone(), &document, Some(&live));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].at, "/code");
        let escaped = without_deferred(issues.clone(), &json!({"retries": "$${not}"}), Some(&live));
        assert!(escaped.iter().any(|i| i.at == "/retries"));
        assert_eq!(without_deferred(issues, &json!({}), None).len(), 3);
    }

    #[test]
    fn issues_are_said_as_the_web_says_them() {
        let schema = json!({
            "type": "object",
            "required": ["code", "kind"],
            "properties": {
                "code": {"type": "string"},
                "kind": {"enum": ["fetch", "upload"]},
                "retries": {"type": "integer", "minimum": 0, "maximum": 5},
                "name": {"type": "string", "pattern": "^[a-z][a-z0-9-]*$", "description": "Lowercase with dashes."},
                "email": {"type": "string", "format": "email"},
                "url": {"type": "string", "format": "uri"},
                "tags": {"type": "array", "minItems": 2, "uniqueItems": true, "items": {"type": "string"}}
            }
        });
        let value = json!({
            "retries": 9,
            "name": "Nightly Export",
            "email": "ada",
            "url": "example.org/hooks",
            "tags": ["a", "a"]
        });
        let said = texts(&schema, &value);
        for text in [
            "Enter a value",
            "Choose a value",
            "Must be at most 5",
            "Not in the expected form",
            "Enter an email address",
            "Enter a full address",
            "Each value only once",
        ] {
            assert!(said.contains(&text.to_owned()), "{text} in {said:?}");
        }
        let issues = schema_issues(&schema, &value);
        let fix =
            |kind: fn(&SchemaIssueKind) -> bool| issues.iter().find(|i| kind(&i.kind)).and_then(|i| i.fix.clone());
        assert_eq!(fix(|k| matches!(k, SchemaIssueKind::Maximum { .. })), Some(json!(5)));
        assert_eq!(
            fix(|k| matches!(k, SchemaIssueKind::Pattern { .. })),
            Some(json!("nightly-export"))
        );
        assert_eq!(
            fix(|k| matches!(k, SchemaIssueKind::Format { format, .. } if format == "uri")),
            Some(json!("https://example.org/hooks"))
        );
        assert_eq!(fix(|k| matches!(k, SchemaIssueKind::UniqueItems)), Some(json!(["a"])));
        let pattern = issues
            .iter()
            .find(|i| matches!(i.kind, SchemaIssueKind::Pattern { .. }))
            .unwrap();
        assert_eq!(say(&schema, pattern).1.as_deref(), Some("Lowercase with dashes."));
    }

    #[test]
    fn a_pattern_the_engine_cannot_read_leaves_the_value_unchecked() {
        let schema = json!({
            "type": "object",
            "required": ["code"],
            "properties": {
                "code": {"type": "string"},
                "name": {"type": "string", "pattern": "^(?!tmp-)[a-z-]+$"}
            }
        });
        // whatever the value, even one that would pass, the form fails closed at the root
        for value in [
            json!({"name": "nightly-export"}),
            json!({}),
            json!({"code": "a", "name": "tmp-a"}),
        ] {
            let issues = schema_issues(&schema, &value);
            assert_eq!(issues.len(), 1, "{value}");
            assert!(issues[0].at.is_empty());
            assert_eq!(issues[0].tone, IssueTone::Critical);
            let (text, detail) = say(&schema, &issues[0]);
            assert_eq!(text, "The values cannot be checked, so the form cannot be sent");
            assert_eq!(
                detail.as_deref(),
                Some("The pattern ^(?!tmp-)[a-z-]+$ cannot be read by this checker.")
            );
        }
        // a pattern among a property's values is a value, not a rule
        let valued =
            json!({"type": "object", "properties": {"rule": {"type": "object", "default": {"pattern": "(?<=a)"}}}});
        assert!(schema_issues(&valued, &json!({})).is_empty());
    }

    #[test]
    fn an_empty_item_of_a_list_is_said_to_be_missing() {
        let schema = json!({"type": "object", "properties": {"tags": {"type": "array", "items": {"type": "string"}}}});
        let issues = schema_issues(&schema, &json!({"tags": ["nightly", ""]}));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, SchemaIssueKind::Required);
        assert_eq!(issues[0].at, "/tags/1");
    }

    #[test]
    fn a_choice_of_scalar_types_passes_what_it_reads() {
        let schema = json!({
            "type": "object",
            "properties": {"buffer": {"title": "Buffer", "anyOf": [{"type": "string", "pattern": "^\\d+KB$"}, {"type": "integer"}]}}
        });
        let allowed = vec!["string".to_owned(), "integer".to_owned()];
        for typed in ["16384", "16KB"] {
            let value = json!({"buffer": super::super::read::read_scalar(typed, &allowed)});
            assert!(schema_issues(&schema, &value).is_empty(), "{typed}");
        }
    }

    #[test]
    fn lists_and_maps_of_booleans_pass_the_schema() {
        let schema = json!({
            "type": "object",
            "properties": {
                "flags": {"type": "array", "items": {"type": "boolean"}},
                "features": {"type": "object", "additionalProperties": {"type": "boolean"}}
            }
        });
        assert!(schema_issues(&schema, &json!({"flags": [true, false], "features": {"digest": true}})).is_empty());
    }
}

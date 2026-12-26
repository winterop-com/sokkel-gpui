//! The words that an editor suggests at the caret, and the filter for those that match the typed text. The words come
//! from the names for a link, the app, the language and the schema.

use std::rc::Rc;

use gpui::SharedString;
use serde_json::Value;

use super::super::code::check::Say;
use super::super::code::edit::{self, Offsets};
use super::super::code::{CodeLanguage, CodeToken, complete, highlight};
use crate::wiki_links::wiki_link_query;

/// The kind of a suggested word. Its icon shows the kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    #[default]
    Text,
    Function,
    Keyword,
    Variable,
    Property,
    Constant,
    Type,
    /// One of a set of values.
    Enum,
    Link,
}

/// A word that the editor suggests while the user types.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeCompletion {
    pub label: SharedString,
    pub kind: CompletionKind,
    /// A few words beside the label, such as a signature.
    pub detail: Option<SharedString>,
    /// The description of the word, shown beside the list.
    pub info: Option<SharedString>,
    /// The text to insert, if it is not the label.
    pub apply: Option<SharedString>,
}

impl CodeCompletion {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    pub fn kind(mut self, kind: CompletionKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn info(mut self, info: impl Into<SharedString>) -> Self {
        self.info = Some(info.into());
        self
    }

    pub fn apply(mut self, text: impl Into<SharedString>) -> Self {
        self.apply = Some(text.into());
        self
    }
}

impl<S: Into<SharedString>> From<S> for CodeCompletion {
    fn from(label: S) -> Self {
        Self::new(label)
    }
}

/// The app's words for the word typed and what stands before it on its line.
pub(super) type Complete = Rc<dyn Fn(&str, &str) -> Vec<CodeCompletion>>;

/// One word offered, and what choosing it does.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub word: CodeCompletion,
    pub deprecated: bool,
    pub insert: String,
    /// Offsets into `insert` selected once it is in.
    pub select: (usize, usize),
    /// A snippet's fields as offsets into `insert`, Tab going from one to the next.
    pub fields: Vec<(usize, usize)>,
    /// Inside a JSON string an option replaces the whole string, its quotes included.
    pub quoted: bool,
    /// How long the name is where the word is a key, its value after it.
    pub name: Option<usize>,
    boost: i32,
}

impl Item {
    fn of(word: CodeCompletion) -> Self {
        let insert = word.apply.clone().unwrap_or_else(|| word.label.clone()).to_string();
        let len = insert.len();
        Self {
            word,
            deprecated: false,
            insert,
            select: (len, len),
            fields: Vec::new(),
            quoted: false,
            name: None,
            boost: 0,
        }
    }

    /// Puts in the key alone, for one whose value is there already.
    pub fn keep_name(&mut self) {
        if let Some(name) = self.name {
            self.insert.truncate(name);
            self.select = (name, name);
            self.fields.clear();
        }
    }
}

/// The range a word chosen at the caret takes the place of, and whether that is a key with its value
/// after it. A JSON string is replaced whole, to its closing quote; a key in a pair to its colon.
pub(super) fn place_of(text: &str, (from, caret): (usize, usize), item: &Item) -> (usize, usize, bool) {
    let line = &text[caret..];
    let line = &line[..line.find('\n').unwrap_or(line.len())];
    let paired = |end: usize| item.name.is_some() && line[end..].trim_start().starts_with(':');
    if item.quoted {
        // what follows an unclosed string is not a part of it
        let quote = line
            .find('"')
            .filter(|at| !line[..*at].contains([',', ':', '{', '}', '[', ']']));
        let end = quote.map_or(0, |at| at + 1);
        return (from.saturating_sub(1), caret + end, quote.is_some() && paired(end));
    }
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let end = line.find(|c| !word(c)).unwrap_or(line.len());
    match paired(end) {
        true => (from, caret + end, true),
        false => (from, caret, false),
    }
}

pub(super) struct Sources<'s> {
    pub language: CodeLanguage,
    pub completions: &'s [CodeCompletion],
    pub complete: Option<&'s Complete>,
    pub language_words: bool,
    pub links: Option<&'s [CodeCompletion]>,
    pub schema: Option<&'s Value>,
    /// The document's value, as it was read last.
    pub value: Option<&'s Value>,
    pub words: Say<'s>,
}

/// The words offered at the caret and where the word they complete starts: a `[[link]]` being
/// typed, else the app's words, the language's and the schema's, the app's first and in place of
/// any of the same label.
pub(super) fn offers(
    text: &str,
    caret: usize,
    explicit: bool,
    sources: &Sources,
    tokens: &[CodeToken],
) -> Option<(usize, Vec<Item>)> {
    if let Some(links) = sources.links
        && sources.language == CodeLanguage::Markdown
        && let Some((from, _)) = wiki_link_query(text, caret)
    {
        let closed = text[caret..].starts_with("]]");
        let items = links.iter().map(|link| {
            let word = link.clone().kind(CompletionKind::Link);
            let name = word.apply.as_ref().unwrap_or(&word.label).clone();
            Item::of(if closed { word } else { word.apply(format!("{name}]]")) })
        });
        return Some((from, items.collect()));
    }
    let before = &text[..caret];
    // the word being typed: a leading `$` or `@` included, a `.` not
    let mut from = before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_').len();
    if before[..from].ends_with(['$', '@']) {
        from -= 1;
    }
    let asked = from < caret || explicit || before[..from].ends_with('.');
    let own: Vec<CodeCompletion> = match sources.complete {
        _ if !asked => Vec::new(),
        Some(complete) => {
            let line = before[..from].rfind('\n').map_or(0, |at| at + 1);
            complete(&before[from..], &before[line..from])
        }
        None => sources.completions.to_vec(),
    };
    let labels: Vec<SharedString> = own.iter().map(|word| word.label.clone()).collect();
    let mut results: Vec<(usize, Vec<Item>)> = Vec::new();
    if !own.is_empty() {
        results.push((from, own.into_iter().map(Item::of).collect()));
    }
    if sources.language == CodeLanguage::Jq && sources.language_words && !edit::in_string_or_comment(tokens, caret) {
        let from = before
            .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
            .len();
        let lead = before[..from].chars().next_back();
        if (from < caret || explicit) && !matches!(lead, Some('.' | '$' | '@')) {
            results.push((from, jq_words()));
        }
    }
    if let Some(found) = sources
        .schema
        .and_then(|s| of_schema(text, caret, explicit, sources, s))
    {
        results.push(found);
    }
    let first = results.first()?.0;
    let mut items: Vec<Item> = Vec::new();
    for (i, (at, list)) in results.into_iter().enumerate() {
        if at == first {
            items.extend(
                list.into_iter()
                    .filter(|item| i == 0 || !labels.contains(&item.word.label)),
            );
        }
    }
    (!items.is_empty()).then_some((first, items))
}

fn jq_words() -> Vec<Item> {
    let builtins = highlight::JQ_BUILTINS.iter().map(|(signature, info)| {
        let (label, detail) = signature
            .find('(')
            .map_or((*signature, ""), |at| signature.split_at(at));
        let word = CodeCompletion::new(label).kind(CompletionKind::Function).info(*info);
        Item::of(if detail.is_empty() { word } else { word.detail(detail) })
    });
    let keywords = highlight::JQ_KEYWORDS
        .iter()
        .map(|word| Item::of(CodeCompletion::new(*word).kind(CompletionKind::Keyword)));
    builtins.chain(keywords).collect()
}

fn of_schema(text: &str, caret: usize, explicit: bool, sources: &Sources, found: &Value) -> Option<(usize, Vec<Item>)> {
    let json = match sources.language {
        CodeLanguage::Json => true,
        CodeLanguage::Yaml => false,
        _ => return None,
    };
    let slot = if json {
        complete::json_slot(text, caret)?
    } else {
        complete::yaml_slot(text, caret)
    };
    if slot.from == caret && !explicit && !(json && slot.quoted) {
        return None;
    }
    let offsets = Offsets::new(text);
    let line = offsets.line_start(offsets.line_of(slot.from));
    let column = slot.from - line;
    let indent = text[line..].len() - text[line..].trim_start_matches(' ').len();
    let present = match (slot.at_key, json) {
        (false, _) => Vec::new(),
        (true, true) => complete::json_keys(text, caret),
        (true, false) => complete::yaml_keys(text, caret, column),
    };
    let options = complete::options(
        found,
        json,
        &slot,
        &present,
        column,
        sources.value,
        sources.words,
        indent.min(column),
    );
    let items: Vec<Item> = options
        .into_iter()
        .map(|option| Item {
            word: CodeCompletion {
                label: option.label.into(),
                kind: option.kind,
                detail: option.detail.map(Into::into),
                info: option.info.map(Into::into),
                apply: None,
            },
            deprecated: option.deprecated,
            insert: option.insert,
            select: option.select,
            fields: option.fields,
            quoted: slot.quoted,
            name: option.name,
            boost: option.boost,
        })
        .collect();
    (!items.is_empty()).then_some((slot.from, items))
}

/// The words that match what is typed, best first: a prefix, then inside, then the letters in order.
pub(super) fn filter(items: &[Item], typed: &str) -> Vec<Item> {
    let lower = typed.to_lowercase();
    let mut kept: Vec<(u8, i32, usize, &Item)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let label = item.word.label.to_lowercase();
            let rank = if typed.is_empty() || label.starts_with(&lower) {
                0
            } else if label.contains(&lower) {
                1
            } else {
                matched(&item.word.label, typed).map(|_| 2)?
            };
            Some((rank, -item.boost, i, item))
        })
        .collect();
    kept.sort_by_key(|(rank, boost, i, _)| (*rank, *boost, *i));
    kept.into_iter().map(|(.., item)| item.clone()).collect()
}

/// The letters of a label that what is typed names, in order, as byte ranges.
pub(super) fn matched(label: &str, typed: &str) -> Option<Vec<(usize, usize)>> {
    if typed.is_empty() {
        return Some(Vec::new());
    }
    let want = typed.to_lowercase();
    // the lower case of some letters is longer or shorter: a label with one is matched by letter
    if label.is_ascii()
        && let Some(at) = label.to_ascii_lowercase().find(&want)
    {
        return Some(vec![(at, at + want.len())]);
    }
    let mut out = Vec::new();
    let mut wanted = want.chars().peekable();
    for (i, c) in label.char_indices() {
        if let Some(w) = wanted.peek()
            && c.to_lowercase().eq(w.to_lowercase())
        {
            out.push((i, i + c.len_utf8()));
            wanted.next();
        }
    }
    wanted.peek().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{english, fill};

    fn say(id: &str, args: &[(&str, crate::Arg)]) -> String {
        fill(&english()[id], args)
    }

    fn sources(language: CodeLanguage) -> Sources<'static> {
        Sources {
            language,
            completions: &[],
            complete: None,
            language_words: true,
            links: None,
            schema: None,
            value: None,
            words: &say,
        }
    }

    /// What is put in for each word offered at the `^`.
    fn at(text: &str, explicit: bool, sources: Sources) -> Vec<String> {
        let caret = text.find('^').unwrap();
        let text = text.replace('^', "");
        let Some((from, items)) = offers(
            &text,
            caret,
            explicit,
            &sources,
            &highlight::tokens(sources.language, &text),
        ) else {
            return Vec::new();
        };
        let shown = filter(&items, &text[from..caret]).into_iter();
        shown.map(|item| item.insert).collect()
    }

    #[test]
    fn the_apps_words_come_before_the_languages() {
        let own = [CodeCompletion::new("selected").kind(CompletionKind::Variable)];
        let jq = || sources(CodeLanguage::Jq);
        let found = at(
            ".[] | sel^",
            false,
            Sources {
                completions: &own,
                ..jq()
            },
        );
        assert_eq!(found[..2], ["selected", "select"]);
        assert!(at("\"sel^\"", false, jq()).is_empty());
        assert!(at("^", false, jq()).is_empty());
        assert!(at("^", true, jq()).len() > 50);
    }

    #[test]
    fn a_link_closes_itself_once() {
        let notes = [CodeCompletion::new("Harbor plan").detail("Plans"), "Juniper".into()];
        let linked = || Sources {
            links: Some(&notes),
            ..sources(CodeLanguage::Markdown)
        };
        assert_eq!(at("see [[har^", false, linked()), ["Harbor plan]]"]);
        assert_eq!(at("see [[jun^]]", false, linked()), ["Juniper"]);
    }

    #[test]
    fn a_schema_offers_the_keys_that_are_left() {
        let value = serde_json::json!({"id": "nightly"});
        let schema = serde_json::json!({ "properties": { "id": {"type": "string"}, "every": {"type": "string"} } });
        let from = Sources {
            schema: Some(&schema),
            value: Some(&value),
            ..sources(CodeLanguage::Yaml)
        };
        let found = at("id: nightly\n^", true, from);
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("every: "));
    }

    /// The text after the first word offered at the `^` is put in.
    fn chosen(text: &str, language: CodeLanguage, schema: &Value) -> String {
        let caret = text.find('^').unwrap();
        let text = text.replace('^', "");
        let from = Sources {
            schema: Some(schema),
            ..sources(language)
        };
        let (from, items) = offers(&text, caret, true, &from, &highlight::tokens(language, &text)).unwrap();
        let mut item = filter(&items, &text[from..caret]).remove(0);
        let (start, end, paired) = place_of(&text, (from, caret), &item);
        if paired {
            item.keep_name();
        }
        format!("{}{}{}", &text[..start], item.insert, &text[end..])
    }

    #[test]
    fn a_key_put_in_a_pair_keeps_the_value() {
        let schema = serde_json::json!({ "properties": { "name": {"type": "string"} } });
        let json = |text: &str| chosen(text, CodeLanguage::Json, &schema);
        assert_eq!(json(r#"{"n^": 1}"#), r#"{"name": 1}"#);
        assert_eq!(json(r#"{"n^am": 1}"#), r#"{"name": 1}"#);
        assert_eq!(json(r#"{"n^"}"#), r#"{"name": ""}"#);
        assert_eq!(json(r#"{"n^, "b": 1}"#), r#"{"name": "", "b": 1}"#);
        let yaml = |text: &str| chosen(text, CodeLanguage::Yaml, &schema);
        assert_eq!(yaml("n^a: \u{e5}pen"), "name: \u{e5}pen");
    }

    #[test]
    fn letters_match_in_order() {
        assert_eq!(matched("nightly-export", "exp"), Some(vec![(8, 11)]));
        assert_eq!(
            matched("to_entries", "tent"),
            Some(vec![(0, 1), (3, 4), (4, 5), (5, 6)])
        );
        assert_eq!(matched("to_entries", "xy"), None);
    }
}

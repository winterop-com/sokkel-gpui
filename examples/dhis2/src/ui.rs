//! What every page says the same way, after the web's `ui.tsx`: a figure, a count, an expression in
//! its field with what the server finds in it, and the state its chip shows.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Div, Entity, IntoElement, RenderOnce, SharedString, StyledText, TextRun, Window, div, prelude::*};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Cell, CodeCompletion, CodeEditor, CodeEditorState, CodeLanguage, CodeMark, CodeSize, CompletionKind, ControlField,
    Fielded, Issue, MarkPlace, MarkTone, StatusColor, StatusLook, TextExt, TextRole, Tokens, Weight, col, tokens,
};
use sokkel_gpui_dhis2::{DHIS2_EXPRESSION, DHIS2_RULE};

use crate::data::check::{CheckContext, Checked, Finding, Tone, check, item_name};
use crate::data::evaluate::evaluated;
use crate::data::expression::{Language, describe};
use crate::data::metadata::{REPORTING_METRICS, constants, data_element, data_elements, data_set, option_combo};
use crate::data::program::{fields, rule_context};
use crate::data::server::{IndicatorType, OPERATORS};
use crate::data::versions::{Version, names_of};
use crate::js::{number_to_string, trim};

/// A value as the pages write it, to one decimal, a dash for none.
pub fn figure(value: Option<f64>, unit: &str) -> String {
    match value {
        Some(value) => format!("{}{unit}", locale_number((value * 10.0).round() / 10.0)),
        None => "\u{2013}".to_owned(),
    }
}

/// A count with its noun.
pub fn count(value: usize, one: &str) -> String {
    let many = if value == 1 { "" } else { "s" };
    format!("{} {one}{many}", locale_number(value as f64))
}

/// The states the pages draw as chips: an expression's verdict and a rule's importance.
pub fn statuses() -> [(&'static str, StatusLook); 6] {
    use StatusColor::{Critical, Good, Neutral, Warning};
    [
        ("valid", Good),
        ("warnings", Warning),
        ("invalid", Critical),
        ("high", Critical),
        ("medium", Warning),
        ("low", Neutral),
    ]
    .map(|(state, color)| (state, StatusLook::new(state, color)))
}

/// How a pair of checks went, as one state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Valid,
    Warnings,
    Invalid,
}

pub const VERDICTS: [Verdict; 3] = [Verdict::Valid, Verdict::Warnings, Verdict::Invalid];

impl Verdict {
    pub fn key(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Warnings => "warnings",
            Self::Invalid => "invalid",
        }
    }

    pub fn of(one: &Checked, other: &Checked) -> Self {
        if one.has_error() || other.has_error() {
            Self::Invalid
        } else if one.findings.is_empty() && other.findings.is_empty() {
            Self::Valid
        } else {
            Self::Warnings
        }
    }
}

/// What was worked out once, by what it was worked out from.
pub struct Memo<K, V>(RefCell<HashMap<K, Rc<V>>>);

/// The most a memo holds before it starts again: more than any page shows at once.
const MOST_KEPT: usize = 256;

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<K: Eq + Hash, V> Memo<K, V> {
    pub fn get(&self, key: K, make: impl FnOnce(&K) -> V) -> Rc<V> {
        if let Some(found) = self.0.borrow().get(&key) {
            return found.clone();
        }
        let made = Rc::new(make(&key));
        let mut kept = self.0.borrow_mut();
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(key, made.clone());
        made
    }

    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// An expression as the server reads it, with what its field and its editor show of that.
pub struct Reading {
    pub checked: Checked,
    /// The expression with its items written as the names they stand for.
    pub said: SharedString,
    issues: Vec<Issue>,
    marks: Vec<CodeMark>,
}

impl Reading {
    fn new(source: &str, language: Language, context: &CheckContext) -> Self {
        let checked = check(source, language, context);
        let bytes = Bytes::of(source);
        Self {
            said: match language {
                Language::Expression => describe_items(source).into(),
                Language::Rule => SharedString::default(),
            },
            issues: checked.findings.iter().map(|one| issue(source, &bytes, one)).collect(),
            marks: checked.findings.iter().map(|one| mark(&bytes, one)).collect(),
            checked,
        }
    }

    /// What stands for no expression at all, where none is asked for.
    pub fn nothing() -> Self {
        Self {
            checked: Checked {
                tree: None,
                findings: Vec::new(),
            },
            said: SharedString::default(),
            issues: Vec::new(),
            marks: Vec::new(),
        }
    }
}

/// Where each UTF-16 unit of a text starts in its bytes: a finding counts units as the web does, and
/// the editor bytes.
struct Bytes(Vec<usize>);

impl Bytes {
    fn of(source: &str) -> Self {
        let mut starts = Vec::with_capacity(source.len() + 1);
        for (at, letter) in source.char_indices() {
            starts.extend(std::iter::repeat_n(at, letter.len_utf16()));
        }
        starts.push(source.len());
        Self(starts)
    }

    fn at(&self, unit: usize) -> usize {
        self.0[unit.min(self.0.len() - 1)]
    }

    fn range(&self, from: usize, to: usize) -> Range<usize> {
        self.at(from)..self.at(to)
    }
}

/// A finding as the field's issue mark lists it, with the line it is on.
fn issue(source: &str, bytes: &Bytes, finding: &Finding) -> Issue {
    let words = if source.contains('\n') {
        let line = source[..bytes.at(finding.from)].matches('\n').count() + 1;
        format!("Line {line}: {}", finding.message)
    } else {
        finding.message.clone()
    };
    match finding.tone {
        Tone::Error => Issue::critical(words),
        Tone::Warning => Issue::warning(words),
    }
}

fn mark(bytes: &Bytes, finding: &Finding) -> CodeMark {
    let range = bytes.range(finding.from, finding.to.max(finding.from + 1));
    let tone = match finding.tone {
        Tone::Error => MarkTone::Error,
        Tone::Warning => MarkTone::Warning,
    };
    CodeMark::new(MarkPlace::Range(range), tone).message(finding.message.clone())
}

/// An aggregate expression with its items written as the names they stand for.
fn describe_items(source: &str) -> String {
    describe(source, |kind, body| {
        item_name(kind, trim(body)).map(|name| format!("{{{name}}}"))
    })
}

/// The expressions read, each once for as long as the version and the indicators stay the same.
#[derive(Default)]
pub struct Reader(Memo<(Language, String), Reading>);

impl Reader {
    pub fn read(&self, source: &str, language: Language, context: impl FnOnce() -> CheckContext) -> Rc<Reading> {
        self.0.get((language, source.to_owned()), |(language, source)| {
            Reading::new(source, *language, &context())
        })
    }

    /// The server knows other names now.
    pub fn clear(&self) {
        self.0.clear();
    }
}

/// What a check of a program rule's expression reads.
pub fn read_rule(reader: &Reader, source: &str, version: Version) -> Rc<Reading> {
    reader.read(source, Language::Rule, || rule_context(version))
}

/// The words a function is offered with: its name and whether the workbench runs it.
fn function_word(name: &str) -> CodeCompletion {
    let label = name.strip_prefix('.').unwrap_or(name);
    let label = label.strip_prefix("d2:").unwrap_or(label);
    CodeCompletion::new(label.to_owned())
        .kind(CompletionKind::Function)
        .detail(match evaluated(name) {
            Some(_) => "function",
            None => "function, not evaluated here",
        })
        .apply(format!("{label}("))
}

fn offered(label: &str, detail: &str, kind: CompletionKind, apply: String) -> CodeCompletion {
    CodeCompletion::new(label.to_owned())
        .kind(kind)
        .detail(detail.to_owned())
        .apply(apply)
}

/// The item whose braces the caret stands in: the letters before them and what is typed inside.
fn open_item(before: &str) -> Option<(&'static str, &str)> {
    let from = before.rfind('}').map_or(0, |at| at + 1);
    // the first of them, as the web's pattern finds it
    before[from..].match_indices('{').find_map(|(at, _)| {
        let head = &before[..from + at];
        let kind = ["OUG", "#", "A", "C", "R", "V"]
            .into_iter()
            .find(|kind| head.ends_with(kind))?;
        Some((kind, &before[from + at + 1..]))
    })
}

/// The words offered as an expression is typed, by what stands before the word on its line: inside
/// `#{` the data elements by name (putting in their uid) or, after a data element and a dot, its
/// category option combos; inside `C{` and `R{` the constants and the data set; inside a rule's `#{`
/// the program's variables; elsewhere the functions the server's version knows.
pub fn completions(language: Language, version: Version, before: &str) -> Vec<CodeCompletion> {
    use CompletionKind::{Constant, Enum, Keyword, Type, Variable};
    let names = names_of(version);
    let rule = language == Language::Rule;
    if let Some((kind, inside)) = open_item(before) {
        return match kind {
            "#" | "A" if rule => fields()
                .iter()
                .map(|one| offered(one.variable, "rule variable", Variable, format!("{}}}", one.variable)))
                .collect(),
            "V" if rule => names
                .variables
                .iter()
                .map(|one| offered(one, "program variable", Variable, format!("{one}}}")))
                .collect(),
            "C" => constants()
                .iter()
                .map(|one| offered(&one.name, &one.id, Constant, format!("{}}}", one.id)))
                .collect(),
            "R" if inside.contains('.') => REPORTING_METRICS
                .iter()
                .map(|one| CodeCompletion::new(*one).kind(Enum).apply(format!("{one}}}")))
                .collect(),
            "R" => {
                let set = data_set();
                vec![offered(&set.name, &set.id, Type, format!("{}.", set.id))]
            }
            "#" => match inside.split_once('.').and_then(|(element, _)| data_element(element)) {
                Some(element) => element
                    .category_combo
                    .combos
                    .iter()
                    .map(|one| offered(&one.name, &one.id, Enum, format!("{}}}", one.id)))
                    .collect(),
                None => data_elements()
                    .iter()
                    .map(|one| offered(&one.name, &one.id, Variable, one.id.clone()))
                    .collect(),
            },
            _ => Vec::new(),
        };
    }
    let functions = names.functions.iter();
    let after_value = before
        .strip_suffix('.')
        .is_some_and(|rest| rest.trim_end().ends_with([')', '}']));
    if after_value {
        return functions
            .filter(|one| one.starts_with('.'))
            .map(|one| function_word(one))
            .collect();
    }
    if before.ends_with("d2:") {
        return functions
            .filter(|one| one.starts_with("d2:"))
            .map(|one| function_word(one))
            .collect();
    }
    let mut words: Vec<_> = functions
        .filter(|one| !one.starts_with('.') && !one.starts_with("d2:"))
        .map(|one| function_word(one))
        .collect();
    if rule {
        words.push(offered("d2:", "program functions", Keyword, "d2:".to_owned()));
    }
    words
}

/// What a uid under the pointer stands for, by its kind of metadata.
pub fn describe_uid(word: &str) -> Option<String> {
    if let Some(element) = data_element(word) {
        return Some(format!(
            "{}: data element, by {}",
            element.name, element.category_combo.name
        ));
    }
    if let Some(combo) = option_combo(word) {
        return Some(format!("{}: category option combo", combo.name));
    }
    if let Some(one) = constants().iter().find(|one| one.id == word) {
        return Some(format!("{}: constant, {}", one.name, number_to_string(one.value)));
    }
    let set = data_set();
    (word == set.id).then(|| format!("{}: data set", set.name))
}

/// An expression in its field: the language's colors, the server's findings underlined and listed
/// on the field's issue mark, words offered as typed, uids named under the pointer, and the
/// expression read back with the names it stands for.
pub fn expression_field(
    label: &'static str,
    editor: &Entity<CodeEditorState>,
    language: Language,
    reading: &Reading,
    version: Version,
) -> ControlField {
    let plugin = match language {
        Language::Expression => DHIS2_EXPRESSION,
        Language::Rule => DHIS2_RULE,
    };
    let code = CodeEditor::new(editor, label)
        .language(CodeLanguage::Plugin(plugin))
        .size(CodeSize::Sm)
        .line_numbers(false)
        .wrap(true)
        .marks(reading.marks.clone())
        .complete(move |_, before| completions(language, version, before))
        .describe(|word, _| describe_uid(word).map(Into::into))
        .invalid(reading.checked.has_error());
    let field = ControlField::new(("expression", editor.entity_id()), label, code).issues(reading.issues.clone());
    if reading.said.is_empty() {
        field
    } else {
        field.help(format!("Reads as: {}", reading.said))
    }
}

/// Two lines in a table's cell: what a row is called and, small and muted, the uid or the place
/// under it.
pub fn two_lines(name: &str, under: &str, code: bool, t: &Tokens) -> Cell {
    let small = div().truncate().text_color(t.color("muted-foreground"));
    let small = if code {
        small.code_role(t, TextRole::Xs)
    } else {
        small.text_role(t, TextRole::Xs)
    };
    Cell::element(
        col()
            .min_w_0()
            .child(div().truncate().weight(t, Weight::Medium).child(name.to_owned()))
            .child(small.child(under.to_owned())),
    )
}

/// Small code in a table's cell.
pub fn small_code(text: &str, t: &Tokens) -> Div {
    div().truncate().code_role(t, TextRole::Xs).child(text.to_owned())
}

/// Words in one line that wraps, each run of them in an ink and a face of its own.
#[derive(IntoElement, Default)]
pub struct Words(Vec<(SharedString, &'static str, Face)>);

#[derive(Clone, Copy)]
enum Face {
    Plain,
    Medium,
    Code,
}

impl Words {
    pub fn text(self, words: impl Into<SharedString>, ink: &'static str) -> Self {
        self.put(words, ink, Face::Plain)
    }

    pub fn medium(self, words: impl Into<SharedString>) -> Self {
        self.put(words, "foreground", Face::Medium)
    }

    pub fn code(self, words: impl Into<SharedString>) -> Self {
        self.put(words, "foreground", Face::Code)
    }

    fn put(mut self, words: impl Into<SharedString>, ink: &'static str, face: Face) -> Self {
        self.0.push((words.into(), ink, face));
        self
    }
}

impl RenderOnce for Words {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let style = window.text_style();
        let runs = self.0.iter().map(|(words, ink, face)| {
            let mut style = style.clone();
            style.color = t.color(ink);
            match face {
                Face::Plain => {}
                Face::Medium => style.font_family = t.sans(t.weight(Weight::Medium)),
                Face::Code => style.font_family = t.mono(400.0),
            }
            style.to_run(words.len())
        });
        let runs: Vec<TextRun> = runs.collect();
        let text: String = self.0.iter().map(|(words, ..)| words.as_ref()).collect();
        div().min_w_0().child(StyledText::new(text).with_runs(runs))
    }
}

/// The one of `all` a chosen key names.
pub fn keyed<T: Copy, const N: usize>(all: [T; N], key: impl Fn(T) -> &'static str, to: &str) -> Option<T> {
    all.into_iter().find(|one| key(*one) == to)
}

/// An operator as its choice says it: "Equal to (==)".
pub fn operator_choices() -> [(&'static str, String); 8] {
    OPERATORS.map(|one| (one.key(), format!("{} ({})", one.label(), one.sign())))
}

/// What an indicator is written with after its figure.
pub fn type_choice(kind: IndicatorType) -> String {
    format!("{} (\u{d7}{})", kind.label(), number_to_string(kind.factor()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::versions::LATEST;

    fn labels(language: Language, before: &str) -> Vec<String> {
        let words = completions(language, LATEST, before).into_iter();
        words.map(|word| word.label.to_string()).collect()
    }

    #[test]
    fn a_figure_has_one_decimal_and_a_dash_for_none() {
        assert_eq!(figure(Some(1234.56), "%"), "1,234.6%");
        assert_eq!(figure(Some(3.0), ""), "3");
        assert_eq!(figure(None, "%"), "\u{2013}");
        assert_eq!(
            (count(1, "rule"), count(2, "rule")),
            ("1 rule".into(), "2 rules".into())
        );
    }

    #[test]
    fn the_words_offered_follow_what_is_being_written() {
        let visits = &data_elements()[0];
        let of = |before: &str| labels(Language::Expression, before);
        assert_eq!(of("#{").len(), data_elements().len());
        assert_eq!(
            of(&format!("1 + #{{{}.", visits.id)),
            ["Under 5", "5 and over"].map(str::to_owned)
        );
        assert_eq!(of("R{abc."), REPORTING_METRICS.map(str::to_owned));
        assert_eq!(of("C{x} * C{").len(), constants().len());
        assert!(of("V{").is_empty() && of("OUG{").is_empty());
        assert!(of("(1 + 2) .").contains(&"periodOffset".to_owned()));
        assert!(of("1 + ").contains(&"isNull".to_owned()));
        assert!(!of("").contains(&"d2:".to_owned()));
        let of = |before: &str| labels(Language::Rule, before);
        assert_eq!(of("A{").len(), fields().len());
        assert!(of("V{").contains(&"event_date".to_owned()));
        assert!(of("d2:").contains(&"daysBetween".to_owned()));
        assert!(of("").contains(&"d2:".to_owned()));
    }

    #[test]
    fn a_finding_is_marked_in_bytes_and_said_with_its_line() {
        let source = "'\u{e5}\u{1f4a7}'\n + nope";
        let context = rule_context(LATEST);
        let reading = Reading::new(source, Language::Rule, &context);
        let from = source.find("nope").unwrap();
        assert_eq!(reading.marks[0].place, MarkPlace::Range(from..source.len()));
        assert!(reading.issues[0].text.starts_with("Line 2: "));
    }

    #[test]
    fn a_memo_works_a_thing_out_once() {
        let memo = Memo::<usize, usize>::default();
        let made = std::cell::Cell::new(0);
        for key in [1, 1, 2, 1] {
            memo.get(key, |key| {
                made.set(made.get() + 1);
                key * 2
            });
        }
        assert_eq!(made.get(), 2);
    }
}

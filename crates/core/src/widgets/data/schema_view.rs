//! Schema view (sokkel-ui `SchemaView`): the fields of a JSON Schema as a list to read.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Entity, Role, SharedString, Stateful, Window, div, prelude::*, px};
use serde_json::Value;

use super::finger;
use crate::parts::{home_focus, pressable};
use crate::widgets::button::Click;
use crate::widgets::chat::code::check::literal;
use crate::widgets::chat::code::schema::{get, reference, resolve, type_label};
use crate::{
    Arg, Button, ControlSize, TextExt, TextRole, Tokens, col, focus_outline, icons, noted, phrase, ring, row, tokens,
    word,
};

/// The levels that can open. A type can contain itself, so a schema has no end of its own.
const DEPTH: usize = 32;
/// The lines after which no more fields open without a press.
const OPENED: usize = 500;
/// The fields of one object that show at first. A button then shows the same number more.
const FIELDS: usize = 200;
/// The values of an `enum` that show.
const VALUES: usize = 100;
/// The characters of a value or a pattern that show.
const LETTERS: usize = 300;

/// The fields of an object schema: the name, the type, the description, the values and the rules of each one. A field
/// with fields of its own opens, and so does a list of objects. For a form that a person completes, use
/// [`crate::SchemaForm`].
///
/// The schema can come from outside. A type that contains itself opens one level for each press, to a maximum of 32
/// levels.
#[derive(IntoElement)]
pub struct SchemaView {
    id: ElementId,
    schema: Rc<Value>,
    open: usize,
}

impl SchemaView {
    /// Keep the schema in an `Rc`. The part then reads it only one time.
    pub fn new(id: impl Into<ElementId>, schema: impl Into<Rc<Value>>) -> Self {
        Self {
            id: id.into(),
            schema: schema.into(),
            open: 1,
        }
    }

    /// The number of levels that are open at the start. The default is one. A type inside itself stays closed.
    pub fn open(mut self, levels: usize) -> Self {
        self.open = levels;
        self
    }
}

/// What a person has changed, each by the path of its field.
#[derive(Default)]
struct Folds {
    open: HashMap<String, bool>,
    shown: HashMap<String, usize>,
}

/// The lines of the schema that was drawn last.
#[derive(Default)]
struct Reading {
    of: Option<(Rc<Value>, usize)>,
    folds: Folds,
    lines: Rc<Vec<Line>>,
}

impl Reading {
    fn lines(&mut self, schema: &Rc<Value>, open: usize) -> Rc<Vec<Line>> {
        let known = self
            .of
            .as_ref()
            .is_some_and(|(one, levels)| Rc::ptr_eq(one, schema) && *levels == open);
        if !known {
            self.lines = Rc::new(read(schema, open, &self.folds));
            self.of = Some((schema.clone(), open));
        }
        self.lines.clone()
    }

    fn change(&mut self, change: impl FnOnce(&mut Folds)) {
        change(&mut self.folds);
        self.of = None;
    }
}

/// A rule as its message and the arguments of the message.
struct Rule {
    id: &'static str,
    args: Vec<(&'static str, Arg)>,
}

struct Known {
    name: SharedString,
    kind: SharedString,
    description: Option<SharedString>,
    required: bool,
    read_only: bool,
    deprecated: bool,
    /// The values are the one value that is permitted.
    constant: bool,
    values: Vec<SharedString>,
    default: Option<SharedString>,
    rules: Vec<Rule>,
}

enum What {
    /// A field, and whether it is open. `None` is a field that cannot open.
    Field(Box<Known>, Option<bool>),
    Empty,
    /// The fields that do not show yet.
    More(usize),
}

struct Line {
    depth: usize,
    /// The field's path as a JSON pointer. For the other lines, it is the path of the object.
    path: String,
    first: bool,
    what: What,
}

/// An object whose fields are being read.
struct Level<'a> {
    path: String,
    /// The references on the way down here.
    names: Vec<String>,
    required: HashSet<String>,
    fields: std::vec::IntoIter<(String, Cow<'a, Value>)>,
    left: usize,
    first: bool,
}

/// `schema` with its references followed. One that is already a copy stays a copy.
fn settled<'a>(schema: Cow<'a, Value>, root: &'a Value) -> Cow<'a, Value> {
    match schema {
        Cow::Borrowed(schema) => resolve(schema, root),
        Cow::Owned(schema) => Cow::Owned(resolve(&schema, root).into_owned()),
    }
}

fn has_fields(schema: &Value) -> bool {
    get(schema, "properties").is_some_and(Value::is_object)
}

/// The schema with the fields that show when `schema` opens: its own, or those of the items of a list.
fn child_schema<'a>(schema: Cow<'a, Value>, root: &'a Value) -> Option<Cow<'a, Value>> {
    if has_fields(&schema) {
        return Some(schema);
    }
    let items = match schema {
        Cow::Borrowed(schema) => resolve(get(schema, "items")?, root),
        Cow::Owned(schema) => Cow::Owned(resolve(get(&schema, "items")?, root).into_owned()),
    };
    has_fields(&items).then_some(items)
}

fn step_into(path: &str, name: &str) -> String {
    format!("{path}/{}", name.replace('~', "~0").replace('/', "~1"))
}

impl<'a> Level<'a> {
    fn new(schema: Option<Cow<'a, Value>>, path: String, names: Vec<String>, folds: &Folds) -> Self {
        let required = schema.as_deref().and_then(|schema| get(schema, "required"));
        let required = required.and_then(Value::as_array).into_iter().flatten();
        let required = required.filter_map(Value::as_str).map(str::to_owned).collect();
        let shown = folds.shown.get(&path).copied().unwrap_or(FIELDS);
        let count = schema.as_deref().and_then(|schema| get(schema, "properties"));
        let count = count.and_then(Value::as_object).map_or(0, serde_json::Map::len);
        let fields: Vec<_> = match schema {
            Some(Cow::Borrowed(schema)) => get(schema, "properties")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .take(shown)
                .map(|(name, one)| (name.clone(), Cow::Borrowed(one)))
                .collect(),
            Some(Cow::Owned(Value::Object(mut schema))) => match schema.remove("properties") {
                Some(Value::Object(all)) => all
                    .into_iter()
                    .take(shown)
                    .map(|(name, one)| (name, Cow::Owned(one)))
                    .collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        Self {
            path,
            names,
            required,
            fields: fields.into_iter(),
            left: count.saturating_sub(shown),
            first: true,
        }
    }
}

/// The lines of a schema from the top down. The levels are in a list and not on the stack, because a schema can be of
/// any depth.
fn read(root: &Value, open: usize, folds: &Folds) -> Vec<Line> {
    let mut lines = Vec::new();
    let top = child_schema(resolve(root, root), root);
    let names = std::iter::once("#").chain(reference(root)).map(str::to_owned).collect();
    let mut levels = vec![Level::new(top, String::new(), names, folds)];
    loop {
        let depth = levels.len().saturating_sub(1);
        let Some(level) = levels.last_mut() else {
            return lines;
        };
        let first = std::mem::take(&mut level.first);
        let Some((name, schema)) = level.fields.next() else {
            let what = match level.left {
                0 if first => Some(What::Empty),
                0 => None,
                left => Some(What::More(left)),
            };
            let path = std::mem::take(&mut level.path);
            lines.extend(what.map(|what| Line {
                depth,
                path,
                first,
                what,
            }));
            levels.pop();
            continue;
        };
        let path = step_into(&level.path, &name);
        let required = level.required.contains(&name);
        let mut names = level.names.clone();
        let kind = type_label(&schema, root);
        let mut inside: Vec<_> = reference(&schema).map(str::to_owned).into_iter().collect();
        let resolved = settled(schema, root);
        inside.extend(get(&resolved, "items").and_then(reference).map(str::to_owned));
        let known = Known::new(name, kind, required, &resolved);
        let child = (depth + 1 < DEPTH).then(|| child_schema(resolved, root)).flatten();
        let again = inside.iter().any(|one| names.contains(one));
        let opens = child.is_some().then(|| {
            let auto = depth < open && !again && lines.len() < OPENED;
            folds.open.get(&path).copied().unwrap_or(auto)
        });
        lines.push(Line {
            depth,
            path: path.clone(),
            first,
            what: What::Field(Box::new(known), opens),
        });
        if opens == Some(true) {
            names.extend(inside);
            levels.push(Level::new(child, path, names, folds));
        }
    }
}

/// The words, cut where they are too long to read.
fn cut(words: &str) -> SharedString {
    match words.char_indices().nth(LETTERS) {
        Some((at, _)) => format!("{}\u{2026}", &words[..at]).into(),
        None => words.to_owned().into(),
    }
}

impl Known {
    fn new(name: String, kind: String, required: bool, schema: &Value) -> Self {
        let on = |key: &str| get(schema, key).and_then(Value::as_bool) == Some(true);
        let words = |key: &str| {
            get(schema, key)
                .and_then(Value::as_str)
                .filter(|words| !words.is_empty())
        };
        let constant = get(schema, "const");
        let listed = get(schema, "enum").and_then(Value::as_array).into_iter().flatten();
        Self {
            name: name.into(),
            kind: kind.into(),
            description: words("description")
                .or_else(|| words("title"))
                .map(|words| words.to_owned().into()),
            required,
            read_only: on("readOnly"),
            deprecated: on("deprecated"),
            constant: constant.is_some(),
            values: match constant {
                Some(one) => vec![cut(&literal(one))],
                None => {
                    let mut values: Vec<_> = listed.take(VALUES + 1).map(|one| cut(&literal(one))).collect();
                    if values.len() > VALUES {
                        values[VALUES] = "\u{2026}".into();
                    }
                    values
                }
            },
            default: get(schema, "default").map(|one| cut(&literal(one))),
            rules: rules(schema),
        }
    }
}

/// The rules for a value, in the order of the web's `constraints`.
fn rules(schema: &Value) -> Vec<Rule> {
    let number = |key: &str| get(schema, key).and_then(Value::as_f64);
    let count = |key: &str| number(key).filter(|count| *count >= 0.0).map(|count| count as usize);
    let mut all = Vec::new();
    let mut add = |id: &'static str, args: Vec<(&'static str, Arg)>| all.push(Rule { id, args });
    match (number("minimum"), number("maximum")) {
        (Some(low), Some(high)) => add("schemaRule.range", vec![("low", low.into()), ("high", high.into())]),
        (Some(low), None) => add("schemaRule.atLeast", vec![("limit", low.into())]),
        (None, Some(high)) => add("schemaRule.atMost", vec![("limit", high.into())]),
        (None, None) => {}
    }
    if let Some(low) = number("exclusiveMinimum") {
        add("schemaRule.moreThan", vec![("limit", low.into())]);
    }
    if let Some(high) = number("exclusiveMaximum") {
        add("schemaRule.lessThan", vec![("limit", high.into())]);
    }
    for (low, high, unit) in [
        ("minLength", "maxLength", "character"),
        ("minItems", "maxItems", "item"),
    ] {
        let unit = ("unit", Arg::from(unit));
        match (count(low), count(high)) {
            (Some(low), Some(high)) if low == high => add("schemaRule.exactly", vec![("count", low.into()), unit]),
            (Some(low), Some(high)) => add(
                "schemaRule.countRange",
                vec![("low", low.into()), ("high", high.into()), unit],
            ),
            (Some(low), None) => add("schemaRule.countAtLeast", vec![("count", low.into()), unit]),
            (None, Some(high)) => add("schemaRule.countUpTo", vec![("count", high.into()), unit]),
            (None, None) => {}
        }
    }
    if let Some(pattern) = get(schema, "pattern").and_then(Value::as_str) {
        add("schemaRule.matches", vec![("pattern", cut(pattern).into())]);
    }
    if get(schema, "additionalProperties") == Some(&Value::Bool(false)) {
        add("schemaRule.closed", Vec::new());
    }
    all
}

/// The width of a level: 8 to the line, the line, and 12 after it.
const STEP: f32 = 21.0;

struct Page {
    id: ElementId,
    reading: Entity<Reading>,
    t: Rc<Tokens>,
}

impl Page {
    /// The lines beside the fields that `line` is in, and the edge between it and the field above it.
    fn placed(&self, line: &Line, content: Div) -> Stateful<Div> {
        let t = &self.t;
        let edge = t.color("border");
        let guides = (0..line.depth).map(|level| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(STEP * level as f32 + 8.0))
                .w(px(1.0))
                .bg(edge)
        });
        // the end of an object has the path of the object, which also has a line of its own
        let part = match line.what {
            What::Field(..) => "field",
            _ => "end",
        };
        div()
            .id((self.id.clone(), format!("{part}-{}", line.path)))
            .relative()
            .w_full()
            .min_w_0()
            .pl(px(STEP * line.depth as f32))
            .children(guides)
            .child(
                content
                    .min_w_0()
                    .py(t.px(8.0))
                    .when(!line.first, |el| el.border_t_1().border_color(edge)),
            )
    }

    fn chevron(&self, line: &Line, name: &SharedString, open: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = &self.t;
        let id = ElementId::from((self.id.clone(), line.path.clone()));
        let (face, focus) = pressable(id, name.clone(), window, cx);
        let (reading, path) = (self.reading.clone(), line.path.clone());
        let click: Click = Rc::new(move |_, _, cx| {
            reading.update(cx, |reading, cx| {
                reading.change(|folds| {
                    folds.open.insert(path.clone(), !open);
                });
                cx.notify();
            });
        });
        let icon = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        let ink = t.color("foreground");
        face.aria_expanded(open)
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(t.radius("sm"))
            .text_color(t.color("muted-foreground"))
            .hover(|el| el.text_color(ink))
            .child(icon.size(px(14.0)))
            .children(finger(t, px(16.0), px(8.0), &click))
            .when(focus.visible, |el| {
                el.child(ring(focus_outline(t), t.radius("sm"), px(0.0)))
            })
            .on_click(move |event, window, cx| click(event, window, cx))
            .into_any_element()
    }

    fn field(
        &self,
        line: &Line,
        known: &Known,
        open: Option<bool>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = &self.t;
        let (muted, faint) = (t.color("muted-foreground"), t.color("faint"));
        // gpui aligns boxes and not baselines, so the small words of the first line go down to that of the name
        let line_of = |role, code: bool| {
            let mut spec = t.role(role);
            spec.size *= if code { t.mono_scale(spec.size) } else { 1.0 };
            spec.baseline()
        };
        let low = |code| line_of(TextRole::Sm, true) - line_of(TextRole::Xs, code);
        let small = |ink| div().flex_none().text_role(t, TextRole::Xs).text_color(ink);
        let mut said = vec![known.name.clone()];
        let mut hear = |words: &SharedString| said.push(words.clone());

        let ink = t.color("foreground");
        let name = div()
            .min_w_0()
            .code_role(t, TextRole::Sm)
            .map(|el| match known.deprecated {
                true => el.line_through().text_color(ink.opacity(0.7)),
                false => el.text_color(ink),
            })
            .child(known.name.clone());
        let mut head = row()
            .flex_wrap()
            .items_start()
            .gap_x(t.px(8.0))
            .gap_y(t.px(2.0))
            .child(name);
        if known.required {
            hear(&word(cx, "schemaView.required"));
            head = head.child(small(t.color("critical")).mt(low(false)).child("*"));
        }
        hear(&known.kind);
        head = head.child(
            div()
                .min_w_0()
                .mt(low(true))
                .code_role(t, TextRole::Xs)
                .text_color(muted)
                .child(known.kind.clone()),
        );
        for (on, id, ink) in [
            (known.read_only, "schemaView.readOnly", faint),
            (known.deprecated, "schemaView.deprecated", t.color("warning")),
        ] {
            if on {
                let words = word(cx, id);
                hear(&words);
                head = head.child(small(ink).mt(low(false)).child(words));
            }
        }
        known.description.iter().for_each(&mut hear);
        let description = known.description.clone().map(|words| {
            div()
                .min_w_0()
                .text_role(t, TextRole::Sm)
                .text_color(muted)
                .child(words)
        });

        let corner = t.radius("mini");
        let value = |words: SharedString| {
            div()
                .min_w_0()
                .px(t.px(4.0))
                .rounded(corner)
                .bg(t.color("muted"))
                .code_role(t, TextRole::Xs)
                .text_color(ink)
                .child(words)
        };
        let mut facts: Vec<AnyElement> = Vec::new();
        let listed = if known.constant {
            "schemaView.constant"
        } else {
            "schemaView.values"
        };
        for (id, values) in [
            (listed, known.values.as_slice()),
            ("schemaView.default", known.default.as_slice()),
        ] {
            if values.is_empty() {
                continue;
            }
            let words = word(cx, id);
            hear(&format!("{words} {}", values.join(", ")).into());
            facts.push(small(faint).child(words).into_any_element());
            facts.extend(values.iter().map(|one| value(one.clone()).into_any_element()));
        }
        for rule in &known.rules {
            let words = phrase(cx, rule.id, &rule.args);
            hear(&words);
            let rule = div()
                .min_w_0()
                .px(t.px(4.0))
                .rounded(corner)
                .border_1()
                .border_color(t.color("border"))
                .text_role(t, TextRole::Xs)
                .text_color(muted)
                .child(words);
            facts.push(rule.into_any_element());
        }
        let facts = (!facts.is_empty()).then(|| row().flex_wrap().gap(t.px(6.0)).children(facts));

        let lead = row()
            .flex_none()
            .justify_center()
            .w(px(16.0))
            .h(px(t.role(TextRole::Sm).line_height))
            .children(open.map(|open| self.chevron(line, &known.name, open, window, cx)));
        let body = col()
            .flex_1()
            .min_w_0()
            .gap(t.px(4.0))
            .child(head)
            .children(description)
            .children(facts);
        self.placed(line, row().items_start().gap(t.px(8.0)).child(lead).child(body))
            .aria_label(said.join(", "))
    }

    fn line(&self, line: &Line, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = &self.t;
        let el = match &line.what {
            What::Field(known, open) => self.field(line, known, *open, window, cx),
            What::Empty => {
                let words = word(cx, "schemaView.empty");
                let line_of = div().text_role(t, TextRole::Sm).text_color(t.color("muted-foreground"));
                self.placed(line, line_of.child(words.clone())).aria_label(words)
            }
            What::More(left) => {
                let words = phrase(cx, "jsonTree.more", &[("count", (*left).min(FIELDS).into())]);
                let (reading, path) = (self.reading.clone(), line.path.clone());
                let more = Button::new((self.id.clone(), format!("more-{path}")), words)
                    .ghost()
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        reading.update(cx, |reading, cx| {
                            reading.change(|folds| *folds.shown.entry(path.clone()).or_insert(FIELDS) += FIELDS);
                            cx.notify();
                        });
                    });
                self.placed(line, row().pl(t.px(16.0)).child(more))
            }
        };
        let level = line.depth + 1;
        noted(el.role(Role::ListItem), move |node| node.set_level(level)).into_any_element()
    }
}

impl RenderOnce for SchemaView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let reading = window.use_keyed_state((self.id.clone(), "reading"), cx, |_, _| Reading::default());
        let lines = reading.update(cx, |reading, _| reading.lines(&self.schema, self.open));
        let home = home_focus(self.id.clone(), window, cx);
        let page = Page {
            id: self.id.clone(),
            reading,
            t: tokens(window, cx),
        };
        let lines: Vec<_> = lines.iter().map(|line| page.line(line, window, cx)).collect();
        col()
            .id(self.id)
            .role(Role::List)
            .track_focus(&home)
            .w_full()
            .min_w_0()
            .children(lines)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::words::{english_word, fill};

    fn say(schema: Value) -> Vec<String> {
        let rules = rules(&schema).into_iter();
        rules.map(|rule| fill(&english_word(rule.id), &rule.args)).collect()
    }

    /// The lines as an indent, a name and a mark: `+` closed, `-` open.
    fn drawn(schema: &Value, open: usize, folds: &Folds) -> Vec<String> {
        let lines = read(schema, open, folds);
        let lines = lines.iter().map(|line| {
            let words = match &line.what {
                What::Field(known, open) => {
                    let mark = open.map_or("", |open| if open { "- " } else { "+ " });
                    format!("{mark}{}", known.name)
                }
                What::Empty => "empty".to_owned(),
                What::More(left) => format!("{left} more"),
            };
            format!("{}{words}", "  ".repeat(line.depth))
        });
        lines.collect()
    }

    #[test]
    fn the_rules_read_as_on_the_web() {
        assert_eq!(say(json!({ "minimum": 1, "maximum": 3600 })), ["1 to 3,600"]);
        assert_eq!(
            say(json!({ "maxLength": 64, "pattern": "^[a-z]" })),
            ["up to 64 characters", "matches ^[a-z]"]
        );
        assert_eq!(say(json!({ "additionalProperties": false })), ["no other fields"]);
        assert_eq!(say(json!({ "minLength": 2, "maxLength": 2 })), ["exactly 2 characters"]);
        assert_eq!(say(json!({ "minItems": 1 })), ["at least 1 item"]);
        assert_eq!(say(json!({ "minItems": 1, "maxItems": 4 })), ["1 to 4 items"]);
        assert_eq!(
            say(json!({ "exclusiveMinimum": 0, "exclusiveMaximum": 1.5 })),
            ["more than 0", "less than 1.5"]
        );
        assert_eq!(
            say(json!({ "minimum": "a", "minLength": -1, "exclusiveMaximum": true })),
            Vec::<String>::new()
        );
    }

    #[test]
    fn fields_open_by_level_and_by_press() {
        let schema = json!({
            "$defs": { "Address": { "type": "object", "properties": { "city": { "type": "string" } } } },
            "properties": {
                "customer": { "properties": { "ship_to": { "$ref": "#/$defs/Address" } }, "required": ["ship_to"] },
                "lines": { "type": "array", "items": { "properties": { "sku": {}, "a/b": {} } } },
                "tags": { "type": "array", "items": { "type": "string" } },
                "extra": { "properties": {} }
            }
        });
        let mut folds = Folds::default();
        let closed = ["+ customer", "+ lines", "tags", "+ extra"];
        assert_eq!(drawn(&schema, 0, &folds), closed);
        let one = [
            "- customer",
            "  + ship_to",
            "- lines",
            "  sku",
            "  a/b",
            "tags",
            "- extra",
            "  empty",
        ];
        assert_eq!(drawn(&schema, 1, &folds), one);
        folds.open.insert("/customer/ship_to".into(), true);
        folds.open.insert("/lines".into(), false);
        assert_eq!(
            drawn(&schema, 1, &folds),
            [
                "- customer",
                "  - ship_to",
                "    city",
                "+ lines",
                "tags",
                "- extra",
                "  empty"
            ]
        );
        assert_eq!(read(&schema, 1, &folds)[4].path, "/tags");
        assert_eq!(drawn(&json!({ "type": "string" }), 1, &folds), ["empty"]);
        assert_eq!(drawn(&json!(true), 1, &folds), ["empty"]);
    }

    #[test]
    fn a_wide_object_shows_a_part_and_the_count_of_the_others() {
        let fields = (0..FIELDS + 30).map(|nth| (format!("field_{nth}"), json!({ "type": "string" })));
        let schema = json!({ "properties": fields.collect::<serde_json::Map<_, _>>() });
        let mut folds = Folds::default();
        let lines = drawn(&schema, 1, &folds);
        assert_eq!((lines.len(), lines[FIELDS].as_str()), (FIELDS + 1, "30 more"));
        folds.shown.insert(String::new(), FIELDS * 2);
        assert_eq!(drawn(&schema, 1, &folds).len(), FIELDS + 30);
    }

    /// Runs `check` on the stack of a background thread.
    fn on_a_small_stack(check: impl FnOnce() + Send + 'static) {
        let thread = std::thread::Builder::new().stack_size(512 * 1024).spawn(check);
        thread.expect("a thread starts").join().expect("the check passes");
    }

    #[test]
    fn a_type_inside_itself_opens_by_hand_to_a_limit() {
        on_a_small_stack(|| {
            let schema = json!({
                "$ref": "#/$defs/Step",
                "$defs": { "Step": { "type": "object", "properties": {
                    "code": { "type": "string" },
                    "then": { "type": "array", "items": { "$ref": "#/$defs/Step" } }
                } } }
            });
            let mut folds = Folds::default();
            assert_eq!(drawn(&schema, usize::MAX, &folds), ["code", "+ then"]);
            let mut path = String::new();
            for _ in 0..DEPTH * 2 {
                path.push_str("/then");
                folds.open.insert(path.clone(), true);
            }
            let lines = read(&schema, 1, &folds);
            assert_eq!(lines.len(), DEPTH * 2);
            let last = lines.last().expect("it has lines");
            assert!(last.depth == DEPTH - 1 && matches!(last.what, What::Field(_, None)));
        });
    }

    #[test]
    fn a_schema_that_doubles_at_each_step_ends() {
        on_a_small_stack(|| {
            for merged in [false, true] {
                let mut types = serde_json::Map::new();
                for nth in 0..60 {
                    let next = json!({ "$ref": format!("#/$defs/T{}", nth + 1) });
                    let parts = if merged { vec![&next, &next] } else { Vec::new() };
                    let both = json!({ "properties": { "left": next, "right": next }, "allOf": parts });
                    types.insert(format!("T{nth}"), both);
                }
                let schema = json!({ "$ref": "#/$defs/T0", "$defs": types });
                let lines = read(&schema, usize::MAX, &Folds::default()).len();
                assert!(lines < OPENED + DEPTH * 2, "{lines} lines");
                assert!(merged || lines >= OPENED, "{lines} lines");
            }
        });
    }

    #[test]
    fn a_deep_schema_and_a_long_value_have_an_end() {
        on_a_small_stack(|| {
            let mut schema = json!({ "type": "string", "const": "x".repeat(LETTERS * 40) });
            for _ in 0..100 {
                schema = json!({ "properties": { "next": schema } });
            }
            let lines = read(&schema, usize::MAX, &Folds::default());
            assert_eq!(lines.len(), DEPTH);
        });
        let known = Known::new("a".into(), String::new(), false, &json!({ "const": "x".repeat(4000) }));
        assert_eq!(known.values[0].chars().count(), LETTERS + 1);
        let many: Vec<_> = (0..5000).collect();
        let known = Known::new("a".into(), String::new(), false, &json!({ "enum": many }));
        assert_eq!(known.values.len(), VALUES + 1);
    }

    struct Shown;

    impl gpui::Render for Shown {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let code = json!({ "type": "string", "description": "How the job is addressed.", "maxLength": 64 });
            let owner = json!({ "properties": { "team": { "default": "harbor", "readOnly": true } } });
            let schema = json!({ "required": ["code"], "properties": { "code": code, "owner": owner } });
            div().child(SchemaView::new("fields", schema))
        }
    }

    #[gpui::test]
    fn a_screen_reader_hears_each_field_as_one_item(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Shown);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, cx: &mut App| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree: Value = serde_json::from_str(&tree.expect("the tree is on")).expect("it is JSON");
        let nodes = tree["nodes"].as_object().expect("it has nodes");
        let found = |role: &str, name: &str| {
            let mut all = nodes.values().map(|node| &node["aria"]);
            all.any(|aria| aria["role"] == role && aria["label"] == name)
        };
        for name in [
            "code, required, string, How the job is addressed., up to 64 characters",
            "owner, object",
            "team, any, read only, default \"harbor\"",
        ] {
            assert!(found("ListItem", name), "no item {name:?}");
        }
        assert!(found("Button", "owner"));
    }
}

//! The state of a schema form: its value, and the field whose issues are open. It also records the fields that the user
//! left or typed in, and the values that a server refused.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Pixels, ScrollHandle, SharedString, WeakEntity, Window, px,
};
use serde_json::Value;

use super::issues::{found_in, issue_schema, say_issue, without_deferred};
use super::map::{MapRow, object_of, repeated_keys, rows_of};
use super::read::{field_schema, given, initial_value, rank, set_at, shown, title_at};
use crate::widgets::chat::code::check::Rules;
use crate::widgets::chat::code::document::path_of;
use crate::widgets::chat::code::schema::value_at;
use crate::widgets::dialog::first_stop;
use crate::{Issue, IssueEntry, IssueTone, Reference, SchemaIssue, SchemaIssueKind, phrase, word};

type Deferred = Rc<dyn Fn(&Value) -> bool>;

/// The event that a schema form sends to the app that observes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaFormEvent {
    /// The value changed in the form.
    Change,
}

/// The state of a form that comes from a JSON Schema. A place in it is a JSON Pointer, `/schedule/0/at`.
///
/// The issues of a field show after the user leaves it with a value, or after the submit of the form. Each issue goes
/// away when the value is correct.
pub struct SchemaFormState {
    this: WeakEntity<Self>,
    schema: Rc<Value>,
    rules: Rules,
    /// Why no value can be checked by the schema.
    fault: Option<String>,
    value: Value,
    /// Each issue with the schema it is said against.
    found: Vec<(SchemaIssue, Value)>,
    /// Where places stand among the fields drawn, for this value.
    ranks: RefCell<HashMap<String, Vec<usize>>>,
    deferred: Option<Deferred>,
    /// What the server refused, until the field is changed.
    refused: Vec<(String, Issue)>,
    sealed: BTreeMap<String, Option<i64>>,
    submitted: bool,
    touched: BTreeSet<String>,
    /// Text typed as JSON or as a choice of scalar types.
    drafts: BTreeMap<String, Draft>,
    /// Fields whose text does not read, as they say it themselves.
    unread: BTreeMap<String, Issue>,
    maps: BTreeMap<String, Vec<MapRow>>,
    keys: BTreeMap<String, Vec<u64>>,
    next_key: u64,
    folded: Option<Vec<String>>,
    unfolded: bool,
    /// The folded fields with an issue to show when the form was last drawn.
    saying: BTreeSet<String>,
    open: Option<String>,
    /// The field to go to once it is drawn, and whether its issues open there.
    going: Option<(String, bool)>,
    /// The inspector's sections folded away.
    closed: BTreeSet<String>,
    handles: HashMap<String, FocusHandle>,
    pub(super) boxes: HashMap<String, Rc<Cell<Bounds<Pixels>>>>,
    /// The things picked so far, by which an id is written as a name.
    pub(super) known: HashMap<SharedString, Reference>,
}

impl EventEmitter<SchemaFormEvent> for SchemaFormState {}

struct Draft {
    text: SharedString,
    /// The value it was typed over.
    over: Option<Value>,
    /// Whether it reads as a value.
    reads: bool,
}

/// A place as its fields are kept by, with the slash a JSON Pointer starts with.
fn rooted(at: &str) -> String {
    match at.is_empty() || at.starts_with('/') {
        true => at.to_owned(),
        false => format!("/{at}"),
    }
}

/// A list's removal or move: where each item is now, or nowhere once it was taken out.
enum Move {
    Remove(usize),
    Move { from: usize, to: usize },
}

impl Move {
    fn index(&self, at: usize) -> Option<usize> {
        match *self {
            Move::Remove(index) if at == index => None,
            Move::Remove(index) if at > index => Some(at - 1),
            Move::Move { from, to } if at == from => Some(to),
            Move::Move { from, to } if from < at && at <= to => Some(at - 1),
            Move::Move { from, to } if to <= at && at < from => Some(at + 1),
            _ => Some(at),
        }
    }

    /// A place in or under the list, carried to where its item is now.
    fn place(&self, list: &str, at: &str) -> Option<String> {
        let kept = || Some(at.to_owned());
        let Some(rest) = at.strip_prefix(list).and_then(|rest| rest.strip_prefix('/')) else {
            return kept();
        };
        let (head, tail) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let Ok(index) = head.parse() else { return kept() };
        Some(format!("{list}/{}{tail}", self.index(index)?))
    }
}

/// Whether a place is `around` or stands in it.
pub(super) fn inside(around: &str, at: &str) -> bool {
    at.strip_prefix(around)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Everything wrong at one place: what shows at once, and what shows once the field was left.
struct Place {
    at: String,
    shown: Vec<Issue>,
    pending: Vec<Issue>,
}

fn critical(issues: &[Issue]) -> bool {
    issues.iter().any(|issue| issue.tone == IssueTone::Critical)
}

impl SchemaFormState {
    /// Starts with every nested object in place, and with the defaults that a field cannot show itself.
    pub fn new(schema: impl Into<Rc<Value>>, cx: &mut Context<Self>) -> Self {
        let schema = schema.into();
        let rules = Rules::new(cx);
        let mut form = Self {
            this: cx.weak_entity(),
            fault: rules.fault(&schema),
            rules,
            value: initial_value(&schema),
            schema,
            found: Vec::new(),
            ranks: RefCell::default(),
            deferred: None,
            refused: Vec::new(),
            sealed: BTreeMap::new(),
            submitted: false,
            touched: BTreeSet::new(),
            drafts: BTreeMap::new(),
            unread: BTreeMap::new(),
            maps: BTreeMap::new(),
            keys: BTreeMap::new(),
            next_key: 0,
            folded: None,
            unfolded: false,
            saying: BTreeSet::new(),
            open: None,
            going: None,
            closed: BTreeSet::new(),
            handles: HashMap::new(),
            boxes: HashMap::new(),
            known: HashMap::new(),
        };
        form.check();
        form
    }

    pub fn default_value(mut self, value: Value) -> Self {
        self.value = value;
        self.check();
        self
    }

    /// Starts as after a submit, with every issue visible.
    pub fn default_submitted(mut self) -> Self {
        self.submitted = true;
        self
    }

    /// The field whose issues are open at the start.
    pub fn default_open(mut self, at: impl AsRef<str>) -> Self {
        self.open = Some(rooted(at.as_ref()));
        self
    }

    /// The values that the form does not check, together with everything inside them. An example is a value with a
    /// reference that gets its data later: `${steps.fetch.rows}` in place of a number.
    pub fn deferred(mut self, deferred: impl Fn(&Value) -> bool + 'static) -> Self {
        self.deferred = Some(Rc::new(deferred));
        self.check();
        self
    }

    /// A secret that is already set at a `writeOnly` place, and the time when it was set. The form never reads it back,
    /// and the user can only replace it. If the field is required, this secret is sufficient.
    pub fn sealed(mut self, at: impl AsRef<str>, set_at: impl Into<Option<i64>>) -> Self {
        self.sealed.insert(rooted(at.as_ref()), set_at.into());
        self
    }

    pub fn schema(&self) -> &Rc<Value> {
        &self.schema
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    /// Sets the value from outside the form, such as from a document that the user also edits in another place.
    pub fn set_value(&mut self, value: Value, cx: &mut Context<Self>) {
        if self.value != value {
            self.value = value;
            self.check();
            cx.notify();
        }
    }

    /// Sets another schema for the same value. The form remembers which fields the user typed in and left, while those
    /// fields exist.
    pub fn set_schema(&mut self, schema: impl Into<Rc<Value>>, cx: &mut Context<Self>) {
        self.schema = schema.into();
        self.rules = Rules::new(cx);
        self.fault = self.rules.fault(&self.schema);
        self.folded = None;
        self.check();
        cx.notify();
    }

    /// Starts again as a new form, with this value, or with the value from the schema for `None`. The form forgets the
    /// fields that the user typed in or left, the refused values and the submit.
    pub fn reset(&mut self, value: impl Into<Option<Value>>, cx: &mut Context<Self>) {
        self.value = value.into().unwrap_or_else(|| initial_value(&self.schema));
        self.refused.clear();
        self.submitted = false;
        self.touched.clear();
        self.drafts.clear();
        self.unread.clear();
        self.maps.clear();
        self.keys.clear();
        self.folded = None;
        self.unfolded = false;
        self.saying.clear();
        self.open = None;
        self.going = None;
        self.check();
        cx.notify();
    }

    pub fn at(&self, at: &str) -> Option<&Value> {
        value_at(&self.value, &path_of(at))
    }

    /// Changes the value at a place. `None` removes the key from its object.
    pub fn set(&mut self, at: &str, value: Option<Value>, cx: &mut Context<Self>) {
        let at = rooted(at);
        set_at(&mut self.value, &path_of(&at), value);
        self.drafts.remove(&at);
        self.refused.retain(|(place, _)| *place != at);
        self.changed(cx);
    }

    /// The issues from a server, each at its place. An issue shows until the user changes the field.
    pub fn refuse(&mut self, issues: impl IntoIterator<Item = (impl AsRef<str>, Issue)>, cx: &mut Context<Self>) {
        let issues = issues.into_iter().map(|(at, issue)| (rooted(at.as_ref()), issue));
        self.refused = issues.collect();
        cx.notify();
    }

    /// Marks a field as left by the user. From now on, its issues show when it has a value.
    pub fn touch(&mut self, at: &str, cx: &mut Context<Self>) {
        let at = rooted(at);
        let held = given(self.at(&at)) || self.drafts.contains_key(&at) || self.unread.contains_key(&at);
        if held && self.touched.insert(at) {
            cx.notify();
        }
    }

    /// Shows every issue, and returns whether the app can send the value. If not, the focus goes to the first field
    /// that prevents the submit.
    pub fn submit(&mut self, cx: &mut Context<Self>) -> bool {
        self.submitted = true;
        let first = self.places(cx).into_iter().find(|place| critical(&place.pending));
        if let Some(place) = &first {
            self.head_for(place.at.clone(), false);
        }
        cx.notify();
        first.is_none()
    }

    /// Whether an issue prevents the submit, also if the form does not show it yet.
    pub fn blocking(&self, cx: &App) -> bool {
        self.places(cx).iter().any(|place| critical(&place.pending))
    }

    /// Moves the focus to a field and opens its issues.
    pub fn go(&mut self, at: impl AsRef<str>, cx: &mut Context<Self>) {
        self.head_for(rooted(at.as_ref()), true);
        cx.notify();
    }

    /// All the issues that show now, each with the title of its field, in the order of the fields on the screen. Use
    /// them for an [`crate::IssueCount`].
    pub fn entries(&self, cx: &App) -> Vec<IssueEntry> {
        let mut entries = Vec::new();
        for place in self.places(cx) {
            let label = title_at(&self.schema, &path_of(&place.at));
            for issue in place.shown {
                let (form, at) = (self.this.clone(), place.at.clone());
                entries.push(IssueEntry::new(label.clone(), issue, move |_, cx| {
                    form.update(cx, |form, cx| form.go(&at, cx)).ok();
                }));
            }
        }
        entries
    }

    /// The shown issues by their place.
    pub(super) fn shown(&self, cx: &App) -> Vec<(String, Vec<Issue>)> {
        let places = self.places(cx).into_iter();
        places
            .filter(|place| !place.shown.is_empty())
            .map(|place| (place.at, place.shown))
            .collect()
    }

    fn check(&mut self) {
        let found = match &self.fault {
            Some(reason) => vec![SchemaIssue::unchecked(reason.clone())],
            None => found_in(&self.schema, &self.value, &self.rules),
        };
        let found = without_deferred(found, &self.value, self.deferred.as_deref()).into_iter();
        self.found = found
            .map(|issue| {
                let against = issue_schema(&self.schema, &issue);
                (issue, against)
            })
            .collect();
        self.ranks.take();
    }

    fn rank(&self, at: &str) -> Vec<usize> {
        if let Some(rank) = self.ranks.borrow().get(at) {
            return rank.clone();
        }
        let rank = rank(&self.schema, &self.value, &path_of(at));
        self.ranks.borrow_mut().insert(at.to_owned(), rank.clone());
        rank
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.check();
        cx.emit(SchemaFormEvent::Change);
        cx.notify();
    }

    fn places(&self, cx: &App) -> Vec<Place> {
        let words = |id: &str, args: &[(&str, crate::Arg)]| phrase(cx, id, args).to_string();
        let mut own: BTreeMap<String, Vec<Issue>> = BTreeMap::new();
        for (issue, against) in &self.found {
            let at = issue.at.clone();
            let typed = self.draft(&at).is_some_and(|text| !text.trim().is_empty());
            let set = typed || self.unread.contains_key(&at) || self.sealed.contains_key(&at);
            if issue.kind == SchemaIssueKind::Required && set {
                continue;
            }
            let (text, detail) = say_issue(issue, against, &words);
            let mut said = match issue.tone {
                IssueTone::Critical => Issue::critical(text),
                IssueTone::Warning => Issue::warning(text),
            };
            if let Some(detail) = detail {
                said = said.detail(detail);
            }
            if let Some(fix) = issue.fix.clone() {
                let written = match &fix {
                    Value::Array(_) => "undefined".to_owned(),
                    fix => shown(fix),
                };
                let (form, at) = (self.this.clone(), at.clone());
                said = said.action(
                    phrase(cx, "schemaForm.use", &[("fix", written.into())]),
                    move |_, _, cx| {
                        form.update(cx, |form, cx| {
                            form.set(&at, Some(fix.clone()), cx);
                            form.head_for(at.clone(), false);
                        })
                        .ok();
                    },
                );
            }
            own.entry(at).or_default().push(said);
        }
        for (at, issue) in &self.unread {
            own.entry(at.clone()).or_default().push(issue.clone());
        }
        for (at, rows) in &self.maps {
            if !repeated_keys(rows).is_empty() {
                let issue = Issue::critical(word(cx, "schemaForm.repeatedKey"));
                own.entry(at.clone()).or_default().push(issue);
            }
        }
        for (at, draft) in &self.drafts {
            if !draft.reads && self.draft(at).is_some() {
                let issue = Issue::critical(word(cx, "schemaForm.notJson"));
                own.entry(at.clone()).or_default().push(issue);
            }
        }
        let mut refused: BTreeMap<String, Vec<Issue>> = BTreeMap::new();
        for (at, issue) in &self.refused {
            refused.entry(at.clone()).or_default().push(issue.clone());
            own.entry(at.clone()).or_default();
        }
        // the worst first, each tone in the order found
        let worst_first = |mut issues: Vec<Issue>| {
            issues.sort_by_key(|issue| std::cmp::Reverse(issue.tone));
            issues
        };
        let mut places: Vec<Place> = own
            .into_iter()
            .map(|(at, own)| {
                let refused = refused.remove(&at).unwrap_or_default();
                let pending = worst_first(refused.iter().cloned().chain(own).collect());
                // what is wrong with the value as a whole shows at once
                let all = at.is_empty() || self.submitted || self.touched.contains(&at);
                let shown = if all { pending.clone() } else { worst_first(refused) };
                Place { at, shown, pending }
            })
            .collect();
        places.sort_by_cached_key(|place| self.rank(&place.at));
        places
    }

    /// The text typed at a place, while the value is the one it was typed over.
    pub(super) fn draft(&self, at: &str) -> Option<&SharedString> {
        let draft = self.drafts.get(at)?;
        (draft.over.as_ref() == self.at(at)).then_some(&draft.text)
    }

    /// Keeps the text typed at a place, whose value is set by now where the text reads as one.
    pub(super) fn keep_draft(&mut self, at: &str, text: SharedString, reads: bool, cx: &mut Context<Self>) {
        let over = self.at(at).cloned();
        self.drafts.insert(at.to_owned(), Draft { text, over, reads });
        cx.notify();
    }

    /// What a field finds wrong with its own text, which leaves it without a value; a value past
    /// its bounds is the schema's to say.
    pub(super) fn unread(&mut self, at: &str, issue: Option<Issue>, cx: &mut Context<Self>) {
        match issue.filter(|_| !given(self.at(at))) {
            Some(issue) => self.unread.insert(at.to_owned(), issue),
            None => self.unread.remove(at),
        };
        cx.notify();
    }

    pub(super) fn secret(&self, at: &str) -> Option<&Option<i64>> {
        self.sealed.get(at)
    }

    pub(super) fn opened(&self, at: &str) -> bool {
        self.open.as_deref() == Some(at)
    }

    pub(super) fn open_at(&mut self, at: &str, open: bool, cx: &mut Context<Self>) {
        self.open = open.then(|| at.to_owned());
        cx.notify();
    }

    /// The banner over the fields is drawn, or no more.
    pub(super) fn keep_banner(&mut self, handle: Option<&FocusHandle>) {
        match handle {
            Some(handle) => self.keep("", handle),
            None => {
                self.handles.remove("");
            }
        }
    }

    /// The handle around the field drawn at a place.
    pub(super) fn keep(&mut self, at: &str, handle: &FocusHandle) {
        if self.handles.get(at) != Some(handle) {
            self.handles.insert(at.to_owned(), handle.clone());
        }
    }

    pub(super) fn going(&self) -> bool {
        self.going.is_some()
    }

    /// Takes the focus to the field gone to, or to the nearest one around it, and brings it into
    /// view in the area the form scrolls in.
    pub(super) fn arrive(&mut self, scroll: Option<&ScrollHandle>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((mut at, open)) = self.going.take() else {
            return;
        };
        while !self.handles.contains_key(&at) {
            let Some(end) = at.rfind('/') else { return };
            at.truncate(end);
        }
        let handle = &self.handles[&at];
        window.focus(handle, cx);
        first_stop(handle, window, cx);
        if let (Some(scroll), Some(field)) = (scroll, self.boxes.get(&at)) {
            let (view, field, mut offset) = (scroll.bounds(), field.get(), scroll.offset());
            let room = px(16.0);
            if field.top() < view.top() + room {
                offset.y += view.top() + room - field.top();
            } else if field.bottom() > view.bottom() - room {
                offset.y -= (field.bottom() - view.bottom() + room).min(field.top() - view.top() - room);
            }
            offset.y = offset.y.clamp(-scroll.max_offset().y, px(0.0));
            scroll.set_offset(offset);
        }
        if open {
            self.open_at(&at, true, cx);
        }
        cx.notify();
    }

    fn head_for(&mut self, at: String, open: bool) {
        self.closed.retain(|section| !inside(section, &at));
        let folded = self.folded.iter().flatten();
        self.unfolded |= folded.into_iter().any(|name| path_of(&at).first() == Some(name));
        self.going = Some((at, open));
    }

    /// Whether an inspector's section is open; going to a field in it opens it.
    pub(super) fn section_open(&self, at: &str) -> bool {
        !self.closed.contains(at)
    }

    pub(super) fn open_section(&mut self, at: &str, open: bool, cx: &mut Context<Self>) {
        match open {
            true => self.closed.remove(at),
            false => self.closed.insert(at.to_owned()),
        };
        cx.notify();
    }

    /// The fields put behind the disclosure when the form is first drawn: neither required nor set.
    pub(super) fn fold(&mut self, names: impl IntoIterator<Item = String>) -> &[String] {
        self.folded.get_or_insert_with(|| {
            let schema = field_schema(&self.schema, &self.schema);
            let required = super::read::required(&schema);
            let mut names: Vec<_> = names.into_iter().collect();
            names.retain(|name| !required.contains(name) && !given(value_at(&self.value, std::slice::from_ref(name))));
            names
        })
    }

    /// Whether the fold is open. A folded field that comes to have an issue opens it, and it stays
    /// open once the issue is put right, so the field does not go from under its user.
    pub(super) fn unfolded(&mut self, saying: BTreeSet<String>) -> bool {
        self.unfolded |= saying.iter().any(|name| !self.saying.contains(name));
        self.saying = saying;
        self.unfolded
    }

    pub(super) fn unfold(&mut self, open: bool, cx: &mut Context<Self>) {
        self.unfolded = open;
        cx.notify();
    }

    /// A key for each item of a list, which stays with the item as others are removed and moved.
    pub(super) fn item_keys(&mut self, at: &str, items: usize) -> Vec<u64> {
        let keys = self.keys.entry(at.to_owned()).or_default();
        while keys.len() < items {
            self.next_key += 1;
            keys.push(self.next_key);
        }
        keys.truncate(items);
        keys.clone()
    }

    pub(super) fn add_item(&mut self, at: &str, item: Option<Value>, cx: &mut Context<Self>) {
        let mut items = self.items(at);
        items.push(item.unwrap_or(Value::Null));
        self.set(at, Some(Value::Array(items)), cx);
    }

    pub(super) fn remove_item(&mut self, at: &str, index: usize, cx: &mut Context<Self>) {
        self.rearrange(at, Move::Remove(index), cx);
    }

    pub(super) fn move_item(&mut self, at: &str, from: usize, to: usize, cx: &mut Context<Self>) {
        self.rearrange(at, Move::Move { from, to }, cx);
    }

    fn items(&self, at: &str) -> Vec<Value> {
        self.at(at).and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Changes a list, everything kept by place going with its item.
    fn rearrange(&mut self, at: &str, change: Move, cx: &mut Context<Self>) {
        fn carried<V>(kept: &mut BTreeMap<String, V>, list: &str, change: &Move) {
            let moved = std::mem::take(kept).into_iter();
            *kept = moved
                .filter_map(|(at, one)| Some((change.place(list, &at)?, one)))
                .collect();
        }
        let items = self.items(at);
        let keys = self.item_keys(at, items.len());
        let mut placed: Vec<(usize, Value, u64)> = items
            .into_iter()
            .zip(keys)
            .enumerate()
            .filter_map(|(index, (item, key))| Some((change.index(index)?, item, key)))
            .collect();
        placed.sort_by_key(|(index, ..)| *index);
        let (items, keys) = placed.into_iter().map(|(_, item, key)| (item, key)).unzip();

        carried(&mut self.drafts, at, &change);
        carried(&mut self.unread, at, &change);
        carried(&mut self.maps, at, &change);
        carried(&mut self.keys, at, &change);
        carried(&mut self.sealed, at, &change);
        self.touched = self.touched.iter().filter_map(|one| change.place(at, one)).collect();
        self.refused = std::mem::take(&mut self.refused)
            .into_iter()
            .filter_map(|(one, issue)| Some((change.place(at, &one)?, issue)))
            .collect();
        self.open = self.open.take().and_then(|one| change.place(at, &one));
        self.keys.insert(at.to_owned(), keys);
        self.set(at, Some(Value::Array(items)), cx);
    }

    /// A map's rows: those typed, unless the value has changed elsewhere since.
    pub(super) fn rows(&mut self, at: &str, blank: Option<&Value>) -> Vec<MapRow> {
        let value = value_at(&self.value, &path_of(at));
        let empty = Value::Object(Default::default());
        let same = |rows: &Vec<MapRow>| object_of(rows, blank) == *value.unwrap_or(&empty);
        if !self.maps.get(at).is_some_and(same) {
            let rows = rows_of(value, &mut self.next_key);
            self.maps.insert(at.to_owned(), rows);
        }
        self.maps[at].clone()
    }

    pub(super) fn new_row(&mut self) -> MapRow {
        self.next_key += 1;
        MapRow {
            id: self.next_key,
            key: String::new(),
            value: None,
        }
    }

    pub(super) fn set_rows(&mut self, at: &str, rows: Vec<MapRow>, blank: Option<&Value>, cx: &mut Context<Self>) {
        let value = object_of(&rows, blank);
        self.maps.insert(at.to_owned(), rows);
        self.set(at, Some(value), cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Entity, TestAppContext};
    use serde_json::json;

    use super::*;

    fn form(cx: &mut TestAppContext, schema: Value, value: Value) -> Entity<SchemaFormState> {
        cx.update(|cx| cx.new(|cx| SchemaFormState::new(schema, cx).default_value(value)))
    }

    fn said(form: &SchemaFormState, cx: &App) -> Vec<(String, String)> {
        let shown = form.shown(cx).into_iter();
        shown
            .flat_map(|(at, issues)| {
                issues
                    .into_iter()
                    .map(move |issue| (at.clone(), issue.text.to_string()))
            })
            .collect()
    }

    #[test]
    fn a_place_follows_its_item() {
        let removed = Move::Remove(1);
        assert_eq!(removed.place("/steps", "/steps/0/run").as_deref(), Some("/steps/0/run"));
        assert_eq!(removed.place("/steps", "/steps/1/run"), None);
        assert_eq!(removed.place("/steps", "/steps/2/run").as_deref(), Some("/steps/1/run"));
        assert_eq!(removed.place("/steps", "/stepsize/2").as_deref(), Some("/stepsize/2"));
        let moved = Move::Move { from: 0, to: 2 };
        let to: Vec<_> = (0..4).map(|at| moved.index(at).unwrap()).collect();
        assert_eq!(to, [2, 0, 1, 3]);
        let back = Move::Move { from: 2, to: 0 };
        let to: Vec<_> = (0..4).map(|at| back.index(at).unwrap()).collect();
        assert_eq!(to, [1, 2, 0, 3]);
    }

    #[gpui::test]
    fn an_issue_shows_once_its_field_was_left_and_goes_when_it_is_put_right(cx: &mut TestAppContext) {
        let schema = json!({
            "required": ["name"],
            "properties": {"name": {"type": "string"}, "retries": {"type": "integer", "maximum": 5}}
        });
        let form = form(cx, schema, json!({"retries": 9}));
        form.update(cx, |form, cx| {
            assert!(form.blocking(cx) && form.shown(cx).is_empty());
            form.touch("/name", cx);
            form.touch("/retries", cx);
            assert_eq!(said(form, cx), [("/retries".into(), "Must be at most 5".into())]);
            assert!(!form.submit(cx));
            assert_eq!(said(form, cx).len(), 2);
            form.set("/retries", Some(json!(5)), cx);
            form.set("/name", Some(json!("nightly-export")), cx);
            assert!(form.submit(cx) && form.shown(cx).is_empty());
        });
    }

    #[gpui::test]
    fn what_a_server_refused_moves_with_its_item(cx: &mut TestAppContext) {
        let schema = json!({"properties": {"hosts": {"type": "array", "items": {"type": "string"}}}});
        let form = form(cx, schema, json!({"hosts": ["harbor", "juniper", "larkspur"]}));
        form.update(cx, |form, cx| {
            form.refuse([("/hosts/2", Issue::critical("Does not answer"))], cx);
            form.remove_item("/hosts", 0, cx);
            assert_eq!(said(form, cx), [("/hosts/1".into(), "Does not answer".into())]);
            form.move_item("/hosts", 1, 0, cx);
            assert_eq!(form.value()["hosts"], json!(["larkspur", "juniper"]));
            assert_eq!(said(form, cx), [("/hosts/0".into(), "Does not answer".into())]);
            form.set("/hosts/0", Some(json!("harbor")), cx);
            assert!(form.shown(cx).is_empty());
        });
    }

    #[gpui::test]
    fn a_key_given_twice_is_kept_as_typed_and_said(cx: &mut TestAppContext) {
        let schema = json!({"properties": {"env": {"additionalProperties": {"type": "string"}}}});
        let form = form(cx, schema, json!({"env": {"TEAM": "harbor"}}));
        form.update(cx, |form, cx| {
            let blank = json!("");
            let mut rows = form.rows("/env", Some(&blank));
            let twice = MapRow {
                key: "TEAM".into(),
                ..form.new_row()
            };
            rows.push(twice);
            form.set_rows("/env", rows, Some(&blank), cx);
            assert_eq!(form.value()["env"], json!({"TEAM": "harbor"}));
            assert_eq!(form.rows("/env", Some(&blank)).len(), 2);
            assert!(form.blocking(cx));
            form.set_value(json!({"env": {"TEAM": "juniper"}}), cx);
            assert_eq!(form.rows("/env", Some(&blank)).len(), 1);
        });
    }

    #[gpui::test]
    fn text_that_is_no_json_leaves_the_value_and_stops_the_submit(cx: &mut TestAppContext) {
        let form = form(cx, json!({"properties": {"extra": {}}}), json!({"extra": {"a": 1}}));
        form.update(cx, |form, cx| {
            form.keep_draft("/extra", "{\"a\": ".into(), false, cx);
            assert_eq!(form.value()["extra"], json!({"a": 1}));
            assert!(form.blocking(cx));
            form.set("/extra", Some(json!(2)), cx);
            assert!(form.draft("/extra").is_none() && !form.blocking(cx));
        });
    }

    #[gpui::test]
    fn a_place_reads_with_or_without_its_slash(cx: &mut TestAppContext) {
        let schema = json!({"properties": {"\u{e5}pen": {"type": "integer"}, "name": {"type": "string"}}});
        let form = form(cx, schema, json!({"\u{e5}pen": "x", "name": "a"}));
        form.update(cx, |form, cx| {
            assert_eq!(form.at("name"), Some(&json!("a")));
            form.touch("\u{e5}pen", cx);
            assert_eq!(said(form, cx).len(), 1);
            form.set("\u{e5}pen", Some(json!(1)), cx);
            assert_eq!(form.value()["\u{e5}pen"], json!(1));
            assert!(form.submit(cx));
        });
    }

    #[gpui::test]
    fn a_form_starts_over_and_takes_another_schema(cx: &mut TestAppContext) {
        let schema = json!({"required": ["name"], "properties": {"name": {"type": "string"}}});
        let form = form(cx, schema, json!({}));
        form.update(cx, |form, cx| {
            form.refuse([("/name", Issue::critical("Taken"))], cx);
            assert!(!form.submit(cx) && !form.shown(cx).is_empty());
            form.reset(None, cx);
            assert!(form.shown(cx).is_empty() && form.blocking(cx));
            form.set_schema(json!({"properties": {"name": {"type": "string"}}}), cx);
            assert!(form.submit(cx));
        });
    }
}

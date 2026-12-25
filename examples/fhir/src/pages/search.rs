//! FHIR search against the server: a query typed in one line and run with Enter, its matches listed
//! or shown as the Bundle the server answers, and beside them the searches kept or the parameters
//! the type is searched by.

use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, ApiLink, Banner, BannerTone, Button, Cell, CodeCompletion, CodeEditor, CodeEditorEvent, CodeEditorState,
    CodeLanguage, CodeVariant, Column, CompletionKind, ControlSize, Dialog, DialogClose, DialogConfirm, DialogWidth,
    IconButton, InputEvent, InputState, Menu, MenuItem, Moved, PageHeader, PaneHeader, RowAction, Segment, Segmented,
    ShellPage, SplitPane, StackPlace, Table, TextField, Toast, icons, now, row, zone,
};
use tidevann_shared::{Demo as _, Frame};

use super::{dressed, list, pane};
use crate::app::{Fhir, Hand};
use crate::data::model::{Severity, last_updated};
use crate::data::search::{RESULT_PARAMS, SearchParam, params_of, read_query, search};
use crate::data::server::{SERVER_BASE, SavedSearch};
use crate::data::types::TYPE_NAMES;
use crate::js::{base36, number_to_string};
use crate::json::pretty;
use crate::ui::{count, state_cell, state_of, title_of, when};

const EXAMPLES: [(&str, &str); 8] = [
    (
        "Women born before 1970",
        "Patient?gender=female&birthdate=lt1970-01-01&_sort=birthdate",
    ),
    ("Patients in Troms\u{f8}", "Patient?address-city=Troms&_sort=family"),
    (
        "High systolic pressure",
        "Observation?code=http://loinc.org|8480-6&value-quantity=ge150&_sort=-date",
    ),
    (
        "One patient\u{2019}s weights",
        "Observation?patient=Patient/pat-002&code=29463-7&_sort=date",
    ),
    ("Active hypertension", "Condition?code=38341003&clinical-status=active"),
    ("Visits this fall", "Encounter?date=ge2026-09-01&_count=10"),
    ("Draft libraries", "Library?status=draft"),
    ("How many observations", "Observation?_summary=count"),
];

/// A match as its row reads.
#[derive(Clone)]
struct Match {
    key: SharedString,
    title: SharedString,
    state: Option<String>,
    updated: SharedString,
}

/// What a search came to.
pub struct Found {
    kind: String,
    query: String,
    pub total: usize,
    offset: f64,
    count: f64,
    matches: Rc<Vec<Match>>,
    issues: Vec<(Severity, String)>,
}

/// The query being kept, and its name as it is typed.
pub struct Naming {
    name: Entity<InputState>,
    query: String,
    busy: bool,
}

pub struct Finder {
    pub query: SharedString,
    /// The query last run.
    pub ran: String,
    pub editor: Entity<CodeEditorState>,
    /// The type's parameters stand beside the matches, not the searches kept.
    pub parameters: bool,
    as_bundle: bool,
    bundle: Entity<CodeEditorState>,
    pub found: Option<Found>,
    /// What was searched: the query, the matches a page holds, and the server's revision.
    asked: Option<(String, u32, usize)>,
    working: Option<Task<()>>,
    naming: Option<Naming>,
    /// The searches as just put, until the server has kept them.
    held: Option<Vec<SavedSearch>>,
}

/// A query as it is run: on one line, with no room around it.
fn plain(query: &str) -> String {
    query.replace('\n', "").trim().to_owned()
}

impl Finder {
    pub fn new(window: &mut Window, cx: &mut Context<Fhir>) -> Self {
        let query = SharedString::from(EXAMPLES[0].1);
        let editor = cx.new(|cx| CodeEditorState::new(query.clone(), window, cx));
        cx.subscribe(&editor, |app, editor, event, cx| {
            match event {
                CodeEditorEvent::Change => app.finder.query = editor.read(cx).text(cx),
                CodeEditorEvent::Run => app.finder.run(),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        Self {
            ran: query.to_string(),
            query,
            editor,
            parameters: false,
            as_bundle: false,
            bundle: cx.new(|cx| CodeEditorState::new("", window, cx)),
            found: None,
            asked: None,
            working: None,
            naming: None,
            held: None,
        }
    }

    pub fn write(&mut self, query: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        self.query = query.into();
        let text = self.query.clone();
        self.editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    }

    fn run(&mut self) {
        self.ran = plain(&self.query);
    }

    /// Runs a query, and has the line say it.
    fn show(&mut self, query: &str, window: &mut Window, cx: &mut App) {
        self.write(query.to_owned(), window, cx);
        self.run();
    }

    /// The matches from `offset` on.
    fn turn(&mut self, offset: f64, window: &mut Window, cx: &mut App) {
        let Some(found) = &self.found else { return };
        let (_, params) = read_query(&found.query);
        let rest = params.into_iter().filter(|(name, _)| name != "_offset");
        let from = (offset != 0.0).then(|| ("_offset".to_owned(), number_to_string(offset)));
        let params: Vec<String> = rest
            .chain(from)
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let mark = if params.is_empty() { "" } else { "?" };
        let query = format!("{}{mark}{}", found.kind, params.join("&"));
        self.show(&query, window, cx);
    }
}

impl Fhir {
    /// Runs the query last run, where it was not yet run on what the server holds.
    pub fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.prefs.page_size;
        let asked = (self.finder.ran.clone(), size, self.backend.revision);
        if self.finder.asked.as_ref() == Some(&asked) {
            return;
        }
        self.finder.asked = Some(asked.clone());
        let rows = self.held().rows;
        let work = cx.background_executor().spawn(async move {
            let found = search(&rows, &asked.0, f64::from(size));
            let text = pretty(&found.bundle);
            (found, text)
        });
        self.finder.working = Some(cx.spawn_in(window, async move |app, cx| {
            let (found, text) = work.await;
            let told = app.update_in(cx, |app, window, cx| {
                let matches = found.matches.iter().map(|row| Match {
                    key: row.id.clone().into(),
                    title: title_of(&row.resource).into(),
                    state: state_of(&row.resource),
                    updated: last_updated(&row.resource).unwrap_or_default().into(),
                });
                app.finder.found = Some(Found {
                    matches: Rc::new(matches.collect()),
                    issues: found
                        .issues
                        .into_iter()
                        .map(|issue| (issue.severity, issue.message))
                        .collect(),
                    kind: found.kind,
                    query: found.query,
                    total: found.total,
                    offset: found.offset,
                    count: found.count,
                });
                let editor = app.finder.bundle.clone();
                editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
                cx.notify();
            });
            told.ok();
        }));
    }

    fn searches(&self) -> &[SavedSearch] {
        self.finder.held.as_deref().unwrap_or(self.backend.searches())
    }

    /// Has the server keep the searches, shown as they will be at once.
    fn keep_searches(
        &mut self,
        searches: Vec<SavedSearch>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finder.held = Some(searches.clone());
        self.ask(
            move |server, _| server.keep_searches(searches),
            move |app, (), window, cx| {
                // a later order is still on its way
                if app.finder.held.as_deref() == Some(app.backend.searches()) {
                    app.finder.held = None;
                }
                then(app, window, cx);
            },
            window,
            cx,
        );
    }

    fn name_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = Frame::input(window, cx);
        cx.subscribe_in(&name, window, |app, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                app.save_search(window, cx);
            }
        })
        .detach();
        self.finder.naming = Some(Naming {
            name,
            query: self.finder.query.to_string(),
            busy: false,
        });
    }

    fn save_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.finder.naming.as_mut().filter(|naming| !naming.busy) else {
            return;
        };
        let label = naming.name.read(cx).value().trim().to_owned();
        if label.is_empty() {
            return;
        }
        naming.busy = true;
        let one = SavedSearch {
            id: format!("saved-{}", base36(now(cx))),
            label: label.clone(),
            query: plain(&naming.query),
        };
        let mut searches = self.searches().to_vec();
        searches.push(one);
        let then = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            app.finder.naming = None;
            app.finder.parameters = false;
            Toast::new(format!("Saved as {label}"))
                .kind(sokkel_gpui::ToastKind::Success)
                .show(window, cx);
        };
        self.keep_searches(searches, then, window, cx);
    }

    fn drop_search(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut searches = self.searches().to_vec();
        let Some(at) = searches.iter().position(|one| one.id == id) else {
            return;
        };
        let gone = searches.remove(at);
        let then = move |_: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            Toast::new(format!("{} removed from Saved", gone.label)).show(window, cx);
        };
        self.keep_searches(searches, then, window, cx);
    }

    fn move_search(&mut self, moved: &Moved, window: &mut Window, cx: &mut Context<Self>) {
        let mut searches = self.searches().to_vec();
        if moved.from >= searches.len() || moved.to >= searches.len() {
            return;
        }
        let one = searches.remove(moved.from);
        searches.insert(moved.to, one);
        self.keep_searches(searches, |_, _, _| {}, window, cx);
    }
}

fn known(kind: &str) -> bool {
    TYPE_NAMES.contains(&kind)
}

/// The names a query completes from: the types, and the type's parameters.
fn words(kind: &str) -> Vec<CodeCompletion> {
    let types = TYPE_NAMES.iter().map(|name| {
        CodeCompletion::new(*name)
            .detail("resource type")
            .kind(CompletionKind::Type)
    });
    let params = params_of(kind).into_iter().chain(RESULT_PARAMS);
    let params = params.map(|param| {
        CodeCompletion::new(param.name)
            .detail(param.kind.key())
            .info(param.doc)
            .kind(CompletionKind::Property)
    });
    types.chain(params).collect()
}

fn header(app: &Fhir, hand: &Hand) -> PageHeader {
    let page = &app.finder;
    let query = plain(&page.query);
    let already = app.searches().iter().find(|one| one.query == query);
    let waits = match already {
        Some(one) => Some(format!("Saved as {}.", one.label)),
        None if query.is_empty() => Some("Write a query first.".to_owned()),
        None => None,
    };
    let examples = EXAMPLES.map(|(name, query)| {
        let show = hand.press(move |app, window, cx| app.finder.show(query, window, cx));
        MenuItem::action(name, show).into()
    });
    let examples = Menu::new("examples", examples)
        .align(Align::End)
        .trigger(|menu, _, cx| {
            Button::new("examples", "Examples")
                .icon(icons::BOOK_OPEN)
                .outline()
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        });
    let header = PageHeader::new("header", "Search").description(
        "Search the server with FHIR search parameters: a resource type, then its parameters, as in \
         Patient?gender=female&birthdate=lt1970. Enter runs the query.",
    );
    let header = match &page.found {
        Some(found) => header.action(
            ApiLink::new("api", format!("/{}", found.query)).copy_value(format!("{SERVER_BASE}/{}", found.query)),
        ),
        None => header,
    };
    header
        .action(
            Button::new("save", "Save")
                .icon(icons::BOOKMARK_PLUS)
                .outline()
                .size(ControlSize::Sm)
                .reason(waits.map(Into::into))
                .on_click(hand.press(Fhir::name_search)),
        )
        .action(examples)
}

fn matches(app: &Fhir, hand: &Hand, cx: &App) -> gpui::Div {
    let page = &app.finder;
    let (from, size, total) = page
        .found
        .as_ref()
        .map_or((0.0, 0.0, 0), |found| (found.offset, found.count, found.total));
    let title = page
        .found
        .as_ref()
        .map_or("Matches".to_owned(), |found| format!("{} matches", found.kind));
    let last = size == 0.0 || from + size >= total as f64;
    let turn = |id: &'static str, icon, label: &'static str, to: f64, waits: Option<&'static str>| {
        IconButton::new(id, icon, label)
            .size(ControlSize::Sm)
            .reason(waits.map(Into::into))
            .on_click(hand.press(move |app, window, cx| app.finder.turn(to, window, cx)))
    };
    let view = Segmented::new(
        "view",
        "Show",
        [Segment::new("table", "Table"), Segment::new("bundle", "Bundle")],
    )
    .value(SharedString::from(if page.as_bundle { "bundle" } else { "table" }))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.finder.as_bundle = to == "bundle"));
    let header = PaneHeader::new()
        .title(title)
        .meta(page.found.as_ref().map(|_| count(total, "match").into()))
        .action(turn(
            "previous",
            icons::CHEVRON_LEFT,
            "Previous page",
            (from - size).max(0.0),
            (from == 0.0).then_some("This is the first page."),
        ))
        .action(turn(
            "next",
            icons::CHEVRON_RIGHT,
            "Next page",
            from + size,
            last.then_some("This is the last page."),
        ))
        .action(view);
    if page.as_bundle {
        let editor = dressed(CodeEditor::new(&page.bundle, "Search result"), &app.prefs)
            .language(CodeLanguage::Json)
            .variant(CodeVariant::Pane)
            .read_only(true)
            .folding(true)
            .search(true);
        return pane(header, editor);
    }
    let zone = zone(cx);
    let columns = [
        Column::new("title", "Resource", |row: &Match| Cell::text(row.title.clone())).share(px(192.0), 2.0),
        Column::new("key", "Key", |row: &Match| Cell::code(row.key.clone())).share(px(160.0), 1.0),
        Column::drawn("state", "State", |row: &Match, _, cx| {
            state_cell(&row.key, row.state.clone(), cx)
        })
        .width(px(128.0)),
        Column::new("updated", "Updated", move |row: &Match| {
            Cell::text(when(&row.updated, &zone))
        })
        .width(px(176.0)),
    ];
    let rows = page
        .found
        .as_ref()
        .map(|found| found.matches.clone())
        .unwrap_or_default();
    let table = Table::new("matches", "Matches", rows, |row: &Match| row.key.clone(), columns)
        .unframed()
        .bar(false)
        .min_width(None)
        .on_open(hand.hear(|app, row: &Match, _, _| app.go(&format!("resources/{}", row.key))))
        .chevron()
        .empty(if total > 0 {
            format!("{} match; _summary=count lists none.", count(total, "resource"))
        } else {
            "Nothing matches the query.".to_owned()
        })
        .fill();
    pane(header, table)
}

fn saved(app: &Fhir, hand: &Hand) -> Table<SavedSearch> {
    let columns = [
        Column::new("label", "Name", |one: &SavedSearch| Cell::text(one.label.clone()))
            .share(px(128.0), 1.0)
            .stack(StackPlace::Primary),
        Column::new("query", "Query", |one: &SavedSearch| {
            Cell::code(one.query.clone()).muted()
        })
        .share(px(160.0), 1.6)
        .stack(StackPlace::Secondary),
    ];
    let acts = hand.clone();
    list(
        "saved",
        "Saved searches",
        app.searches().to_vec(),
        |one| one.id.clone().into(),
        columns,
    )
    .named(|one| one.label.clone())
    .auto_rows()
    .on_move(hand.hear(|app, moved: &Moved, window, cx| app.move_search(moved, window, cx)))
    .on_open(hand.hear(|app, one: &SavedSearch, window, cx| app.finder.show(&one.query, window, cx)))
    .actions(move |one| {
        let id = one.id.clone();
        let remove = acts.act(move |app, window, cx| app.drop_search(&id, window, cx));
        vec![
            RowAction::new("Remove", remove)
                .icon(icons::TRASH_2)
                .inline()
                .destructive(),
        ]
    })
    .empty(
        "No search is saved. Save keeps the query above here, to run again; drag a saved search by its grip to order \
         them.",
    )
    .fill()
}

fn parameters(kind: &str, hand: &Hand) -> Table<SearchParam> {
    let columns = [
        Column::new("name", "Parameter", |param: &SearchParam| Cell::code(param.name))
            .width(px(144.0))
            .stack(StackPlace::Primary),
        Column::new("type", "Type", |param: &SearchParam| Cell::text(param.kind.key()))
            .width(px(96.0))
            .stack(StackPlace::Secondary),
        Column::new("doc", "What it matches", |param: &SearchParam| Cell::text(param.doc)).share(px(160.0), 1.0),
        Column::new("expression", "FHIRPath", |param: &SearchParam| {
            Cell::code(param.expression)
        })
        .share(px(160.0), 1.0),
    ];
    let rows: Vec<SearchParam> = if known(kind) {
        params_of(kind).into_iter().chain(RESULT_PARAMS).collect()
    } else {
        Vec::new()
    };
    list(
        "parameters",
        "Search parameters",
        rows,
        |param| param.name.into(),
        columns,
    )
    .on_open(hand.hear(|app, param: &SearchParam, window, cx| {
        let query = app.finder.query.clone();
        let base = query.strip_suffix(['?', '&']).unwrap_or(&query);
        let joins = if base.contains('?') { '&' } else { '?' };
        let query = format!("{base}{joins}{}=", param.name);
        app.finder.write(query, window, cx);
    }))
    .empty("Name a resource type to see its parameters.")
    .fill()
}

pub fn draw(app: &Fhir, hand: &Hand, cx: &Context<Fhir>) -> impl IntoElement + use<> {
    let page = &app.finder;
    let (kind, _) = read_query(&page.query);
    let line = CodeEditor::new(&page.editor, "Query")
        .variant(CodeVariant::Line)
        .completions(words(&kind))
        .placeholder("Patient?name=ada");
    let run = Button::new("run", "Search")
        .icon(icons::SEARCH)
        .on_click(hand.press(|app, _, _| app.finder.run()));
    let line = row()
        .flex_none()
        .gap(px(8.0))
        .child(div().flex_1().min_w_0().child(line))
        .child(run);
    let issues = page
        .found
        .as_ref()
        .filter(|found| !found.issues.is_empty())
        .map(|found| {
            let said: Vec<&str> = found.issues.iter().map(|(_, message)| message.as_str()).collect();
            let bad = found.issues.iter().any(|(severity, _)| *severity == Severity::Error);
            let tone = if bad { BannerTone::Critical } else { BannerTone::Warning };
            div()
                .flex_none()
                .child(Banner::new("issues", said.join(" ")).tone(tone))
        });

    let side = Segmented::new(
        "side",
        "Beside the matches",
        [Segment::new("saved", "Saved"), Segment::new("parameters", "Parameters")],
    )
    .value(SharedString::from(if page.parameters { "parameters" } else { "saved" }))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.finder.parameters = to == "parameters"));
    let beside = if page.parameters {
        let title = if known(&kind) {
            format!("{kind} parameters")
        } else {
            "Parameters".to_owned()
        };
        pane(PaneHeader::new().title(title).action(side), parameters(&kind, hand))
    } else {
        let many = app.searches().len().to_string();
        let header = PaneHeader::new().title("Saved").meta(Some(many.into())).action(side);
        pane(header, saved(app, hand))
    };
    let split = SplitPane::new("search-split", matches(app, hand, cx), beside)
        .default_share(0.62)
        .limits(0.35, 0.8);
    ShellPage::new()
        .fill()
        .child(header(app, hand))
        .child(line)
        .children(issues)
        .child(div().flex_1().min_h_0().child(split))
}

/// The dialog that names the query being kept, while it stands.
pub fn naming(app: &Fhir, hand: &Hand, cx: &App) -> Option<Dialog> {
    let naming = app.finder.naming.as_ref()?;
    let empty = naming.name.read(cx).value().trim().is_empty();
    let confirm = DialogConfirm::new("Save", hand.press(Fhir::save_search))
        .busy(naming.busy)
        .busy_label("Saving")
        .reason(empty.then(|| "Name the search first.".into()));
    let name = TextField::new(&naming.name, "Name").placeholder("Women born before 1970");
    let dialog = Dialog::new("save-search", "Save search")
        .description(naming.query.clone())
        .width(DialogWidth::Sm)
        .fit_on_phone()
        .confirm(confirm)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.finder.naming = None))
        .child(name);
    Some(dialog)
}

//! The server's CQL libraries, and one of them in the editor: saving checks that the library
//! declares itself, and an active version's content is fixed until its version is raised.

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{
    ApiLink, Button, Cell, Chip, CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage, CodeMark, CodeVariant,
    Column, ControlSize, MarkPlace, MarkTone, PageHeader, PaneHeader, ShellPage, SplitPane, StackPlace, Table, TextExt,
    TextRole, Weight, icons, now, row, scroll_area, tokens, zone,
};
use tidevann_shared::Demo as _;

use super::panel::{against, compared, diff, versions_of};
use super::resource::Foot;
use super::{dressed, issue_marks, list, missing, pane};
use crate::app::{Fhir, Hand, Place, refused, told};
use crate::data::model::{field, from_base64, id_of, last_updated, to_base64, version_of};
use crate::data::seed::{LIBRARY_BASE, LIBRARY_TYPE};
use crate::data::server::{SERVER_BASE, SERVER_NAME, Stored, Version};
use crate::data::validate::cql_header;
use crate::editing::Draft;
use crate::js::iso_instant;
use crate::ui::{count, when};

/// The library open.
pub struct Library {
    id: String,
    state: Entity<CodeEditorState>,
    stored: Option<Value>,
    base: SharedString,
    busy: bool,
    /// What the server said at the last save, until the text changes.
    marks: Vec<CodeMark>,
    compared: Option<i64>,
}

impl Library {
    fn key(&self) -> String {
        format!("Library/{}", self.id)
    }

    /// The key its unsaved text is kept under, beside that of the resource it is in.
    fn draft_key(&self) -> String {
        format!("{}#cql", self.key())
    }

    fn says(&self, name: &str) -> String {
        self.stored
            .as_ref()
            .map(|stored| text_of(stored, name))
            .unwrap_or_default()
    }

    /// Whether the text changes a version that is active, whose content is fixed.
    fn frozen(&self, text: &str) -> bool {
        let Some(header) = cql_header(text) else { return false };
        // a declaration without a version keeps the stored one
        let kept = header.version.is_none_or(|version| version == self.says("version"));
        self.says("status") == "active" && kept && self.base.as_ref() != text
    }
}

fn text_of(resource: &Value, name: &str) -> String {
    let text = field(resource, name).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

/// A Library's CQL; empty when it carries none.
pub fn cql_of(resource: &Value) -> String {
    let content = field(resource, "content").and_then(Value::as_array);
    let cql = content.and_then(|all| all.iter().find(|one| one["contentType"] == "text/cql"));
    let data = cql.and_then(|one| one["data"].as_str());
    data.and_then(from_base64).unwrap_or_default()
}

impl Fhir {
    pub fn open_library(&mut self, place: &Place, window: &mut Window, cx: &mut Context<Self>) {
        let Place::Library(id) = place else {
            self.library = None;
            return;
        };
        if self.library.as_ref().is_none_or(|open| open.id != *id) {
            let state = cx.new(|cx| CodeEditorState::new("", window, cx));
            let typed = id.clone();
            cx.subscribe(&state, move |app, state, event, cx| {
                if matches!(event, CodeEditorEvent::Change) {
                    let text = state.read(cx).text(cx);
                    app.type_library(&typed, &text);
                    cx.notify();
                }
            })
            .detach();
            self.library = Some(Library {
                id: id.clone(),
                state,
                stored: None,
                base: SharedString::default(),
                busy: false,
                marks: Vec::new(),
                compared: None,
            });
        }
        let Some(open) = &mut self.library else { return };
        let stored = self.backend.resources.get(&open.key()).map(|row| &row.resource);
        if open.stored.as_ref() != stored {
            open.base = stored.map(cql_of).unwrap_or_default().into();
            open.stored = stored.cloned();
        }
        let text = match self.editing.draft(&open.draft_key()) {
            Some(draft) => SharedString::from(draft.text.clone()),
            None => open.base.clone(),
        };
        if open.state.read(cx).text(cx) != text {
            open.state.update(cx, |state, cx| state.set_text(text, window, cx));
        }
    }

    fn type_library(&mut self, id: &str, text: &str) {
        let Some(open) = self.library.as_mut().filter(|open| open.id == id) else {
            return;
        };
        let key = open.draft_key();
        let version = open.stored.as_ref().map_or(0.0, version_of);
        let draft = (open.base.as_ref() != text).then(|| Draft {
            text: text.to_owned(),
            read_at: self.editing.draft(&key).map_or(version, |draft| draft.read_at),
        });
        open.marks.clear();
        self.editing.set_draft(&key, draft);
    }

    pub fn library_foot(&self) -> Foot {
        let open = self.library.as_ref()?;
        let version = version_of(open.stored.as_ref()?);
        let note = format!(
            "{} {} \u{b7} saved as version {version}",
            open.says("name"),
            open.says("version")
        );
        Some((note, self.editing.draft(&open.draft_key()).is_some()))
    }

    fn make_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.making = true;
        let rows = self.backend.resources.rows().iter();
        let taken: Vec<String> = rows
            .filter(|row| row.kind == "Library")
            .map(|row| text_of(&row.resource, "name"))
            .collect();
        let free = (1..).find(|n| !taken.contains(&format!("NewLibrary{n}"))).unwrap_or(1);
        let name = format!("NewLibrary{free}");
        let cql = format!(
            "library {name} version '0.1.0'\n\nusing FHIR version '4.0.1'\n\ncontext Patient\n\ndefine \"In Population\":\n  true\n"
        );
        let resource = json!({
            "resourceType": "Library",
            "url": format!("{LIBRARY_BASE}/{name}"),
            "version": "0.1.0",
            "name": name,
            "title": format!("New library {free}"),
            "status": "draft",
            "type": { "coding": [{ "system": LIBRARY_TYPE, "code": "logic-library" }] },
            "content": [{ "contentType": "text/cql", "data": to_base64(&cql) }],
        });
        self.ask(
            move |server, now| server.create("Library", &resource, now),
            |app, answer, window, cx| {
                app.making = false;
                match answer {
                    Ok(made) => app.go(&format!("cql/{}", id_of(&made.resource))),
                    Err(why) => refused("Not created", why.message(), window, cx),
                }
            },
            window,
            cx,
        );
    }

    /// Saves the library open, with another status where one is given.
    pub fn save_library(&mut self, status: Option<&'static str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.library.as_mut().filter(|open| !open.busy) else {
            return;
        };
        let Some(stored) = open.stored.clone() else { return };
        let text = open.state.read(cx).text(cx);
        let Some(header) = cql_header(&text) else {
            let why = "The library does not declare itself on its first line.";
            return refused("Not saved", why, window, cx);
        };
        let was = open.says("version");
        if status.is_none() && open.frozen(&text) {
            let why =
                format!("Version {was} is active, so its content is fixed. Raise the version in the declaration.");
            return refused("Not saved", why, window, cx);
        }
        let raised = header.version.as_ref().is_some_and(|version| *version != was);
        let now_is = open.says("status");
        // a new version of an active library starts as a draft, to be published again
        let next = match status {
            Some(status) => status.to_owned(),
            None if raised && now_is == "active" => "draft".to_owned(),
            None => now_is,
        };
        let mut resource = stored.clone();
        resource["name"] = json!(header.name);
        if let Some(version) = &header.version {
            resource["version"] = json!(version);
        }
        resource["url"] = json!(format!("{LIBRARY_BASE}/{}", header.name));
        resource["status"] = json!(next);
        resource["date"] = json!(iso_instant(now(cx)));
        resource["content"] = json!([{ "contentType": "text/cql", "data": to_base64(&text) }]);
        open.busy = true;
        let (id, key, draft_key) = (open.id.clone(), open.key(), open.draft_key());
        let version = version_of(&stored);
        let read_at = self.editing.draft(&draft_key).map_or(version, |draft| draft.read_at);
        let asked = id.clone();
        self.ask(
            move |server, now| server.update("Library", &asked, &resource, read_at, now),
            move |app, answer, window, cx| {
                let open = app.library.as_mut().filter(|open| open.id == id);
                match answer {
                    Ok(kept) => {
                        if let Some(open) = open {
                            open.busy = false;
                        }
                        app.editing.set_draft(&draft_key, None);
                        let title = match status {
                            Some(_) => format!("{} {} published", header.name, header.version.unwrap_or_default()),
                            None => format!("Saved as version {}", version_of(&kept.resource)),
                        };
                        told(title, format!("{key} on {SERVER_NAME}"), window, cx);
                    }
                    Err(why) => {
                        if let Some(open) = open {
                            open.busy = false;
                            open.marks = issue_marks(&why.issues);
                            // the text has no such value: what is about one is about the declaration
                            for mark in &mut open.marks {
                                if matches!(mark.place, MarkPlace::Path(_)) {
                                    mark.place = MarkPlace::Line(header.line);
                                }
                            }
                        }
                        refused("Not saved", why.message(), window, cx);
                    }
                }
            },
            window,
            cx,
        );
    }
}

fn columns(cx: &App) -> [Column<Stored>; 6] {
    let zone = zone(cx);
    let says = |name: &'static str| move |row: &Stored| SharedString::from(text_of(&row.resource, name));
    let titled = |row: &Stored| {
        let title = [text_of(&row.resource, "title"), text_of(&row.resource, "name")];
        let title = title.into_iter().find(|title| !title.is_empty());
        title.unwrap_or_else(|| id_of(&row.resource))
    };
    let updated = |row: &Stored| last_updated(&row.resource).unwrap_or_default();
    [
        Column::new("title", "Title", move |row: &Stored| Cell::text(titled(row)))
            .share(px(192.0), 2.0)
            .sort(says("title")),
        Column::new("name", "Name", move |row: &Stored| Cell::code(says("name")(row)))
            .share(px(160.0), 1.0)
            .sort(says("name")),
        Column::new("version", "Version", move |row: &Stored| {
            Cell::code(says("version")(row))
        })
        .width(px(96.0)),
        Column::drawn("status", "State", move |row: &Stored, _, cx| {
            let status = text_of(&row.resource, "status");
            let status = if status.is_empty() { "unknown" } else { &status };
            Cell::element(Chip::status(
                SharedString::from(format!("state-{}", row.id)),
                status,
                cx,
            ))
        })
        .width(px(112.0))
        .sort(says("status")),
        Column::new("lines", "Lines", |row: &Stored| {
            Cell::text(cql_of(&row.resource).split('\n').count().to_string())
        })
        .width(px(80.0))
        .end(),
        Column::new("updated", "Updated", move |row: &Stored| {
            Cell::text(when(&updated(row), &zone))
        })
        .width(px(176.0))
        .sort(move |row: &Stored| SharedString::from(updated(row))),
    ]
}

/// The server's CQL libraries, each opening in the editor.
pub fn libraries(app: &Fhir, hand: &Hand, cx: &Context<Fhir>) -> impl IntoElement + use<> {
    let rows = app.backend.resources.rows().iter().filter(|row| row.kind == "Library");
    let header = PageHeader::new("header", "CQL")
        .description(
            "Clinical Quality Language libraries, kept on the server as Library resources. Each save is a new \
             version, and any two can be compared.",
        )
        .action(ApiLink::new("api", "/Library").copy_value(format!("{SERVER_BASE}/Library")))
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .size(ControlSize::Sm)
                .busy(app.making)
                .on_click(hand.press(Fhir::make_library)),
        );
    let table = Table::new(
        "libraries",
        "CQL libraries",
        rows.cloned().collect::<Vec<_>>(),
        |row: &Stored| SharedString::from(row.id.clone()),
        columns(cx),
    )
    .on_open(hand.hear(|app, row: &Stored, _, _| app.go(&format!("cql/{}", id_of(&row.resource)))))
    .chevron()
    .min_width(Some(px(704.0)))
    .empty("The server holds no libraries. New makes one.")
    .fill();
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}

fn header(app: &Fhir, open: &Library, text: &str, hand: &Hand, cx: &Context<Fhir>) -> PageHeader {
    let key = open.key();
    let back = hand.go("cql");
    let Some(stored) = &open.stored else {
        return PageHeader::new("header", key)
            .on_back(move |_, window, cx| back(window, cx))
            .back_label("All libraries");
    };
    let title = [open.says("title"), open.says("name"), key.clone()];
    let title = title.into_iter().find(|title| !title.is_empty()).unwrap_or_default();
    let status = open.says("status");
    let (declared, frozen) = (cql_header(text).is_some(), open.frozen(text));
    let draft = open.draft_key();
    let dirty = app.editing.draft(&draft).is_some();
    let button = |id: &'static str, label: &'static str| Button::new(id, label).size(ControlSize::Sm);
    let resource = hand.go(format!("resources/{key}"));
    let saved = when(&last_updated(stored).unwrap_or_default(), &zone(cx));
    let header = PageHeader::new("header", title)
        .code(format!("{}|{}", open.says("name"), open.says("version")))
        .on_back(move |_, window, cx| back(window, cx))
        .back_label("All libraries")
        .meta(Chip::status("state", &status, cx))
        .meta(format!("Version {}", version_of(stored)))
        .meta(saved)
        .action(ApiLink::new("api", format!("/{key}")).copy_value(format!("{SERVER_BASE}/{key}")))
        .action(
            button("resource", "Library resource")
                .outline()
                .on_click(move |_, window, cx| resource(window, cx)),
        )
        .action(
            button("revert", "Revert")
                .icon(icons::ROTATE_CCW)
                .outline()
                .reason((!dirty).then(|| "Nothing to revert.".into()))
                .on_click(hand.press(move |app, _, _| app.editing.set_draft(&draft, None))),
        );
    let header = if status == "draft" {
        header.action(
            button("publish", "Publish")
                .icon(icons::UPLOAD)
                .outline()
                .reason((!declared).then(|| "The library does not declare itself.".into()))
                .on_click(hand.press(|app, window, cx| app.save_library(Some("active"), window, cx))),
        )
    } else {
        header
    };
    let waits = match (dirty, frozen) {
        (false, _) => Some("Nothing changed."),
        (true, true) => Some("An active version is fixed: raise the version first."),
        _ => None,
    };
    header.action(
        button("save", "Save")
            .icon(icons::SAVE)
            .busy(open.busy)
            .reason(waits.map(Into::into))
            .on_click(hand.press(|app, window, cx| app.save_library(None, window, cx))),
    )
}

/// Every version of the library, the one compared marked.
fn versions(open: &Library, rows: Vec<Version>, shown: Option<&Version>, hand: &Hand, cx: &App) -> gpui::Div {
    let zone = zone(cx);
    let columns = [
        Column::new("v", "Version", |row: &Version| {
            Cell::code(format!("v{}", row.version_id))
        })
        .width(px(48.0))
        .stack(StackPlace::Lead),
        Column::drawn("status", "State", |row: &Version, window, cx| {
            let id = SharedString::from(format!("state-{}", row.id));
            Cell::element(match &row.resource {
                None => div().flex().child(Chip::status(id, "delete", cx)).into_any_element(),
                Some(resource) => row_of(resource, id, window, cx).into_any_element(),
            })
        })
        .width(px(144.0))
        .stack(StackPlace::Primary),
        Column::new("when", "Saved", move |row: &Version| {
            Cell::text(format!("{}, {}", row.by, when(&row.at, &zone)))
        })
        .share(px(160.0), 1.0)
        .stack(StackPlace::Secondary),
    ];
    let many = count(rows.len(), "version");
    let id = SharedString::from(format!("versions-{}", open.id));
    let rows = list(id, "Versions", rows, |row| row.id.clone().into(), columns)
        .named(|row| format!("Version {}", row.version_id))
        .opened(shown.map(|version| version.id.clone().into()))
        .on_open(hand.hear(|app, row: &Version, _, _| {
            if let Some(open) = &mut app.library {
                open.compared = Some(row.version_id);
            }
        }))
        .fill();
    pane(PaneHeader::new().title("Versions").meta(Some(many.into())), rows)
}

fn row_of(resource: &Value, id: SharedString, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    let version = div().code_role(&t, TextRole::Body).weight(&t, Weight::Medium);
    row()
        .gap(px(4.0))
        .child(version.child(text_of(resource, "version")))
        .child(Chip::status(id, &text_of(resource, "status"), cx))
}

pub fn draw(
    app: &Fhir,
    open: &Library,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Fhir>,
) -> impl IntoElement + use<> {
    let key = open.key();
    let text = open.state.read(cx).text(cx);
    let page = ShellPage::new().fill().child(header(app, open, &text, hand, cx));
    if open.stored.is_none() {
        return page.child(missing(format!("The server holds no {key}.")));
    }
    let declared = cql_header(&text);
    let mut marks = Vec::new();
    match &declared {
        None => {
            let why = "A library starts by declaring itself: library Name version '1.0.0'.";
            marks.push(CodeMark::new(MarkPlace::Line(1), MarkTone::Error).message(why));
        }
        Some(header) if open.frozen(&text) => {
            let why = format!(
                "{} is active, so its content is fixed. Raise the version to save a change.",
                open.says("version")
            );
            marks.push(CodeMark::new(MarkPlace::Line(header.line), MarkTone::Warning).message(why));
        }
        _ => {}
    }
    marks.extend(open.marks.iter().cloned());
    let dirty = app.editing.draft(&open.draft_key()).is_some();
    let editor = dressed(CodeEditor::new(&open.state, format!("{key} CQL")), &app.prefs)
        .language(CodeLanguage::Plugin(sokkel_gpui_fhir::CQL))
        .variant(CodeVariant::Pane)
        .marks(marks)
        .wrap(app.prefs.wrap)
        .bracket_colors(true)
        .search(true);
    let name = declared.map_or("Library".to_owned(), |header| header.name);
    let saved = if dirty { "Unsaved changes" } else { "Saved" };
    let editor = pane(
        PaneHeader::new().title(format!("{name}.cql")).meta(Some(saved.into())),
        editor,
    );

    let own = versions_of(app, &key);
    let shown = compared(&own, open.compared).cloned();
    let title = shown
        .as_ref()
        .map_or("Compare".to_owned(), |version| against(version.version_id));
    let compare = shown.as_ref().map(|version| {
        let before = version.resource.as_ref().map(cql_of).unwrap_or_default();
        diff(before, text)
    });
    let compare = scroll_area("compare", window, cx, |el| el.children(compare));
    let beside = SplitPane::new(
        "cql-versions",
        versions(open, own, shown.as_ref(), hand, cx),
        pane(PaneHeader::new().title(title), compare),
    )
    .down()
    .default_share(0.35)
    .limits(0.2, 0.7);
    let split = SplitPane::new("cql-split", editor, beside)
        .default_share(0.6)
        .limits(0.35, 0.8);
    page.child(div().flex_1().min_h_0().child(split))
}

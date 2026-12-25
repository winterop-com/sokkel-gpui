//! One resource as its JSON, checked against its type as it is typed and saved to the server, which
//! checks it again, references included, and keeps it as a new version.

use std::rc::Rc;

use gpui::{Context, Entity, IntoElement, SharedString, Window, div, prelude::*};
use serde_json::Value;
use sokkel_gpui::{
    ApiLink, Button, Chip, CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage, CodeMark, ConfirmDialog,
    ControlSize, DialogClose, DialogConfirm, MarkPlace, MarkTone, PageHeader, ShellPage, Toast, icons, zone,
};
use tidevann_shared::Demo as _;

use super::{dressed, issue_marks, missing, panel::Links};
use crate::app::{Fhir, Hand, Place, refused, told};
use crate::data::model::{Refused, id_of, last_updated, version_of};
use crate::data::seed::template;
use crate::data::server::{SERVER_BASE, SERVER_NAME, parse};
use crate::data::types::{schema_for, type_def};
use crate::editing::Draft;
use crate::json::pretty;
use crate::ui::{state_of, title_of, when};

/// The resource open.
pub struct Editor {
    pub key: String,
    pub kind: &'static str,
    pub id: String,
    pub state: Entity<CodeEditorState>,
    schema: Option<Rc<Value>>,
    /// The resource the text starts from, and that text.
    stored: Option<Value>,
    base: SharedString,
    busy: bool,
    deleting: bool,
    /// The side panel's tab.
    pub tab: SharedString,
    /// The version drawn against the text.
    pub compared: Option<i64>,
    pub links: Links,
}

impl Editor {
    pub fn is_new(&self) -> bool {
        self.id == "new"
    }

    /// The stored resource's version; 0 for one not on the server.
    fn version(&self) -> f64 {
        self.stored.as_ref().map_or(0.0, version_of)
    }

    pub fn on_server(&self) -> bool {
        self.stored.is_some()
    }
}

/// What the foot says of the page: a note, and whether an edit is not saved.
pub type Foot = Option<(String, bool)>;

impl Fhir {
    pub fn open_resource(&mut self, place: &Place, window: &mut Window, cx: &mut Context<Self>) {
        let Place::Resource(kind, id) = place else {
            self.resource = None;
            return;
        };
        let key = format!("{kind}/{id}");
        if self.resource.as_ref().is_none_or(|open| open.key != key) {
            let state = cx.new(|cx| CodeEditorState::new("", window, cx));
            let typed = key.clone();
            cx.subscribe(&state, move |app, state, event, cx| match event {
                CodeEditorEvent::Change => {
                    let text = state.read(cx).text(cx);
                    app.type_resource(&typed, &text);
                    cx.notify();
                }
                CodeEditorEvent::Problems => cx.notify(),
                _ => {}
            })
            .detach();
            self.resource = Some(Editor {
                kind,
                id: id.clone(),
                state,
                schema: schema_for(kind).map(Rc::new),
                stored: None,
                base: match id.as_str() {
                    "new" => pretty(&template(kind)),
                    _ => "{}".to_owned(),
                }
                .into(),
                busy: false,
                deleting: false,
                tab: if *kind == "Patient" && id != "new" {
                    "vitals"
                } else {
                    "problems"
                }
                .into(),
                compared: None,
                links: Links::default(),
                key: key.clone(),
            });
        }
        let Some(open) = &mut self.resource else { return };
        let stored = self.backend.resources.get(&key).map(|row| &row.resource);
        if open.stored.as_ref() != stored {
            open.base = stored.map_or_else(|| "{}".into(), |resource| pretty(resource).into());
            open.stored = stored.cloned();
        }
        let text = match self.editing.draft(&key) {
            Some(draft) => SharedString::from(draft.text.clone()),
            None => open.base.clone(),
        };
        if open.state.read(cx).text(cx) != text {
            open.state.update(cx, |state, cx| state.set_text(text, window, cx));
        }
    }

    /// Keeps what is typed in the editor of `key`, or that nothing differs.
    pub fn type_resource(&mut self, key: &str, text: &str) {
        let Some(open) = self.resource.as_ref().filter(|open| open.key == key) else {
            return;
        };
        let draft = (open.base.as_ref() != text).then(|| Draft {
            text: text.to_owned(),
            read_at: self.editing.draft(key).map_or(open.version(), |draft| draft.read_at),
        });
        self.editing.set_draft(key, draft);
    }

    pub fn resource_foot(&self, cx: &gpui::App) -> Foot {
        let open = self.resource.as_ref()?;
        let note = match &open.stored {
            _ if open.is_new() => format!("A new {}, not yet on the server", open.kind),
            Some(stored) => format!(
                "Version {} \u{b7} saved {}",
                version_of(stored),
                when(&last_updated(stored).unwrap_or_default(), &zone(cx))
            ),
            None => return None,
        };
        Some((note, self.editing.draft(&open.key).is_some()))
    }

    /// The editor of `key`, while it is still the one open.
    fn still(&mut self, key: &str) -> Option<&mut Editor> {
        self.resource.as_mut().filter(|open| open.key == key)
    }

    pub fn save_resource(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.resource else { return };
        let making = open.is_new();
        if open.busy || (!making && open.stored.is_none()) {
            return;
        }
        let text = open.state.read(cx).text(cx);
        let (key, kind, id, version) = (open.key.clone(), open.kind, open.id.clone(), open.version());
        let value = match parse(&text) {
            Ok(value) => value,
            Err(why) => return self.refuse(&key, &why, if making { "created" } else { "saved" }, window, cx),
        };
        open.busy = true;
        if making {
            self.ask(
                move |server, now| server.create(kind, &value, now),
                move |app, answer, window, cx| {
                    if let Some(open) = app.still(&key) {
                        open.busy = false;
                    }
                    let made = match answer {
                        Ok(made) => made,
                        Err(why) => return app.refuse(&key, &why, "created", window, cx),
                    };
                    let named = format!("{kind}/{}", id_of(&made.resource));
                    app.editing.set_draft(&key, None);
                    app.editing.set_answer(&key, Vec::new());
                    app.editing.set_answer(&named, made.warnings);
                    let version = version_of(&made.resource);
                    told(
                        format!("{named} created"),
                        format!("Saved as version {version}."),
                        window,
                        cx,
                    );
                    app.go(&format!("resources/{named}"));
                },
                window,
                cx,
            );
            return;
        }
        let read_at = self.editing.draft(&key).map_or(version, |draft| draft.read_at);
        self.ask(
            move |server, now| server.update(kind, &id, &value, read_at, now),
            move |app, answer, window, cx| {
                if let Some(open) = app.still(&key) {
                    open.busy = false;
                }
                let kept = match answer {
                    Ok(kept) => kept,
                    Err(why) => return app.refuse(&key, &why, "saved", window, cx),
                };
                app.editing.set_draft(&key, None);
                app.editing.set_answer(&key, kept.warnings);
                let now = version_of(&kept.resource);
                if now == version {
                    let toast = Toast::new("Nothing changed").description("The server kept the version it had.");
                    toast.show(window, cx);
                } else {
                    told(
                        format!("Saved as version {now}"),
                        format!("{key} on {SERVER_NAME}"),
                        window,
                        cx,
                    );
                }
            },
            window,
            cx,
        );
    }

    fn refuse(&mut self, key: &str, why: &Refused, verb: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editing.set_answer(key, why.issues.clone());
        refused(
            format!("Not {verb}"),
            format!("{}: {}", why.status, why.message()),
            window,
            cx,
        );
        cx.notify();
    }

    fn delete_resource(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.resource.as_mut().filter(|open| !open.busy) else {
            return;
        };
        open.busy = true;
        let (key, asked, kind) = (open.key.clone(), open.key.clone(), open.kind);
        self.ask(
            move |server, now| server.remove(&asked, now),
            move |app, answer, window, cx| {
                if let Some(open) = app.still(&key) {
                    (open.busy, open.deleting) = (false, false);
                }
                match answer {
                    Ok(()) => {
                        app.editing.set_draft(&key, None);
                        told(
                            format!("{key} deleted"),
                            "Its versions stay in the history.",
                            window,
                            cx,
                        );
                        app.go(&format!("resources/{kind}"));
                    }
                    Err(why) => app.refuse(&key, &why, "deleted", window, cx),
                }
            },
            window,
            cx,
        );
    }
}

fn button(id: &'static str, label: &'static str, icon: sokkel_gpui::Icon) -> Button {
    Button::new(id, label).icon(icon).size(ControlSize::Sm)
}

fn header(app: &Fhir, open: &Editor, hand: &Hand, cx: &Context<Fhir>) -> PageHeader {
    let (key, kind, making) = (&open.key, open.kind, open.is_new());
    let title = match &open.stored {
        _ if making => format!("New {kind}"),
        Some(stored) => title_of(stored),
        None => key.clone(),
    };
    let back = hand.go(format!("resources/{kind}"));
    let mut header = PageHeader::new("header", title)
        .on_back(move |_, window, cx| back(window, cx))
        .back_label(format!("All {kind} resources"));
    if !making {
        header = header.code(key.clone());
    }
    match &open.stored {
        Some(stored) => {
            if let Some(state) = state_of(stored) {
                header = header.meta(Chip::status("state", &state, cx));
            }
            let saved = when(&last_updated(stored).unwrap_or_default(), &zone(cx));
            header = header.meta(format!("Version {}", version_of(stored))).meta(saved);
        }
        None => header = header.meta(type_def(kind).map_or("", |def| def.about)),
    }
    if !making && open.stored.is_none() {
        return header;
    }
    if !making {
        let evaluate = hand.go(format!("fhirpath/{key}"));
        let delete = hand.press(|app, _, _| {
            if let Some(open) = &mut app.resource {
                open.deleting = true;
            }
        });
        header = header
            .action(
                ApiLink::new("api", format!("/{key}"))
                    .method("PUT")
                    .copy_value(format!("{SERVER_BASE}/{key}")),
            )
            .action(
                button("fhirpath", "FHIRPath", icons::BRACES)
                    .outline()
                    .on_click(move |_, window, cx| evaluate(window, cx)),
            )
            .action(button("delete", "Delete", icons::TRASH_2).outline().on_click(delete));
    }
    let changed = app.editing.draft(key).is_some();
    let nothing = |words: &'static str, idle: bool| idle.then(|| SharedString::from(words));
    let revert = key.clone();
    header
        .action(
            button("revert", "Revert", icons::ROTATE_CCW)
                .outline()
                .reason(nothing("Nothing to revert.", !changed))
                .on_click(hand.press(move |app, _, _| app.editing.set_draft(&revert, None))),
        )
        .action(
            button("save", if making { "Create" } else { "Save" }, icons::SAVE)
                .busy(open.busy && !open.deleting)
                .reason(nothing("Nothing changed.", !changed && !making))
                .on_click(hand.press(Fhir::save_resource)),
        )
}

pub fn draw(app: &Fhir, open: &Editor, hand: &Hand, cx: &Context<Fhir>) -> impl IntoElement + use<> {
    let key = &open.key;
    let draft = app.editing.draft(key);
    let page = ShellPage::new().fill().child(header(app, open, hand, cx));
    if !open.is_new() && !open.on_server() {
        return page.child(missing(format!(
            "The server holds no {key}. It may have been deleted; its versions stay in the history."
        )));
    }
    let mut marks = issue_marks(app.editing.answer(key));
    let version = open.version();
    if let Some(draft) = draft.filter(|draft| !open.is_new() && draft.read_at != version) {
        let behind = format!(
            "This edit started from version {}; the server has version {version} now.",
            draft.read_at
        );
        marks.push(CodeMark::new(MarkPlace::Line(1), MarkTone::Warning).message(behind));
    }
    let label = if open.is_new() {
        format!("New {}", open.kind)
    } else {
        key.clone()
    };
    let editor = dressed(CodeEditor::new(&open.state, label), &app.prefs)
        .language(CodeLanguage::Json)
        .schema(open.schema.clone())
        .marks(marks)
        .wrap(app.prefs.wrap)
        .folding(true)
        .bracket_colors(true)
        .search(true)
        .fill();
    page.child(div().flex_1().min_h_0().child(editor))
}

/// The question before the resource open is deleted, while it stands.
pub fn question(open: &Editor, hand: &Hand) -> Option<ConfirmDialog> {
    open.deleting.then(|| {
        let confirm = DialogConfirm::new("Delete", hand.press(Fhir::delete_resource))
            .busy(open.busy)
            .busy_label("Deleting")
            .destructive();
        ConfirmDialog::new("delete", format!("Delete {}?", open.key), confirm)
            .detail("The server refuses while other resources point at it. Its versions stay in the history.")
            .on_close(hand.hear(|app, _: &DialogClose, _, _| {
                if let Some(open) = &mut app.resource {
                    open.deleting = false;
                }
            }))
    })
}

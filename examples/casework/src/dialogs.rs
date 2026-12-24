//! What the workbench asks before it makes something: a case, an entity, a link, a source, a note, a
//! finding, files for the evidence; and before it removes an entity or a note.

use gpui::{AnyElement, App, Context, Entity as State, Focusable as _, SharedString, Window, prelude::*, px};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::{
    CheckboxField, ConfirmDialog, ControlField, Dialog, DialogClose, DialogConfirm, Fielded, FileField, FileKind,
    FileLimits, HeldFile, InputEvent, InputState, NumberField, SelectField, SelectOption, TagsField, TextField,
    TextareaState, Typed, col, now,
};
use tidevann_shared::{Demo as _, Frame};

use crate::app::{Casework, Hand};
use crate::desk::Done;
use crate::model::{
    CONFIDENCE, Capture, Case, CaseStatus, Content, Entity, EntityKind, Finding, Link, ME, Note, PEOPLE, Region,
    Source, SourceKind, file_kind,
};
use crate::pages::evidence::picture_format;
use crate::sim::sha256;

/// The sources an analyst can add: those that read what any entity of a case carries.
const ADDABLE: [SourceKind; 4] = [
    SourceKind::Records,
    SourceKind::Registry,
    SourceKind::Web,
    SourceKind::Imagery,
];

/// The largest file kept whole in the log, in bytes; a larger one is its name, size and hash.
const KEEP_WHOLE: u64 = 400_000;

/// The dialog that stands open, as it is filled in.
pub enum Asked {
    Case(NewCase),
    Entity(NewEntity),
    Link(NewLink),
    Finding(NewFinding),
    Source(NewSource),
    Note(NewNote),
    Files(AddFiles),
    RemoveEntity(SharedString),
    DeleteNote(SharedString),
}

/// One of the forms, taken from the dialog that stands open.
trait Form: Sized + 'static {
    fn of(asked: &mut Asked) -> Option<&mut Self>;
}

macro_rules! forms {
    ($($form:ident($kind:ident)),*) => {$(
        impl Form for $form {
            fn of(asked: &mut Asked) -> Option<&mut Self> {
                match asked {
                    Asked::$kind(form) => Some(form),
                    _ => None,
                }
            }
        }
    )*};
}

forms!(
    NewCase(Case),
    NewEntity(Entity),
    NewLink(Link),
    NewFinding(Finding),
    NewSource(Source),
    NewNote(Note),
    AddFiles(Files)
);

/// Hears a value for the form that stands open.
fn edit<F: Form, V: ToOwned + ?Sized>(
    hand: &Hand,
    put: impl Fn(&mut F, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: 'static,
{
    hand.hear(move |app, value: &V, _, _| {
        if let Some(form) = app.asked.as_mut().and_then(F::of) {
            put(form, value);
        }
    })
}

fn area(window: &mut Window, cx: &mut Context<Casework>) -> State<TextareaState> {
    let area = cx.new(|cx| TextareaState::new(window, cx));
    cx.observe(&area, |_, _, cx| cx.notify()).detach();
    area
}

fn typed(input: &State<InputState>, cx: &App) -> SharedString {
    input.read(cx).value().trim().to_owned().into()
}

fn written(area: &State<TextareaState>, cx: &App) -> SharedString {
    area.read(cx).value().trim().to_owned().into()
}

/// Why an empty text is refused.
fn needed(text: &SharedString, why: &'static str) -> Option<SharedString> {
    text.is_empty().then(|| why.into())
}

fn confidence<F: Form>(value: usize, hand: &Hand, put: fn(&mut F, usize)) -> SelectField {
    let options = (1..CONFIDENCE.len()).map(|value| SelectOption::new(value.to_string(), CONFIDENCE[value]));
    SelectField::new("confidence", "Confidence", options)
        .value(SharedString::from(value.to_string()))
        .on_change(edit(hand, move |form: &mut F, to: &SharedString| {
            if let Ok(to) = to.parse() {
                put(form, to);
            }
        }))
}

fn fields() -> gpui::Div {
    col().gap(px(16.0))
}

/// A new case: its name, its question, its lead and its tags.
pub struct NewCase {
    name: State<InputState>,
    summary: State<TextareaState>,
    lead: SharedString,
    tags: Vec<SharedString>,
    tried: bool,
}

impl Asked {
    pub fn case(window: &mut Window, cx: &mut Context<Casework>) -> Self {
        Self::Case(NewCase {
            name: Frame::input(window, cx),
            summary: area(window, cx),
            lead: ME.into(),
            tags: Vec::new(),
            tried: false,
        })
    }

    pub fn entity(case: &SharedString, window: &mut Window, cx: &mut Context<Casework>) -> Self {
        Self::Entity(NewEntity {
            case: case.clone(),
            kind: EntityKind::Organization,
            name: Frame::input(window, cx),
            summary: area(window, cx),
            confidence: 3,
            lat: None,
            lon: None,
            tried: false,
        })
    }

    /// A link from an entity, at first to `to`.
    pub fn link(from: &Entity, to: Option<SharedString>, window: &mut Window, cx: &mut Context<Casework>) -> Self {
        Self::Link(NewLink {
            case: from.case.clone(),
            from: from.id.clone(),
            to,
            relation: Frame::input(window, cx),
            confidence: 3,
            tried: false,
        })
    }

    /// A finding that rests on these captures from the start.
    pub fn finding(
        case: &SharedString,
        evidence: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Casework>,
    ) -> Self {
        let statement = area(window, cx);
        Self::Finding(NewFinding {
            case: case.clone(),
            statement,
            confidence: 3,
            evidence,
            tried: false,
        })
    }

    pub fn source(case: &SharedString, window: &mut Window, cx: &mut Context<Casework>) -> Self {
        Self::Source(NewSource {
            case: case.clone(),
            kind: SourceKind::Web,
            name: Frame::input(window, cx),
            targets: Vec::new(),
            tried: false,
        })
    }

    pub fn note(case: &SharedString, window: &mut Window, cx: &mut Context<Casework>) -> Self {
        let title = Frame::input(window, cx);
        cx.subscribe_in(&title, window, |app, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                NewNote::submit(app, window, cx);
                cx.notify();
            }
        })
        .detach();
        Self::Note(NewNote {
            case: case.clone(),
            title,
            tried: false,
        })
    }

    pub fn files(case: &SharedString) -> Self {
        Self::Files(AddFiles {
            case: case.clone(),
            files: Vec::new(),
            made: 0,
            busy: false,
            error: None,
        })
    }
}

impl NewCase {
    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        let Some(Asked::Case(form)) = &mut app.asked else {
            return;
        };
        form.tried = true;
        let name = typed(&form.name, cx);
        if name.is_empty() {
            return;
        }
        let (summary, lead, tags) = (written(&form.summary, cx), form.lead.clone(), form.tags.clone());
        let at = now(cx);
        let mut analysts = vec![lead.clone()];
        if lead != ME {
            analysts.push(ME.into());
        }
        let made = app.change(
            |rows| {
                rows.cases.create(|id| Case {
                    id: id.into(),
                    name,
                    summary,
                    status: CaseStatus::Open,
                    lead,
                    analysts,
                    confidence: 0,
                    tags,
                    region: Region {
                        center: (55.0, 10.0),
                        zoom: 3.0,
                    },
                    opened: at,
                    updated: at,
                })
            },
            cx,
        );
        app.asked = None;
        if let Some(made) = made {
            app.noted(&made.id, Done::new("Case opened", format!("Opened by {ME}.")), cx);
            app.go(&format!("cases/{}", made.id));
        }
    }

    fn draw(&self, app: &Casework, hand: &Hand, cx: &App) -> Dialog {
        let refusal = needed(&typed(&self.name, cx), "Give the case a name.").filter(|_| self.tried);
        let lead = SelectField::new("lead", "Lead", PEOPLE)
            .value(self.lead.clone())
            .on_change(edit(hand, |form: &mut Self, name: &SharedString| {
                form.lead = name.clone()
            }));
        let tags = TagsField::new("case-tags", "Tags")
            .value(self.tags.iter().cloned())
            .suggestions(app.desk.tags(false))
            .on_change(edit(hand, |form: &mut Self, tags: &[SharedString]| {
                form.tags = tags.to_vec()
            }));
        Dialog::new("new-case", "New case")
            .description("A question about public information, and who works it.")
            .confirm(DialogConfirm::new("Open case", hand.press(Self::submit)))
            .child(
                fields()
                    .child(TextField::new(&self.name, "Name").error(refusal))
                    .child(TextField::area(&self.summary, "Question").rows(3))
                    .child(lead)
                    .child(tags),
            )
    }
}

/// A new entity: what kind it is, its name and what is known of it; a site takes where it stands.
pub struct NewEntity {
    case: SharedString,
    kind: EntityKind,
    name: State<InputState>,
    summary: State<TextareaState>,
    confidence: usize,
    lat: Option<f64>,
    lon: Option<f64>,
    tried: bool,
}

impl NewEntity {
    fn refused_name(&self, app: &Casework, cx: &App) -> Option<SharedString> {
        let name = typed(&self.name, cx);
        let view = app.desk.view(&self.case)?;
        let taken = view
            .entities
            .iter()
            .any(|row| row.name.to_lowercase() == name.to_lowercase());
        needed(&name, "Give the entity a name.").or(taken.then(|| "The case has an entity of that name.".into()))
    }

    /// Where a site stands, or why it cannot be told.
    fn position(&self) -> Result<Option<(f64, f64)>, SharedString> {
        match (self.kind, self.lat, self.lon) {
            (EntityKind::Site, Some(lat), Some(lon)) => Ok(Some((lat, lon))),
            (EntityKind::Site, ..) => Err("A site needs where it stands.".into()),
            _ => Ok(None),
        }
    }

    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        if let Some(Asked::Entity(form)) = &mut app.asked {
            form.tried = true;
        }
        let Some(Asked::Entity(form)) = &app.asked else { return };
        let (None, Ok(position)) = (form.refused_name(app, cx), form.position()) else {
            return;
        };
        let (case, kind, sure) = (form.case.clone(), form.kind, form.confidence);
        let (name, summary) = (typed(&form.name, cx), written(&form.summary, cx));
        let at = now(cx);
        let made = app.change(
            |rows| {
                rows.entities.create(|id| Entity {
                    confidence: sure,
                    position,
                    added: at,
                    ..Entity::new(id, case.clone(), kind, name, summary)
                })
            },
            cx,
        );
        app.asked = None;
        if let Some(made) = made {
            let done = Done::new(
                format!("{} added", made.name),
                format!("{} added by {ME}.", kind.word()),
            );
            app.noted(&case, done.about(&made.id), cx);
            app.touch(&case, cx);
            app.go(&format!("cases/{case}/entities/{}", made.id));
        }
    }

    fn draw(&self, app: &Casework, hand: &Hand, cx: &App) -> Dialog {
        let kinds = EntityKind::ALL.map(|kind| SelectOption::new(kind.key(), kind.word()));
        let kind = SelectField::new("kind", "Kind", kinds)
            .value(SharedString::from(self.kind.key()))
            .on_change(edit(hand, |form: &mut Self, to: &SharedString| {
                let kind = EntityKind::ALL.into_iter().find(|kind| kind.key() == to.as_ref());
                form.kind = kind.unwrap_or(form.kind);
            }));
        let place = [
            NumberField::new("lat", "Latitude")
                .value(self.lat)
                .min(-90.0)
                .max(90.0)
                .step(0.01)
                .error(self.position().err().filter(|_| self.tried))
                .on_change(edit(hand, |form: &mut Self, to: &Option<f64>| form.lat = *to)),
            NumberField::new("lon", "Longitude")
                .value(self.lon)
                .min(-180.0)
                .max(180.0)
                .step(0.01)
                .on_change(edit(hand, |form: &mut Self, to: &Option<f64>| form.lon = *to)),
        ];
        let place = place.into_iter().filter(|_| self.kind == EntityKind::Site);
        let refusal = self.refused_name(app, cx).filter(|_| self.tried);
        let sure = confidence(self.confidence, hand, |form: &mut Self, to| form.confidence = to);
        Dialog::new("new-entity", "New entity")
            .description(
                "A public organization, vessel, aircraft, site, domain, document or account. Never a private person.",
            )
            .confirm(DialogConfirm::new("Add", hand.press(Self::submit)))
            .initial_focus(self.name.focus_handle(cx))
            .child(
                fields()
                    .child(kind)
                    .child(TextField::new(&self.name, "Name").error(refusal))
                    .child(TextField::area(&self.summary, "What is known").rows(3))
                    .child(sure)
                    .children(place),
            )
    }
}

/// A link from one entity to another, read in that order: "operates", "registered at".
pub struct NewLink {
    case: SharedString,
    from: SharedString,
    to: Option<SharedString>,
    relation: State<InputState>,
    confidence: usize,
    tried: bool,
}

impl NewLink {
    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        let Some(Asked::Link(form)) = &mut app.asked else {
            return;
        };
        form.tried = true;
        let relation = typed(&form.relation, cx);
        let Some(to) = form.to.clone().filter(|_| !relation.is_empty()) else {
            return;
        };
        let (case, from, sure) = (form.case.clone(), form.from.clone(), form.confidence);
        let made = app.change(
            |rows| {
                rows.links.create(|id| Link {
                    id: id.into(),
                    case: case.clone(),
                    from: from.clone(),
                    to: to.clone(),
                    relation: relation.clone(),
                    confidence: sure,
                })
            },
            cx,
        );
        app.asked = None;
        if made.is_some() {
            let name = |id: &str| {
                app.desk
                    .entities
                    .get(id)
                    .map(|row| row.name.clone())
                    .unwrap_or_default()
            };
            let title = format!("{} {relation} {}", name(&from), name(&to));
            app.noted(&case, Done::new(title, format!("Linked by {ME}.")).about(&from), cx);
            app.touch(&case, cx);
        }
    }

    fn draw(&self, app: &Casework, hand: &Hand, cx: &App) -> Option<Dialog> {
        let view = app.desk.view(&self.case)?;
        let from = view.entity(&self.from)?;
        let others = view.entities.iter().filter(|row| row.id != self.from);
        let others = others.map(|row| {
            let label = format!("{} ({})", row.name, row.kind.word().to_lowercase());
            SelectOption::new(row.id.clone(), label)
        });
        let nowhere = (self.tried && self.to.is_none()).then_some("Choose the entity it links to.");
        let to = SelectField::new("to", "To", others.collect::<Vec<_>>())
            .value(self.to.clone())
            .error(nowhere)
            .on_change(edit(hand, |form: &mut Self, to: &SharedString| {
                form.to = Some(to.clone())
            }));
        let refusal = needed(&typed(&self.relation, cx), "Say how they are linked.").filter(|_| self.tried);
        let sure = confidence(self.confidence, hand, |form: &mut Self, to| form.confidence = to);
        let dialog = Dialog::new("new-link", format!("Link {}", from.name))
            .description("Read from this entity to the other, as the graph draws it.")
            .confirm(DialogConfirm::new("Link", hand.press(Self::submit)))
            .child(
                fields()
                    .child(
                        TextField::new(&self.relation, "Relation")
                            .placeholder("operates")
                            .error(refusal),
                    )
                    .child(to)
                    .child(sure),
            );
        Some(dialog)
    }
}

/// A new finding for the report: what it states, how sure the analysts are and what it rests on.
pub struct NewFinding {
    case: SharedString,
    statement: State<TextareaState>,
    confidence: usize,
    evidence: Vec<SharedString>,
    tried: bool,
}

impl NewFinding {
    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        let Some(Asked::Finding(form)) = &mut app.asked else {
            return;
        };
        form.tried = true;
        let statement = written(&form.statement, cx);
        if statement.is_empty() {
            return;
        }
        let (case, sure, evidence) = (form.case.clone(), form.confidence, form.evidence.clone());
        let at = now(cx);
        let stated = statement.clone();
        let made = app.change(
            |rows| {
                rows.findings.create(|id| Finding {
                    id: id.into(),
                    case: case.clone(),
                    statement: stated,
                    confidence: sure,
                    evidence,
                    author: ME.into(),
                    at,
                })
            },
            cx,
        );
        app.asked = None;
        if made.is_some() {
            app.noted(&case, Done::new("Finding stated", statement), cx);
            app.touch(&case, cx);
        }
    }

    fn draw(&self, hand: &Hand, cx: &App) -> Dialog {
        let refusal = needed(&written(&self.statement, cx), "Say what the finding states.").filter(|_| self.tried);
        let rests = match self.evidence.len() {
            0 => "Cite the captures it rests on from the evidence log.".to_owned(),
            1 => "It rests on 1 capture; cite more from the evidence log.".to_owned(),
            count => format!("It rests on {count} captures; cite more from the evidence log."),
        };
        let sure = confidence(self.confidence, hand, |form: &mut Self, to| form.confidence = to);
        Dialog::new("new-finding", "New finding")
            .description(rests)
            .confirm(DialogConfirm::new("State", hand.press(Self::submit)))
            .child(
                fields()
                    .child(TextField::area(&self.statement, "Finding").rows(3).error(refusal))
                    .child(sure),
            )
    }
}

/// A new source: what kind, its name and the entities its collector reads about.
pub struct NewSource {
    case: SharedString,
    kind: SourceKind,
    name: State<InputState>,
    targets: Vec<SharedString>,
    tried: bool,
}

impl NewSource {
    /// The entities of the case a source of the kind chosen reads about.
    fn fitting(&self, app: &Casework) -> Vec<Entity> {
        let fits = |row: &&Entity| row.case == self.case && self.kind.reads().contains(&row.kind);
        app.desk.entities.rows().iter().filter(fits).cloned().collect()
    }

    /// Those ticked that still fit.
    fn chosen(&self, app: &Casework) -> Vec<SharedString> {
        let fitting = self.fitting(app);
        let fits = |id: &&SharedString| fitting.iter().any(|row| row.id == **id);
        self.targets.iter().filter(fits).cloned().collect()
    }

    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        if let Some(Asked::Source(form)) = &mut app.asked {
            form.tried = true;
        }
        let Some(Asked::Source(form)) = &app.asked else { return };
        let (name, targets) = (typed(&form.name, cx), form.chosen(app));
        if name.is_empty() || targets.is_empty() {
            return;
        }
        let (case, kind) = (form.case.clone(), form.kind);
        app.change(
            |rows| {
                rows.sources.create(|id| Source {
                    id: id.into(),
                    case,
                    kind,
                    name,
                    targets,
                    active: true,
                    runs: 0,
                    last_run: None,
                })
            },
            cx,
        );
        app.asked = None;
    }

    fn draw(&self, app: &Casework, hand: &Hand, cx: &App) -> Dialog {
        let kinds = ADDABLE.map(|kind| SelectOption::new(kind.key(), kind.word()));
        let kind = SelectField::new("kind", "Kind", kinds)
            .value(SharedString::from(self.kind.key()))
            .on_change(edit(hand, |form: &mut Self, to: &SharedString| {
                let kind = ADDABLE.into_iter().find(|kind| kind.key() == to.as_ref());
                form.kind = kind.unwrap_or(form.kind);
            }));
        let chosen = self.chosen(app);
        let fitting = self.fitting(app);
        let none = fitting.is_empty();
        let boxes = fitting.into_iter().map(|row| {
            let id = row.id.clone();
            CheckboxField::new(row.id.clone(), row.name)
                .description(row.kind.word())
                .checked(chosen.contains(&row.id))
                .on_change(edit(hand, move |form: &mut Self, on: &bool| {
                    form.targets.retain(|one| *one != id);
                    if *on {
                        form.targets.push(id.clone());
                    }
                }))
        });
        let boxes = col().gap(px(8.0)).children(boxes);
        let missing = (self.tried && chosen.is_empty()).then_some("Choose what it reads about.");
        let targets = ControlField::new("targets", "Reads about", boxes).error(missing);
        let targets = match none {
            true => {
                let kinds: Vec<_> = self.kind.reads().iter().map(|kind| kind.key()).collect();
                targets.description(format!("The case has no {} to read about.", kinds.join(" or ")))
            }
            false => targets,
        };
        let refusal = needed(&typed(&self.name, cx), "Give the source a name.").filter(|_| self.tried);
        Dialog::new("new-source", "New source")
            .description(
                "A public source a collector reads for the case. Its captures come into the evidence log as it runs.",
            )
            .confirm(DialogConfirm::new("Add", hand.press(Self::submit)))
            .initial_focus(self.name.focus_handle(cx))
            .child(
                fields()
                    .child(kind)
                    .child(TextField::new(&self.name, "Name").error(refusal))
                    .child(targets),
            )
    }
}

/// A new note, asked for its title.
pub struct NewNote {
    case: SharedString,
    title: State<InputState>,
    tried: bool,
}

impl NewNote {
    fn refusal(&self, app: &Casework, cx: &App) -> Option<SharedString> {
        let title = typed(&self.title, cx);
        let view = app.desk.view(&self.case)?;
        let taken = view
            .notes
            .iter()
            .any(|row| row.title.to_lowercase() == title.to_lowercase());
        needed(&title, "Give the note a title.").or(taken.then(|| "The case has a note of that title.".into()))
    }

    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        if let Some(Asked::Note(form)) = &mut app.asked {
            form.tried = true;
        }
        let Some(Asked::Note(form)) = &app.asked else { return };
        if form.refusal(app, cx).is_some() {
            return;
        }
        let (case, title, at) = (form.case.clone(), typed(&form.title, cx), now(cx));
        let made = app.change(
            |rows| {
                rows.notes.create(|id| Note {
                    id: id.into(),
                    case: case.clone(),
                    body: format!("# {title}\n\n").into(),
                    title,
                    author: ME.into(),
                    updated: at,
                })
            },
            cx,
        );
        app.asked = None;
        if let Some(made) = made {
            app.touch(&case, cx);
            app.go(&format!("cases/{case}/notes/{}", made.id));
        }
    }

    fn draw(&self, app: &Casework, hand: &Hand, cx: &App) -> Dialog {
        let refusal = self.refusal(app, cx).filter(|_| self.tried);
        Dialog::new("new-note", "New note")
            .fit_on_phone()
            .confirm(DialogConfirm::new("Save", hand.press(Self::submit)))
            .child(TextField::new(&self.title, "Title").error(refusal))
    }
}

/// Files an analyst adds to the evidence by hand, each hashed as it is kept.
pub struct AddFiles {
    case: SharedString,
    files: Vec<(SharedString, BroughtFile)>,
    made: usize,
    busy: bool,
    error: Option<SharedString>,
}

/// A file read for the log: its name, its bytes, or why it could not be read.
fn read(file: &BroughtFile) -> std::io::Result<Vec<u8>> {
    match (&file.path, &file.pasted) {
        (Some(path), _) => std::fs::read(path),
        (None, Some(picture)) => Ok(picture.bytes().to_vec()),
        (None, None) => Ok(Vec::new()),
    }
}

/// What the log keeps of a file: all of a small text or picture, nothing of the rest.
fn content_of(name: &str, bytes: &[u8]) -> Content {
    use base64::prelude::{BASE64_STANDARD, Engine};
    if bytes.len() as u64 > KEEP_WHOLE {
        return Content::Nothing;
    }
    match file_kind(name) {
        FileKind::Text | FileKind::Table | FileKind::Json | FileKind::Code => {
            Content::Text(String::from_utf8_lossy(bytes).into_owned().into())
        }
        FileKind::Image if picture_format(name).is_some() => Content::Picture(BASE64_STANDARD.encode(bytes).into()),
        _ => Content::Nothing,
    }
}

impl AddFiles {
    fn submit(app: &mut Casework, _: &mut Window, cx: &mut Context<Casework>) {
        let Some(Asked::Files(form)) = &mut app.asked else {
            return;
        };
        if form.files.is_empty() {
            form.error = Some("Choose a file to add.".into());
            return;
        }
        form.busy = true;
        let files: Vec<_> = form.files.iter().map(|(_, file)| file.clone()).collect();
        let reading = cx.background_spawn(async move {
            let taken = files.iter().map(|file| {
                let bytes = read(file)?;
                Ok((
                    file.name.clone(),
                    content_of(&file.name, &bytes),
                    bytes.len() as u64,
                    sha256(&bytes),
                ))
            });
            taken.collect::<std::io::Result<Vec<_>>>()
        });
        cx.spawn(async move |app, cx| {
            let taken = reading.await;
            app.update(cx, |app, cx| {
                app.add(taken, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn draw(&self, hand: &Hand) -> Dialog {
        let held = self
            .files
            .iter()
            .map(|(id, file)| HeldFile::new(id.clone(), file.name.clone(), file.size).image(file.picture()));
        let field = FileField::new("files", "Files")
            .zone()
            .error(self.error.clone())
            .files(held.collect::<Vec<_>>())
            .limits(FileLimits {
                max_files: Some(10),
                ..FileLimits::default()
            })
            .disabled(self.busy)
            .on_add(edit(hand, |form: &mut Self, files: &Vec<BroughtFile>| {
                form.error = None;
                for file in files {
                    form.made += 1;
                    form.files.push((format!("file-{}", form.made).into(), file.clone()));
                }
            }))
            .on_remove(edit(hand, |form: &mut Self, id: &SharedString| {
                form.error = None;
                form.files.retain(|(one, _)| one != id);
            }));
        let confirm = DialogConfirm::new("Add", hand.press(Self::submit))
            .busy(self.busy)
            .busy_label("Adding");
        Dialog::new("add-files", "Add files")
            .description(
                "Each file is hashed as it is added. Text and pictures under 400 KB are kept whole; larger files are \
                 kept as their name, size and hash.",
            )
            .confirm(confirm)
            .child(field)
    }
}

impl Casework {
    /// Keeps the files read in the evidence log, or says why they could not be.
    fn add(&mut self, taken: std::io::Result<Vec<(SharedString, Content, u64, String)>>, cx: &mut Context<Self>) {
        let Some(Asked::Files(form)) = &mut self.asked else {
            return;
        };
        form.busy = false;
        let taken = match taken {
            Ok(taken) => taken,
            Err(why) => {
                form.error = Some(why.to_string().into());
                return;
            }
        };
        let (case, at) = (form.case.clone(), now(cx));
        self.asked = None;
        let title = match &taken[..] {
            [(name, ..)] => format!("{name} added"),
            files => format!("{} files added", files.len()),
        };
        for (name, content, size, hash) in taken {
            let id = self.desk.capture_id("file", at);
            let row = Capture {
                id,
                case: case.clone(),
                source: None,
                kind: None,
                name,
                content,
                marks: Vec::new(),
                at,
                size,
                hash: hash.into(),
                by: ME.into(),
                entities: Vec::new(),
                reviewed: true,
            };
            self.change(|rows| rows.captures.insert([row]), cx);
        }
        self.noted(&case, Done::new(title, format!("Added to the evidence by {ME}.")), cx);
        self.touch(&case, cx);
    }
}

fn remove_entity(app: &Casework, id: &str, hand: &Hand) -> Option<ConfirmDialog> {
    let row = app.desk.entities.get(id)?;
    let links = app.desk.links.rows().iter().filter(|link| link.touches(id)).count();
    let its = match links {
        1 => "Its link goes with it.".to_owned(),
        _ => format!("Its {links} links go with it."),
    };
    let id = row.id.clone();
    let remove = hand.press(move |app, _, cx| {
        app.asked = None;
        app.remove_entity(&id, cx);
    });
    let confirm = DialogConfirm::new("Remove", remove).destructive();
    let question = ConfirmDialog::new("remove-entity", format!("Remove {}?", row.name), confirm)
        .detail(format!("{its} The captures about it stay in the evidence log."));
    Some(question)
}

fn delete_note(app: &Casework, id: &str, hand: &Hand) -> Option<ConfirmDialog> {
    let row = app.desk.notes.get(id)?;
    let (id, case) = (row.id.clone(), row.case.clone());
    let delete = hand.press(move |app, _, cx| {
        (app.asked, app.writing) = (None, None);
        app.change(|rows| rows.notes.remove(&id), cx);
        app.go(&format!("cases/{case}/notes"));
    });
    let confirm = DialogConfirm::new("Delete", delete).destructive();
    let question = ConfirmDialog::new("delete-note", format!("Delete {}?", row.title), confirm)
        .detail("The note is gone for every analyst on the case.");
    Some(question)
}

/// The dialog that stands open, if one does.
pub fn draw(app: &Casework, hand: &Hand, cx: &App) -> Option<AnyElement> {
    let close = hand.hear(|app, _: &DialogClose, _, _| app.asked = None);
    let dialog = match app.asked.as_ref()? {
        Asked::Case(form) => form.draw(app, hand, cx),
        Asked::Entity(form) => form.draw(app, hand, cx),
        Asked::Link(form) => form.draw(app, hand, cx)?,
        Asked::Finding(form) => form.draw(hand, cx),
        Asked::Source(form) => form.draw(app, hand, cx),
        Asked::Note(form) => form.draw(app, hand, cx),
        Asked::Files(form) => form.draw(hand),
        Asked::RemoveEntity(id) => {
            return remove_entity(app, id, hand).map(|question| question.on_close(close).into_any_element());
        }
        Asked::DeleteNote(id) => {
            return delete_note(app, id, hand).map(|question| question.on_close(close).into_any_element());
        }
    };
    Some(dialog.on_close(close).into_any_element())
}

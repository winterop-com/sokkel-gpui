//! The dialog that sets a task or edits one, and the one that edits a zone.

use gpui::{App, Context, Entity, Focusable as _, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Columns, ControlField, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputState, SelectField,
    SelectOption, SwitchField, TaskState, TextField, TextareaState, TrackAffiliation, col,
};
use sokkel_gpui_maps::{MapTone, ZoneEdge, ZoneFill};
use tidevann_shared::Frame;

use crate::app::{Hand, Harbor};
use crate::data::{Deed, End, ME, Priority, Task, TaskKind, ZoneRow, next_code};
use crate::pages::zones::{EDGES, FILLS, TONES};
use crate::pages::{choose, segments};
use crate::tasks::end_of;

/// The dialog that stands open, as it is filled in.
pub enum Asked {
    Task(TaskForm),
    Zone(ZoneForm),
}

/// What a task asks, which of the watch's own units does it, what it is done to, how pressing it is
/// and a note.
pub struct TaskForm {
    /// The task edited; none for a new one.
    editing: Option<Task>,
    kind: TaskKind,
    from: Option<SharedString>,
    to: Option<SharedString>,
    priority: Priority,
    note: Entity<TextareaState>,
}

/// A zone's name, what it is for, its tone, how it is drawn and whether the maps show it.
pub struct ZoneForm {
    /// The zone as it was.
    editing: ZoneRow,
    label: Entity<InputState>,
    note: Entity<TextareaState>,
    tone: MapTone,
    fill: ZoneFill,
    edge: ZoneEdge,
    visible: bool,
}

fn area(text: &SharedString, window: &mut Window, cx: &mut Context<Harbor>) -> Entity<TextareaState> {
    let area = cx.new(|cx| TextareaState::new(window, cx));
    area.update(cx, |area, cx| area.set_value(text.clone(), window, cx));
    cx.observe(&area, |_, _, cx| cx.notify()).detach();
    area
}

fn written(area: &Entity<TextareaState>, cx: &App) -> SharedString {
    area.read(cx).value().trim().to_owned().into()
}

impl Asked {
    /// The form for `task`, or for a new one aimed at `target`.
    pub fn task(
        task: Option<&Task>,
        target: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Harbor>,
    ) -> Self {
        let note = task.map(|task| task.note.clone()).unwrap_or_default();
        Self::Task(TaskForm {
            editing: task.cloned(),
            kind: task.map_or(TaskKind::Investigate, |task| task.kind),
            from: task.map(|task| task.from.track.clone()),
            to: task.map(|task| task.to.track.clone()).or(target),
            priority: task.map_or(Priority::Normal, |task| task.priority),
            note: area(&note, window, cx),
        })
    }

    pub fn zone(zone: &ZoneRow, window: &mut Window, cx: &mut Context<Harbor>) -> Self {
        let label = Frame::input(window, cx);
        label.update(cx, |label, cx| label.set_value(zone.label.clone(), window, cx));
        Self::Zone(ZoneForm {
            label,
            note: area(&zone.note, window, cx),
            tone: zone.tone,
            fill: zone.fill,
            edge: zone.edge,
            visible: zone.visible,
            editing: zone.clone(),
        })
    }
}

/// Changes the task being filled in.
fn on_task(app: &mut Harbor, change: impl FnOnce(&mut TaskForm)) {
    if let Some(Asked::Task(form)) = &mut app.asked {
        change(form);
    }
}

fn on_zone(app: &mut Harbor, change: impl FnOnce(&mut ZoneForm)) {
    if let Some(Asked::Zone(form)) = &mut app.asked {
        change(form);
    }
}

/// The ends offered, with the one the task has kept though its track has left the picture.
fn with_chosen(mut rows: Vec<End>, chosen: Option<&End>) -> Vec<End> {
    if let Some(chosen) = chosen.filter(|chosen| rows.iter().all(|row| row.track != chosen.track)) {
        rows.insert(0, chosen.clone());
    }
    rows
}

impl TaskForm {
    /// The units and the targets that can be picked now.
    fn ends(&self, app: &Harbor) -> (Vec<End>, Vec<End>) {
        let tracks = &app.live().tracks;
        let own = tracks
            .iter()
            .filter(|track| track.affiliation == TrackAffiliation::Friend);
        let (from, to) = self.editing.as_ref().map(|task| (&task.from, &task.to)).unzip();
        let units = with_chosen(own.map(end_of).collect(), from);
        (units, with_chosen(tracks.iter().map(end_of).collect(), to))
    }

    /// The unit and the target picked, or why the task cannot be set.
    fn picked(&self, app: &Harbor) -> Result<(End, End), &'static str> {
        let (units, targets) = self.ends(app);
        let find =
            |rows: Vec<End>, id: &Option<SharedString>| rows.into_iter().find(|row| Some(&row.track) == id.as_ref());
        let from = find(units, &self.from).ok_or("Pick the unit that does it.")?;
        let to = find(targets, &self.to).ok_or("Pick what it is done to.")?;
        if from.track == to.track {
            return Err("A unit cannot be its own target.");
        }
        Ok((from, to))
    }

    fn submit(app: &mut Harbor, cx: &mut Context<Harbor>) {
        let Some(Asked::Task(form)) = &app.asked else { return };
        let Ok((from, to)) = form.picked(app) else { return };
        let (kind, priority, note) = (form.kind, form.priority, written(&form.note, cx));
        let editing = form.editing.as_ref().map(|task| task.id.clone());
        let (answer, done) = match editing {
            Some(id) => {
                let answer = app.tasks.update(&id, |task| {
                    (task.kind, task.from, task.to) = (kind, from, to);
                    (task.priority, task.note) = (priority, note);
                });
                (answer, "Edited")
            }
            None => {
                let (code, now) = (next_code(app.tasks.rows()), app.now());
                let answer = app.tasks.create(|id| Task {
                    id,
                    code,
                    kind,
                    state: TaskState::Pending,
                    from,
                    to,
                    priority,
                    by: ME.into(),
                    note,
                    created_at: now,
                    started_at: None,
                    ended_at: None,
                });
                (answer, "Set")
            }
        };
        if let Some(task) = app.frame.follow(answer, cx) {
            app.log_task(&task, done, cx);
        }
        app.asked = None;
    }

    fn draw(&self, app: &Harbor, hand: &Hand) -> Dialog {
        let (units, targets) = self.ends(app);
        let options = |rows: Vec<End>| {
            let options = rows.into_iter().map(|row| {
                let option = SelectOption::new(row.track.clone(), row.name.clone());
                if row.name == row.track {
                    option
                } else {
                    option.detail(row.track)
                }
            });
            options.collect::<Vec<_>>()
        };
        let kinds = choose(
            "kind",
            "Task",
            segments(TaskKind::ALL.map(|kind| (kind, kind.label()))),
            self.kind,
            |app, kind, _| on_task(app, |form| form.kind = kind),
            hand,
        );
        let unit = SelectField::new("from", "Unit", options(units))
            .description("One of the watch's own.")
            .placeholder("Pick a unit")
            .value(self.from.clone())
            .on_change(hand.hear(|app, id: &SharedString, _, _| on_task(app, |form| form.from = Some(id.clone()))));
        let target = SelectField::new("to", "Target", options(targets))
            .description("Anything in the picture.")
            .placeholder("Pick a target")
            .value(self.to.clone())
            .on_change(hand.hear(|app, id: &SharedString, _, _| on_task(app, |form| form.to = Some(id.clone()))));
        let ends = Columns::fitting("ends", 2, px(160.0))
            .gap(px(16.0))
            .fields()
            .child(unit)
            .child(target);
        let priorities = choose(
            "priority",
            "Priority",
            segments(Priority::ALL.map(|priority| (priority, priority.label()))),
            self.priority,
            |app, priority, _| on_task(app, |form| form.priority = priority),
            hand,
        );
        let refusal = self.picked(app).err().map(SharedString::from);
        let submit = hand.press(|app, _, cx| Self::submit(app, cx));
        let dialog = match &self.editing {
            None => Dialog::new("task", "New task").description("It waits until it is started."),
            Some(task) => Dialog::new("task", format!("Edit {}", task.code)),
        };
        let does = if self.editing.is_some() { "Save" } else { "Set task" };
        dialog
            .width(DialogWidth::Lg)
            .confirm(DialogConfirm::new(does, submit).reason(refusal))
            .child(
                col()
                    .gap(px(16.0))
                    .child(ControlField::new("kind-field", "Task", kinds).description(self.kind.description()))
                    .child(ends)
                    .child(ControlField::new("priority-field", "Priority", priorities))
                    .child(TextField::area(&self.note, "Note").rows(3)),
            )
    }
}

impl ZoneForm {
    fn name(&self, cx: &App) -> SharedString {
        self.label.read(cx).value().trim().to_owned().into()
    }

    fn submit(app: &mut Harbor, cx: &mut Context<Harbor>) {
        let Some(Asked::Zone(form)) = &app.asked else { return };
        let (label, note) = (form.name(cx), written(&form.note, cx));
        if label.is_empty() {
            return;
        }
        let (tone, fill, edge, visible) = (form.tone, form.fill, form.edge, form.visible);
        let id = form.editing.id.clone();
        let words = format!("Edited the zone {label}");
        let answer = app.zones.update(&id, |zone| {
            (zone.label, zone.note) = (label.clone(), note);
            (zone.tone, zone.fill, zone.edge, zone.visible) = (tone, fill, edge, visible);
        });
        if app.frame.follow(answer, cx).is_some() {
            app.log(None, label, Deed::Zone(words.into()), cx);
        }
        app.asked = None;
    }

    fn draw(&self, hand: &Hand, cx: &App) -> Dialog {
        let tones = TONES.iter().enumerate();
        let tones = tones.map(|(at, (_, word))| SelectOption::new(at.to_string(), *word));
        let tone = TONES.iter().position(|(tone, _)| *tone == self.tone);
        let tone = SelectField::new("tone", "Tone", tones.collect::<Vec<_>>())
            .value(tone.map(|at| SharedString::from(at.to_string())))
            .on_change(hand.hear(|app, at: &SharedString, _, _| {
                if let Some((tone, _)) = at.parse().ok().and_then(|at: usize| TONES.get(at)) {
                    on_zone(app, |form| form.tone = *tone);
                }
            }));
        let fill = choose(
            "fill",
            "Inside",
            segments(FILLS),
            self.fill,
            |app, fill, _| on_zone(app, |form| form.fill = fill),
            hand,
        );
        let edge = choose(
            "edge",
            "Edge",
            segments(EDGES),
            self.edge,
            |app, edge, _| on_zone(app, |form| form.edge = edge),
            hand,
        );
        let drawn = Columns::fitting("drawn", 2, px(120.0))
            .gap(px(16.0))
            .fields()
            .child(ControlField::new("fill-field", "Inside", fill))
            .child(ControlField::new("edge-field", "Edge", edge));
        let shown = SwitchField::new("visible", "Shown on the maps")
            .checked(self.visible)
            .on_change(hand.hear(|app, on: &bool, _, _| on_zone(app, |form| form.visible = *on)));
        let refusal = self.name(cx).is_empty().then(|| "Give the zone a name.".into());
        let submit = hand.press(|app, _, cx| Self::submit(app, cx));
        Dialog::new("zone", format!("Edit {}", self.editing.label))
            .confirm(DialogConfirm::new("Save", submit).reason(refusal))
            .initial_focus(self.label.focus_handle(cx))
            .child(
                col()
                    .gap(px(16.0))
                    .child(TextField::new(&self.label, "Name"))
                    .child(TextField::area(&self.note, "What it is for").rows(2))
                    .child(tone)
                    .child(drawn)
                    .child(shown),
            )
    }
}

/// The dialog that stands open, over the page.
pub fn draw(app: &Harbor, hand: &Hand, cx: &App) -> Option<Dialog> {
    let dialog = match app.asked.as_ref()? {
        Asked::Task(form) => form.draw(app, hand),
        Asked::Zone(form) => form.draw(hand, cx),
    };
    Some(dialog.on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None)))
}

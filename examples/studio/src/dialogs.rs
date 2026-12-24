//! The questions the studio asks in a dialog: a new file's name and place, whether to delete, and
//! what to do with changes not saved.

use gpui::{AnyElement, App, Context, Focusable, SharedString, Window, prelude::*};
use sokkel_gpui::{
    Button, ConfirmDialog, ControlField, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded as _, Segment,
    Segmented, Select, SelectOption, TextField, now,
};
use tidevann_shared::reset_question;

use crate::app::{Asking, Hand, Studio};
use crate::model::{FileKind, KINDS, PROJECTS, Project, bad_name, kind_of};

impl Studio {
    /// Does what the open question asks; a name refused keeps it open.
    pub fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &self.question else { return };
        let name = question.name.read(cx).value();
        match question.asking.clone() {
            Asking::New { project, kind } => {
                if bad_name(&name, &self.taken(project, kind, None)).is_some() {
                    return;
                }
                let file = self.backend.create_file(project, kind, name.trim(), now(cx));
                self.open(&file.id);
            }
            Asking::Delete { id } => {
                self.close_now(std::slice::from_ref(&id));
                self.backend.delete_file(&id);
            }
            Asking::Close { ids } => {
                for id in self.dirty(cx).iter().filter(|id| ids.contains(id)) {
                    self.save(id, cx);
                }
                // what could not be saved stays open
                if !self.dirty(cx).iter().any(|id| ids.contains(id)) {
                    self.close_now(&ids);
                }
            }
        }
        self.question = None;
        window.refresh();
        cx.notify();
    }

    fn ask_for(&mut self, change: impl FnOnce(&mut Project, &mut FileKind)) {
        if let Some(question) = &mut self.question
            && let Asking::New { project, kind } = &mut question.asking
        {
            change(project, kind);
        }
    }
}

fn close(hand: &Hand) -> impl Fn(&DialogClose, &mut Window, &mut App) + 'static {
    hand.hear(|app, _: &DialogClose, _, _| app.question = None)
}

/// A new file: its kind, its project and its name.
fn new_file(app: &Studio, project: Project, kind: FileKind, hand: &Hand, cx: &App) -> Option<Dialog> {
    let input = &app.question.as_ref()?.name;
    let typed = input.read(cx).value();
    let typed = typed.trim();
    let refusal = bad_name(typed, &app.taken(project, kind, None)).map(SharedString::from);
    let kinds = Segmented::new(
        "new-kind",
        "Kind",
        KINDS.map(|one| Segment::new(one.kind.name(), one.label)),
    )
    .fill()
    .value(SharedString::from(kind.name()))
    .on_change(hand.hear(|app, to: &SharedString, _, _| {
        if let Some(to) = KINDS.iter().find(|one| to == one.kind.name()) {
            app.ask_for(|_, kind| *kind = to.kind);
        }
    }));
    let projects = PROJECTS.map(|one| SelectOption::new(one.name(), one.name()));
    let projects = Select::new("new-project", "Project", projects)
        .value(Some(SharedString::from(project.name())))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(to) = Project::named(to) {
                app.ask_for(|project, _| *project = to);
            }
        }));
    let saved_as = format!(
        "Saved as {}{}.",
        if typed.is_empty() { "name" } else { typed },
        kind_of(kind).extension
    );
    let issue = refusal.clone().filter(|_| !typed.is_empty());
    let confirm = DialogConfirm::new("Make", hand.press(|app, window, cx| app.answer(window, cx))).reason(refusal);
    Some(
        Dialog::new("new-file", "New file")
            .initial_focus(input.focus_handle(cx))
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(confirm)
            .on_close(close(hand))
            .child(ControlField::new("kind", "Kind", kinds))
            .child(ControlField::new("project", "Project", projects))
            .child(TextField::new(input, "Name").description(saved_as).error(issue)),
    )
}

/// Closing tabs that hold changes not saved: save them first, close without them, or keep them open.
fn close_unsaved(app: &Studio, ids: &[String], hand: &Hand, cx: &App) -> Dialog {
    let dirty = app.dirty(cx);
    let names = ids.iter().filter(|id| dirty.contains(id)).map(|id| {
        let file = app.backend.file(id);
        file.map_or(id.as_str(), |file| file.name.as_str())
    });
    let names: Vec<&str> = names.collect();
    let (title, detail) = match names.as_slice() {
        [one] => (
            format!("Save the changes to {one}?"),
            "They are lost if the tab closes without saving.".to_owned(),
        ),
        many => (
            format!("Save the changes to {} files?", many.len()),
            format!(
                "{} hold changes that are lost if their tabs close without saving.",
                many.join(", ")
            ),
        ),
    };
    let left = ids.to_vec();
    let leave = Button::new("leave", "Don't save")
        .outline()
        .on_click(hand.press(move |app, _, _| {
            app.close_now(&left);
            app.question = None;
        }));
    Dialog::new("close", title)
        .width(DialogWidth::Sm)
        .fit_on_phone()
        .description(detail)
        .action(leave)
        .confirm(DialogConfirm::new(
            "Save",
            hand.press(|app, window, cx| app.answer(window, cx)),
        ))
        .on_close(close(hand))
}

/// The dialog the studio is asking in, if any.
pub fn question(app: &Studio, hand: &Hand, cx: &App) -> Option<AnyElement> {
    let dialog = match &app.question.as_ref()?.asking {
        Asking::New { project, kind } => new_file(app, *project, *kind, hand, cx)?.into_any_element(),
        Asking::Close { ids } => close_unsaved(app, ids, hand, cx).into_any_element(),
        Asking::Delete { id } => {
            let name = app.backend.file(id).map_or("this file", |file| file.name.as_str());
            let delete = DialogConfirm::new("Delete", hand.press(|app, window, cx| app.answer(window, cx)));
            ConfirmDialog::new("delete", format!("Delete {name}?"), delete.destructive())
                .detail(if app.dirty(cx).contains(id) {
                    "The file and the changes not saved in it are gone for good."
                } else {
                    "The file is gone for good; its runs stay in Runs."
                })
                .on_close(close(hand))
                .into_any_element()
        }
    };
    Some(dialog)
}

/// The window was asked to close over changes not saved.
pub fn leaving(app: &Studio, hand: &Hand) -> Option<ConfirmDialog> {
    app.leaving.then(|| {
        let leave = DialogConfirm::new("Leave", |_, window, _| window.remove_window()).destructive();
        ConfirmDialog::new("leaving", "Leave without saving?", leave)
            .detail("What you changed on this page has not been saved.")
            .cancel_label("Stay")
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.leaving = false))
    })
}

pub fn reset(app: &Studio, hand: &Hand) -> Option<ConfirmDialog> {
    let question = reset_question(&app.frame, hand)?;
    Some(
        question
            .detail("Files, runs and settings made since are gone, changes not saved too, and the page loads again."),
    )
}

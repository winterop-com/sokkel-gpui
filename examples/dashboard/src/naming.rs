//! Naming a new dashboard and what it starts with, or renaming one.

use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ConfirmDialog, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputEvent, InputState, SelectField,
    SelectOption, TextField, col,
};

use crate::app::{Dashboards, Hand};
use crate::model::{Dashboard, PRESETS};

const EMPTY: &str = "empty";
const CLASH: &str = "Another dashboard has this name.";

pub struct NameForm {
    name: Entity<InputState>,
    /// The starting dashboard it is a copy of.
    from: SharedString,
    /// The one being renamed; without it, a new one is made.
    renaming: Option<String>,
}

impl NameForm {
    fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    fn clashes(&self, app: &Dashboards, cx: &App) -> bool {
        let name = self.name(cx).to_lowercase();
        let mut others = app.boards.rows().iter();
        others.any(|board| board.name.to_lowercase() == name && Some(&board.id) != self.renaming.as_ref())
    }

    /// Why it cannot be named so.
    fn wrong(&self, app: &Dashboards, cx: &App) -> Option<&'static str> {
        if self.name(cx).is_empty() {
            Some("A dashboard needs a name.")
        } else {
            self.clashes(app, cx).then_some(CLASH)
        }
    }
}

impl Dashboards {
    /// Asks what to call a new dashboard, or the one named by `renaming`.
    pub fn ask_name(&mut self, renaming: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let board = renaming.and_then(|id| self.boards.get(id));
        let now = board.map(|board| board.name.clone()).unwrap_or_default();
        let renaming = board.map(|board| board.id.clone());
        let name = cx.new(|cx| InputState::new(window, cx).default_value(now));
        name.update(cx, |name, cx| name.focus(window, cx));
        cx.subscribe_in(&name, window, |app, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => app.keep_name(window, cx),
            _ => {}
        })
        .detach();
        self.naming = Some(NameForm {
            name,
            from: EMPTY.into(),
            renaming,
        });
    }

    fn keep_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.naming.take() else { return };
        cx.notify();
        if form.wrong(self, cx).is_some() {
            self.naming = Some(form);
            return;
        }
        let name = form.name(cx);
        match &form.renaming {
            Some(id) => self.rename(id, &name, window, cx),
            None => self.create(&name, &form.from, window, cx),
        }
    }
}

pub fn draw(app: &Dashboards, form: &NameForm, hand: &Hand, cx: &App) -> Dialog {
    let (title, act) = match form.renaming {
        Some(_) => ("Rename dashboard", "Rename"),
        None => ("New dashboard", "Create"),
    };
    let wrong = form.wrong(app, cx).map(SharedString::from);
    let clash = form.clashes(app, cx).then_some(CLASH);
    let starts = form.renaming.is_none().then(|| {
        let presets = PRESETS.map(|(id, name)| SelectOption::new(id, format!("A copy of {name} as it comes")));
        let starts = [SelectOption::new(EMPTY, "Empty")].into_iter().chain(presets);
        SelectField::new("from", "Starts as", starts)
            .value(form.from.clone())
            .on_change(hand.hear(|app, from: &SharedString, _, _| {
                if let Some(form) = &mut app.naming {
                    form.from = from.clone();
                }
            }))
    });
    Dialog::new("naming", title)
        .width(DialogWidth::Sm)
        .fit_on_phone()
        .confirm(DialogConfirm::new(act, hand.press(Dashboards::keep_name)).reason(wrong))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.naming = None))
        .child(
            col()
                .gap(px(16.0))
                .child(TextField::new(&form.name, "Name").error(clash))
                .children(starts),
        )
}

/// The question before a dashboard is deleted.
pub fn deleting(board: &Dashboard, hand: &Hand) -> ConfirmDialog {
    let id = board.id.clone();
    let delete = hand.press(move |app, window, cx| {
        app.deleting = None;
        app.delete(&id, window, cx);
    });
    let delete = DialogConfirm::new("Delete", delete).destructive();
    ConfirmDialog::new("deleting", format!("Delete {}?", board.name), delete)
        .detail(format!(
            "Its {} widgets and their to-dos go with it. This cannot be undone.",
            board.widgets.len()
        ))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.deleting = None))
}

//! The questions asked over a page: a project's name, and whether to delete one.

use gpui::{AnyElement, App, Focusable, Window, prelude::*};
use sokkel_gpui::{ConfirmDialog, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded as _, TextField};

use crate::app::{Asking, Cut, Hand};

fn close(hand: &Hand) -> impl Fn(&DialogClose, &mut Window, &mut App) + 'static {
    hand.hear(|app, _: &DialogClose, _, _| app.asking = None)
}

fn naming(app: &Cut, (title, act): (&'static str, &'static str), hand: &Hand, cx: &App) -> Dialog {
    let typed = app.name.read(cx).value();
    let clash = app.clash(&typed).then_some("Another project has this name.");
    let confirm = DialogConfirm::new(act, hand.press(|app, window, cx| app.name_it(window, cx)))
        .reason(app.bad_name(&typed).map(Into::into));
    Dialog::new("project-name", title)
        .width(DialogWidth::Sm)
        .fit_on_phone()
        .initial_focus(app.name.focus_handle(cx))
        .confirm(confirm)
        .on_close(close(hand))
        .child(TextField::new(&app.name, "Name").error(clash))
}

pub fn draw(app: &Cut, hand: &Hand, cx: &App) -> Option<AnyElement> {
    let dialog = match app.asking.as_ref()? {
        Asking::New => naming(app, ("New project", "Create"), hand, cx).into_any_element(),
        Asking::Rename(_) => naming(app, ("Rename project", "Rename"), hand, cx).into_any_element(),
        Asking::Delete(id) => {
            let project = app.projects.get(id)?;
            let gone = id.clone();
            let delete = hand.press(move |app, window, cx| app.delete(&gone, window, cx));
            let detail = format!(
                "Its {} clips go with it; the media in the bin stays. This cannot be undone.",
                project.edit.clips.len()
            );
            ConfirmDialog::new(
                "delete",
                format!("Delete {}?", project.name),
                DialogConfirm::new("Delete", delete).destructive(),
            )
            .detail(detail)
            .on_close(close(hand))
            .into_any_element()
        }
    };
    Some(dialog)
}

//! The questions the app asks in a dialog: a name, where to move, whether to delete or make a note.

use gpui::{App, Context, SharedString, Window, prelude::*};
use sokkel_gpui::{
    ConfirmDialog, Consequence, ConsequenceList, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded as _,
    TextField, TreeSelect, icons,
};
use tidevann_shared::reset_question;

use crate::app::{Hand, Notes, Question};
use crate::backend::{Asking, Placing};
use crate::vault::{ROOT, Vault, folder_and_below, folder_tree};

impl Notes {
    /// Why the name typed so far would be refused.
    fn name_refusal(&self, name: &str) -> Option<SharedString> {
        let question = self.question.as_ref()?;
        let refusal = match &question.asking {
            Asking::RenameNote { id } => self.vault().title_refusal(id, name),
            Asking::RenameFolder { .. } if name.trim().is_empty() => Some("A folder needs a name.".to_owned()),
            _ => None,
        };
        question.refused.clone().or(refusal.map(Into::into))
    }

    /// Why nothing moves into the folder picked.
    fn move_refusal(&self) -> Option<SharedString> {
        let question = self.question.as_ref()?;
        let vault = self.vault();
        let into = question.into();
        let (now, inside) = match &question.asking {
            Asking::MoveNote { id } => (vault.note(id)?.folder.as_deref(), Vec::new()),
            Asking::MoveFolder { id } => (vault.folder(id)?.parent.as_deref(), folder_and_below(vault, id)),
            _ => return None,
        };
        if into == now {
            return Some("It is there already.".into());
        }
        let within = into.is_some_and(|into| inside.iter().any(|id| id == into));
        within.then(|| "A folder cannot go inside itself.".into())
    }

    /// Does what the open question asks; it stays open where the app refuses the name.
    pub fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &self.question else { return };
        let name = question.name.read(cx).value().to_string();
        let into = question.into().map(str::to_owned);
        if self.name_refusal(&name).is_some() || self.move_refusal().is_some() {
            return;
        }
        let answered = match question.asking.clone() {
            Asking::NewFolder { parent } => {
                self.backend.create_folder(&name, parent.as_deref());
                Ok(())
            }
            Asking::RenameNote { id } => self.rename_note(&id, &name, window, cx),
            Asking::RenameFolder { id } => self.backend.rename_folder(&id, &name).map_err(Into::into),
            Asking::MoveNote { id } => {
                self.place(Placing::Note, &id, into.as_deref(), None, window, cx);
                Ok(())
            }
            Asking::MoveFolder { id } => {
                self.place(Placing::Folder, &id, into.as_deref(), None, window, cx);
                Ok(())
            }
            Asking::DeleteNote { id } => {
                self.delete_note(&id, window, cx);
                Ok(())
            }
            Asking::DeleteFolder { id } => {
                self.delete_folder(&id, window, cx);
                Ok(())
            }
            Asking::Create { title, folder } => {
                self.make(&title, folder, cx);
                Ok(())
            }
        };
        match (answered, &mut self.question) {
            (Err(why), Some(question)) => question.refused = Some(why),
            _ => self.question = None,
        }
        cx.notify();
    }
}

impl Question {
    /// The folder picked, or none for the vault's top.
    fn into(&self) -> Option<&str> {
        Some(self.into.as_ref()).filter(|into| *into != ROOT)
    }
}

fn close(hand: &Hand) -> impl Fn(&DialogClose, &mut Window, &mut App) + 'static {
    hand.hear(|app, _: &DialogClose, _, _| app.question = None)
}

/// A name typed and saved through the app, which may refuse it.
fn name(app: &Notes, title: String, verb: &'static str, hand: &Hand, cx: &App) -> Option<Dialog> {
    let input = &app.question.as_ref()?.name;
    let typed = input.read(cx).value();
    let refusal = app.name_refusal(&typed);
    let issue = refusal.clone().filter(|_| !typed.trim().is_empty());
    let confirm = DialogConfirm::new(verb, hand.press(|app, window, cx| app.answer(window, cx))).reason(refusal);
    Some(
        Dialog::new("name", title)
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(confirm)
            .on_close(close(hand))
            .child(TextField::new(input, "Name").error(issue)),
    )
}

/// Where a note or a folder goes: a folder picked from the vault's, or its top.
fn movement(app: &Notes, what: &str, hand: &Hand) -> Option<Dialog> {
    let question = app.question.as_ref()?;
    let tree = folder_tree(app.vault(), "Vault", app.backend.prefs.order);
    let pick = TreeSelect::new("move-into", "Into", tree)
        .value([question.into.clone()])
        .default_expanded([ROOT])
        .on_change(hand.hear(|app, ids: &[SharedString], _, _| {
            if let Some(question) = &mut app.question {
                question.into = ids.first().cloned().unwrap_or(ROOT.into());
            }
        }));
    let confirm = DialogConfirm::new("Move", hand.press(|app, window, cx| app.answer(window, cx)));
    Some(
        Dialog::new("move", format!("Move {what}"))
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(confirm.reason(app.move_refusal()))
            .on_close(close(hand))
            .child(pick),
    )
}

fn confirm(question: String, detail: String, verb: DialogConfirm, hand: &Hand) -> ConfirmDialog {
    ConfirmDialog::new("sure", question, verb)
        .detail(detail)
        .on_close(close(hand))
}

/// What goes with a folder: its notes, and the folders under it.
fn goes_with(vault: &Vault, folder: &str) -> ConsequenceList {
    let gone = folder_and_below(vault, folder);
    let inside = |folder: &String| gone.contains(folder);
    let notes = vault
        .notes
        .iter()
        .filter(|note| note.folder.as_ref().is_some_and(inside));
    let (notes, folders) = (notes.count(), gone.len() - 1);
    let counted = |count, one, more, icon| {
        Consequence::new(if count == 1 { one } else { more })
            .count(count)
            .icon(icon)
    };
    let mut items = vec![counted(notes, "Note", "Notes", icons::FILE_TEXT)];
    items.extend((folders > 0).then(|| counted(folders, "Folder", "Folders", icons::FOLDER)));
    ConsequenceList::new(items)
}

/// The dialog the app is asking in, if any.
pub fn question(app: &Notes, hand: &Hand, cx: &App) -> Option<gpui::AnyElement> {
    let vault = app.vault();
    let delete = || DialogConfirm::new("Delete", hand.press(|app, window, cx| app.answer(window, cx))).destructive();
    let dialog = match &app.question.as_ref()?.asking {
        Asking::NewFolder { parent } => {
            let title = match parent {
                Some(parent) => format!("New folder in {}", vault.path(Some(parent))),
                None => "New folder".to_owned(),
            };
            name(app, title, "Make", hand, cx)?.into_any_element()
        }
        Asking::RenameNote { .. } => name(app, "Rename note".to_owned(), "Rename", hand, cx)?.into_any_element(),
        Asking::RenameFolder { .. } => name(app, "Rename folder".to_owned(), "Rename", hand, cx)?.into_any_element(),
        Asking::MoveNote { id } => movement(app, &vault.note(id)?.title, hand)?.into_any_element(),
        Asking::MoveFolder { id } => movement(app, &vault.folder(id)?.name, hand)?.into_any_element(),
        Asking::DeleteNote { id } => {
            let detail = match vault.backlinks(id).len() {
                0 => "No note links to it.".to_owned(),
                1 => "1 note links to it; those links will lead nowhere.".to_owned(),
                many => format!("{many} notes link to it; those links will lead nowhere."),
            };
            confirm(format!("Delete {}?", vault.note(id)?.title), detail, delete(), hand).into_any_element()
        }
        Asking::DeleteFolder { id } => {
            let title = format!("Delete {}?", vault.folder(id)?.name);
            confirm(title, "What it holds goes with it.".to_owned(), delete(), hand)
                .child(goes_with(vault, id))
                .into_any_element()
        }
        Asking::Create { title, folder } => {
            let place = match folder {
                Some(folder) => format!(" in {}", vault.path(Some(folder))),
                None => String::new(),
            };
            let detail = format!("No note is named {title} yet. Make it{place} and open it.");
            let make = DialogConfirm::new("Make note", hand.press(|app, window, cx| app.answer(window, cx)));
            confirm(format!("Make {title}?"), detail, make, hand).into_any_element()
        }
    };
    Some(dialog)
}

pub fn reset(app: &Notes, hand: &Hand) -> Option<ConfirmDialog> {
    let question = reset_question(&app.frame, hand)?;
    Some(question.detail("Notes, folders and settings made since are gone, and the page loads again."))
}

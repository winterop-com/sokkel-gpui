//! The dialogs over the page: a playlist's name, new or changed, and the questions before a
//! playlist or every download goes.

use gpui::{AnyElement, App, SharedString, prelude::*};
use sokkel_gpui::{ConfirmDialog, DialogClose, DialogConfirm, PromptDialog, Toast, ToastKind, now};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Music};
use crate::catalog::format_bytes;
use crate::songs::songs_word;

/// The dialog that stands over the page.
#[derive(Clone)]
pub enum Asked {
    /// A name for a new playlist, which `songs` go on; `what` says what they are.
    New {
        songs: Vec<SharedString>,
        what: SharedString,
    },
    Rename(SharedString),
    Delete(SharedString),
    ClearDownloads,
}

impl Asked {
    pub fn new_playlist() -> Self {
        Self::New {
            songs: Vec::new(),
            what: SharedString::default(),
        }
    }
}

/// A playlist's name typed into a dialog.
fn name(title: &'static str, was: SharedString, verb: &'static str, hand: &Hand) -> PromptDialog {
    PromptDialog::new("playlist-name", title, "Name")
        .default_value(was.clone())
        .check(move |name| match name.trim() {
            "" => Some("Give it a name"),
            same if was == same => Some("The name is the same"),
            _ => None,
        })
        .submit_label(verb)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
}

pub fn draw(app: &Music, hand: &Hand, _: &App) -> Option<AnyElement> {
    let close = || hand.hear(|app: &mut Music, _: &DialogClose, _, _| app.asked = None);
    Some(match app.asked.clone()? {
        Asked::New { songs, what } => {
            let dialog = name("New playlist", SharedString::default(), "Create", hand);
            let dialog = match songs.is_empty() {
                true => dialog,
                false => dialog.description(format!("With {what}.")),
            };
            let make = hand.hear(move |app, name: &SharedString, window, cx| {
                let name = name.trim();
                let id = app.library.create_playlist(name, &songs, now(cx));
                let toast = Toast::new(format!("Made {name}")).kind(ToastKind::Success);
                let toast = match songs.len() {
                    0 => toast,
                    count => toast.description(format!("With {}.", songs_word(count))),
                };
                toast.show(window, cx);
                app.asked = None;
                app.go(&format!("playlists/{id}"));
            });
            dialog.on_submit(make).into_any_element()
        }
        Asked::Rename(id) => {
            let was = app.library.playlist(&id)?.name.clone();
            let rename = hand.hear(move |app, name: &SharedString, _, cx| {
                app.library.rename_playlist(&id, name.trim(), now(cx));
                app.asked = None;
            });
            name("Rename playlist", was, "Rename", hand)
                .on_submit(rename)
                .into_any_element()
        }
        Asked::Delete(id) => {
            let name = app.library.playlist(&id)?.name.clone();
            let question = format!("Delete {name}?");
            let delete = hand.press(move |app, window, cx| {
                app.library.delete_playlist(&id);
                app.asked = None;
                Toast::new(format!("Deleted {name}")).show(window, cx);
                app.go("playlists");
            });
            ConfirmDialog::new("delete", question, DialogConfirm::new("Delete", delete).destructive())
                .detail("The playlist goes; its songs stay in the library.")
                .on_close(close())
                .into_any_element()
        }
        Asked::ClearDownloads => {
            let rows = &app.library.downloads;
            let bytes = rows.iter().filter(|row| row.kept()).map(|row| row.bytes).sum();
            let clear = hand.press(|app, _, _| {
                app.library.downloads.clear();
                app.asked = None;
            });
            let confirm = DialogConfirm::new("Remove all", clear).destructive();
            ConfirmDialog::new("clear", "Remove every download?", confirm)
                .detail(format!(
                    "{} albums, {}, leave this device. They stay in the library.",
                    rows.len(),
                    format_bytes(bytes)
                ))
                .on_close(close())
                .into_any_element()
        }
    })
}

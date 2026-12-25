//! The question before models are deleted, saying what goes with them.

use gpui::prelude::*;
use sokkel_gpui::{ConfirmDialog, Consequence, ConsequenceList, DialogClose, DialogConfirm, icons};

use crate::app::{Hand, Models};
use crate::data::disk::model_path;
use crate::data::format::{bytes, counted};

pub fn question(app: &Models, hand: &Hand) -> Option<ConfirmDialog> {
    let doomed = app.doomed();
    let first = doomed.first()?;
    let one = doomed.len() == 1;
    let (question, detail) = match one {
        true => (
            format!("Delete {} {}?", first.name, first.quant),
            format!(
                "Its files are removed from {}. It can be pulled again later.",
                model_path(&app.engine.prefs.root, first)
            ),
        ),
        false => (
            format!("Delete {}?", counted(doomed.len() as f64, "model")),
            "Their files are removed from the disk. Each can be pulled again later.".to_owned(),
        ),
    };
    let size = doomed.iter().map(|model| model.size).sum();
    let files = doomed.iter().map(|model| model.files.len()).sum::<usize>();
    let talks = app.engine.conversations.rows().iter();
    let talks = talks
        .filter(|talk| doomed.iter().any(|model| model.id == talk.model))
        .count();
    let mut happens = vec![
        Consequence::new("Space freed")
            .detail(bytes(size))
            .icon(icons::HARD_DRIVE),
        Consequence::new("Files removed").count(files).icon(icons::FILE_TEXT),
    ];
    if talks > 0 {
        let label = if one {
            "Conversations that use it"
        } else {
            "Conversations that use them"
        };
        happens.push(
            Consequence::new(label)
                .count(talks)
                .detail("They keep their messages and ask for another model.")
                .icon(icons::MESSAGE_SQUARE),
        );
    }
    let delete = hand.press(Models::delete_doomed);
    let close = hand.hear(|app, _: &DialogClose, _, _| app.doomed.clear());
    let dialog = ConfirmDialog::new("delete", question, DialogConfirm::new("Delete", delete).destructive())
        .detail(detail)
        .on_close(close)
        .child(ConsequenceList::new(happens).heading("What this does"));
    Some(dialog)
}

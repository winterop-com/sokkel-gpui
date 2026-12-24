//! Every note in the vault, or in one folder and the folders under it, with a field that makes one.

use gpui::{AnyElement, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, Empty, Icon, IconButton, Moved, PageHeader, QuickAdd, RelativeTime, RowAction,
    ShellPage, Sort, StackPlace, Table, TagChips, icons, tokens,
};

use crate::app::{Hand, Notes};
use crate::backend::{Asking, Placing};
use crate::model::{Note, Order};
use crate::vault::{Vault, folder_and_below, note_icon, notes_in_order};

/// What a note dragged from a listing is to the vault's tree, which takes it into a folder.
pub const NOTE_KIND: &str = "note";

/// What a listing shows of a note.
#[derive(Clone)]
pub struct Listed {
    pub id: SharedString,
    title: SharedString,
    icon: Icon,
    folder: SharedString,
    tags: Vec<SharedString>,
    links_in: usize,
    updated: i64,
}

impl Listed {
    fn of(vault: &Vault, note: &Note) -> Self {
        Self {
            id: note.id.clone().into(),
            title: note.title.clone().into(),
            icon: note_icon(note),
            folder: vault.path(note.folder.as_deref()).into(),
            tags: vault
                .tags_of(&note.id)
                .iter()
                .map(|tag| format!("#{tag}").into())
                .collect(),
            links_in: vault.backlinks(&note.id).len(),
            updated: note.updated,
        }
    }
}

/// A name after its icon, cut short where there is no room.
#[derive(IntoElement)]
pub struct Named(pub Icon, pub SharedString);

impl RenderOnce for Named {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let t = tokens(window, cx);
        sokkel_gpui::row()
            .min_w_0()
            .gap(px(8.0))
            .child(self.0.size(px(16.0)).ink(t.color("muted-foreground")))
            .child(div().min_w_0().truncate().child(self.1))
    }
}

/// When a row's note last changed.
pub fn changed(id: &SharedString, at: i64) -> Cell {
    let id = SharedString::from(format!("changed-{id}"));
    Cell::element(RelativeTime::new(id, at).short().tab_stop(false)).muted()
}

fn columns() -> [Column<Listed>; 5] {
    [
        Column::new("title", "Name", |note: &Listed| {
            Cell::element(Named(note.icon, note.title.clone())).strong()
        })
        .share(px(224.0), 2.0)
        .sort(|note| note.title.to_lowercase()),
        Column::new("folder", "Folder", |note: &Listed| {
            let place = if note.folder.is_empty() {
                "Vault".into()
            } else {
                note.folder.clone()
            };
            Cell::text(place).muted()
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::Secondary)
        .sort(|note| note.folder.clone()),
        Column::new("tags", "Tags", |note: &Listed| {
            Cell::element(TagChips::new(
                SharedString::from(format!("tags-{}", note.id)),
                note.tags.clone(),
            ))
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::None),
        Column::new("links", "Links in", |note: &Listed| note.links_in.to_string())
            .width(px(96.0))
            .end()
            .stack(StackPlace::None)
            .sort(|note| note.links_in as f64),
        Column::new("updated", "Changed", |note: &Listed| changed(&note.id, note.updated))
            .width(px(136.0))
            .stack(StackPlace::Secondary)
            .sort(|note| note.updated as f64),
    ]
}

/// What a note's row offers in its menu.
pub fn note_actions(id: &str, hand: &Hand) -> Vec<RowAction> {
    let ask = |label: &'static str, icon, asking: Asking| {
        let act = hand.act(move |app, window, cx| app.ask(asking.clone(), window, cx));
        RowAction::new(label, act).icon(icon)
    };
    let id = id.to_owned();
    let shown = id.clone();
    vec![
        RowAction::new("Open", hand.act(move |app, _, _| app.open(&shown, None))).icon(icons::FILE_TEXT),
        ask("Rename", icons::PENCIL, Asking::RenameNote { id: id.clone() }),
        ask("Move to", icons::FOLDER_INPUT, Asking::MoveNote { id: id.clone() }),
        ask("Delete", icons::TRASH_2, Asking::DeleteNote { id })
            .destructive()
            .apart(),
    ]
}

/// A listing of notes, each opened by a press; newest change first unless they are given in order.
pub fn listing<'a>(
    vault: &Vault,
    notes: impl IntoIterator<Item = &'a Note>,
    ordered: bool,
    hand: &Hand,
) -> Table<Listed> {
    let rows: Vec<Listed> = notes.into_iter().map(|note| Listed::of(vault, note)).collect();
    let acts = hand.clone();
    Table::new("listed", "Notes", rows, |note: &Listed| note.id.clone(), columns())
        .named(|note| note.title.clone())
        .list()
        .compact()
        .min_width(None)
        .default_sort((!ordered).then(|| Sort::down("updated")))
        .on_open(hand.hear(|app, note: &Listed, _, _| app.open(&note.id, None)))
        .actions(move |note| note_actions(&note.id, &acts))
}

/// The buttons at a page's head: a new folder, and for a folder's own page what it takes.
fn head_actions(folder: Option<&str>, hand: &Hand) -> Vec<AnyElement> {
    let ask = |asking: Asking| hand.press(move |app, window, cx| app.ask(asking.clone(), window, cx));
    let icon = |id: &'static str, icon, label: &'static str, asking| {
        IconButton::new(id, icon, label)
            .on_click(ask(asking))
            .into_any_element()
    };
    let mut actions = Vec::new();
    if let Some(id) = folder.map(str::to_owned) {
        let renamed = Asking::RenameFolder { id: id.clone() };
        actions.push(icon("rename", icons::PENCIL, "Rename folder", renamed));
        actions.push(icon(
            "move",
            icons::FOLDER_INPUT,
            "Move folder",
            Asking::MoveFolder { id: id.clone() },
        ));
        actions.push(icon(
            "delete",
            icons::TRASH_2,
            "Delete folder",
            Asking::DeleteFolder { id },
        ));
    }
    let parent = folder.map(str::to_owned);
    let new = Button::new("new-folder-here", "New folder")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::FOLDER_PLUS)
        .on_click(ask(Asking::NewFolder { parent }));
    actions.push(new.into_any_element());
    actions
}

/// Where a row goes that was moved to `at` among `rows`: into the folder of the row before it, or
/// after it at the top, and its place among the notes there.
fn landing(rows: &[(String, Option<String>)], from: usize, at: usize) -> Option<(Option<String>, usize)> {
    let mut next = rows.to_vec();
    let moved = (from < next.len()).then(|| next.remove(from))?;
    let at = at.min(next.len());
    let beside = if at > 0 { next.get(at - 1) } else { next.first() };
    let into = beside.unwrap_or(&moved).1.clone();
    let index = next[..at].iter().filter(|(_, folder)| *folder == into).count();
    Some((into, index))
}

/// By name the notes are listed newest change first; in the reader's own order as the tree holds
/// them, each row dragged by its grip to another place. In either order a grip drags its row onto a
/// folder of the rail's tree.
pub fn draw(app: &Notes, folder: Option<String>, hand: &Hand) -> impl IntoElement {
    let vault = app.vault();
    let prefs = &app.backend.prefs;
    let manual = prefs.order == Order::Manual;
    let inside: Vec<&Note> = match &folder {
        _ if manual => notes_in_order(vault, folder.as_deref(), prefs.order, prefs.daily_folder.as_deref()),
        Some(folder) => {
            let within = folder_and_below(vault, folder);
            let inside = |note: &&Note| note.folder.as_ref().is_some_and(|folder| within.contains(folder));
            vault.notes.iter().filter(inside).collect()
        }
        None => vault.notes.iter().collect(),
    };
    let name = match &folder {
        Some(folder) => vault
            .folder(folder)
            .map_or("Folder".to_owned(), |folder| folder.name.clone()),
        None => "All notes".to_owned(),
    };

    let mut header = PageHeader::new("header", name.clone()).count(counted(inside.len()));
    if let Some(folder) = &folder {
        header = header.description(vault.path(Some(folder)));
    }
    for action in head_actions(folder.as_deref(), hand) {
        header = header.action(action);
    }

    let (known, into) = (vault.clone(), folder.clone());
    let add = QuickAdd::new(&app.quick_add)
        .placeholder(match &folder {
            Some(_) => format!("New note in {name}"),
            None => "New note".to_owned(),
        })
        .check(move |title| {
            known
                .resolve(title)
                .map(|_| format!("{} is already in the vault.", title.trim()))
        })
        .on_add(hand.hear(move |app, title: &SharedString, _, cx| app.make(title, into.clone(), cx)));

    let mut table = listing(vault, inside.iter().copied(), manual, hand)
        .drag_kind(NOTE_KIND)
        .empty_element(Empty::new("none", "No notes here").description("Name one in the field above and it opens."));
    if manual {
        let rows: Vec<_> = inside
            .iter()
            .map(|note| (note.id.clone(), note.folder.clone()))
            .collect();
        table = table.on_move(hand.hear(move |app, moved: &Moved, window, cx| {
            if let Some((into, at)) = landing(&rows, moved.from, moved.to) {
                app.place(Placing::Note, &moved.id, into.as_deref(), Some(at), window, cx);
            }
        }));
    }
    ShellPage::new().child(header).child(add).child(table)
}

pub fn counted(notes: usize) -> String {
    format!("{notes} {}", if notes == 1 { "note" } else { "notes" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_lands_in_the_folder_of_the_one_before_it() {
        let row = |id: &str, folder: Option<&str>| (id.to_owned(), folder.map(str::to_owned));
        let rows = [
            row("a", Some("jobs")),
            row("b", Some("jobs")),
            row("c", Some("people")),
            row("d", None),
        ];
        assert_eq!(landing(&rows, 3, 1), Some((Some("jobs".to_owned()), 1)));
        assert_eq!(landing(&rows, 0, 2), Some((Some("people".to_owned()), 1)));
        assert_eq!(landing(&rows, 2, 0), Some((Some("jobs".to_owned()), 0)));
        assert_eq!(landing(&rows, 0, 3), Some((None, 1)));
        assert_eq!(landing(&rows, 9, 0), None);
    }
}

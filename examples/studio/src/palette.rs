//! What the keyboard reaches: the command palette's groups, the palette that opens a file by its
//! name, and the window's shortcuts.

use gpui::App;
use sokkel_gpui::{
    CommandPalette, DialogClose, PaletteCommand, PaletteFilter, PaletteFoot, PaletteGroup, Shortcut, icons,
    place_commands,
};
use tidevann_shared::order::locale_compare;
use tidevann_shared::{MARK, demo_commands};

use crate::app::{Asking, Hand, Studio};
use crate::model::{KINDS, Project, WorkFile, counted};
use crate::shell::kind_icon;

/// Why a command waits: there is nothing to save.
pub const NOTHING_TO_SAVE: &str = "No changes to save.";

/// Files as commands that open them.
fn opens<'a>(title: &'static str, files: impl IntoIterator<Item = &'a WorkFile>, hand: &Hand) -> PaletteGroup {
    let commands = files.into_iter().map(|file| {
        let id = file.id.clone();
        let open = hand.act(move |app, _, _| app.open(&id));
        PaletteCommand::new(format!("{title}-{}", file.id), file.name.clone(), open)
            .icon(kind_icon(file.kind))
            .hint(file.project.name())
            .keywords([file.project.name(), file.kind.name()])
    });
    PaletteGroup::new(title, commands.collect::<Vec<_>>())
}

fn by_name(app: &Studio) -> Vec<&WorkFile> {
    let mut files: Vec<&WorkFile> = app.backend.files.iter().collect();
    files.sort_by(|a, b| locale_compare(&a.name, &b.name, false));
    files
}

pub fn commands(app: &Studio, hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
    let project = app.file().map_or(Project::Harbor, |file| file.project);
    let open = PaletteCommand::new("open-file", "Open a file", hand.act(|app, _, _| app.switching = true))
        .icon(icons::FOLDER_OPEN)
        .keys("mod-p");
    let new = KINDS.iter().map(|kind| {
        let asking = Asking::New {
            project,
            kind: kind.kind,
        };
        let ask = hand.act(move |app, window, cx| app.ask(asking.clone(), window, cx));
        PaletteCommand::new(
            format!("new-{}", kind.kind.name()),
            format!("New {}", kind.label.to_lowercase()),
            ask,
        )
        .icon(icons::FILE_PLUS)
        .keywords(["make", "create", kind.extension])
    });
    let save = PaletteCommand::new("save-all", "Save all", hand.act(|app, _, cx| app.save_all(cx)))
        .icon(icons::SAVE)
        .keys("mod-shift-s");
    let save = if app.dirty(cx).is_empty() {
        save.reason(Some(NOTHING_TO_SAVE.into()))
    } else {
        save
    };
    let own: Vec<PaletteCommand> = [open].into_iter().chain(new).chain([save]).collect();
    let tables = app.tables();
    let tables = tables.iter().map(|table| {
        let id = format!("table:{}", table.name);
        let open = hand.act(move |app, _, _| app.open(&id));
        PaletteCommand::new(format!("table-{}", table.name), table.name.clone(), open)
            .icon(icons::SHEET)
            .hint(counted(table.rows.len() as f64, "row", None))
            .keywords(["table", "sql"])
    });
    [PaletteGroup::new("Studio", own).rank(1)]
        .into_iter()
        .chain(
            place_commands(&app.places(hand), cx)
                .into_iter()
                .map(|group| group.title("Go to")),
        )
        .chain([
            opens("Files", by_name(app), hand).rank(5),
            PaletteGroup::new("Tables", tables.collect::<Vec<_>>()).rank(6),
        ])
        .chain(demo_commands(hand, cx))
        .collect()
}

/// The palette that opens a file by its name, the open ones first.
pub fn switcher(app: &Studio, hand: &Hand) -> CommandPalette {
    let open: Vec<&WorkFile> = app
        .backend
        .prefs
        .tabs
        .iter()
        .filter_map(|id| app.backend.file(id))
        .collect();
    let open = (!open.is_empty()).then(|| opens("Open", open, hand));
    CommandPalette::new("switcher", open.into_iter().chain([opens("Files", by_name(app), hand)]))
        .filter(PaletteFilter::Terms)
        .placeholder("Open a file by name")
        .title("Open a file")
        .empty("No file is named that.")
        .foot(PaletteFoot::new().mark(MARK).name("Studio").keys("mod-p"))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.switching = false))
}

pub fn shortcuts(app: &Studio, hand: &Hand) -> Vec<Shortcut> {
    let mut keys = vec![
        Shortcut::new("mod-p", hand.act(|app, _, _| app.switching = true))
            .label("Open a file")
            .group("Studio"),
        Shortcut::new("mod-shift-s", hand.act(|app, _, cx| app.save_all(cx)))
            .label("Save all")
            .group("Studio"),
    ];
    if app.file().is_some() {
        let save = hand.act(|app, _, cx| {
            if let Some(id) = app.file().map(|file| file.id.clone()) {
                app.save(&id, cx);
            }
        });
        keys.push(
            Shortcut::new("mod-s", save)
                .label("Save")
                .group("This file")
                .in_dialogs(),
        );
    }
    keys.into_iter().map(Shortcut::in_fields).collect()
}

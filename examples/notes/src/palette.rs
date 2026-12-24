//! What the keyboard reaches: the command palette's groups, the palette that opens a note by its
//! name, and the window's shortcuts.

use gpui::{App, Task};
use sokkel_gpui::{
    CommandPalette, DialogClose, PaletteCommand, PaletteFilter, PaletteFoot, PaletteGroup, PaletteSearch, Shortcut,
    icons, place_commands, today,
};
use tidevann_shared::{Demo as _, MARK, demo_commands};

use crate::app::{Hand, Notes};
use crate::backend::Asking;
use crate::vault::note_icon;

/// Notes as commands that open them, each found by its tags too.
fn opens<'a>(title: &'static str, ids: impl IntoIterator<Item = &'a String>, app: &Notes, hand: &Hand) -> PaletteGroup {
    let vault = app.vault();
    let notes = ids.into_iter().filter_map(|id| vault.note(id));
    let commands = notes.map(|note| {
        let id = note.id.clone();
        let open = hand.act(move |app, _, _| app.open(&id, None));
        let command = PaletteCommand::new(format!("{title}-{}", note.id), note.title.clone(), open)
            .icon(note_icon(note))
            .keywords(vault.tags_of(&note.id).iter().cloned());
        match &note.folder {
            Some(folder) => command.hint(vault.path(Some(folder))),
            None => command,
        }
    });
    PaletteGroup::new(title, commands.collect::<Vec<_>>())
}

pub fn commands(app: &Notes, wide: bool, hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
    let shown = app.panel_shown(wide);
    let words = if shown {
        "Hide links and outline"
    } else {
        "Show links and outline"
    };
    let own = [
        PaletteCommand::new(
            "new-note",
            "New note",
            hand.act(|app, window, cx| {
                let beside = app.beside();
                app.new_note(beside, window, cx);
            }),
        )
        .icon(icons::FILE_PLUS),
        PaletteCommand::new(
            "new-folder",
            "New folder",
            hand.act(|app, window, cx| app.ask(Asking::NewFolder { parent: app.beside() }, window, cx)),
        )
        .icon(icons::FOLDER_PLUS),
        PaletteCommand::new(
            "today",
            "Open today's note",
            hand.act(|app, window, cx| app.open_day(today(cx), window, cx)),
        )
        .icon(icons::CALENDAR_DAYS)
        .keywords(["daily", "journal"]),
        PaletteCommand::new(
            "switch",
            "Open a note by name",
            hand.act(|app, _, _| app.switching = true),
        )
        .icon(icons::FILE_TEXT)
        .keys("mod-o"),
        PaletteCommand::new(
            "panel",
            words,
            hand.act(move |app, _, _| app.show_panel(wide, !app.panel_shown(wide))),
        )
        .icon(icons::PANEL_RIGHT)
        .keywords(["backlinks", "outline", "panel"]),
    ];
    let vault = app.vault();
    [PaletteGroup::new("Notes", own).rank(1)]
        .into_iter()
        .chain(
            place_commands(&app.places(hand), cx)
                .into_iter()
                .map(|group| group.title("Go to")),
        )
        .chain([
            opens("Recent", &app.backend.prefs.recent, app, hand).rank(4),
            opens("All notes", vault.by_name(), app, hand).rank(5),
        ])
        .chain(demo_commands(hand, cx))
        .collect()
}

/// The palette that opens a note by its name, or makes one by it.
pub fn switcher(app: &Notes, hand: &Hand) -> CommandPalette {
    let vault = app.vault().clone();
    let make = hand.clone();
    let search = PaletteSearch::new(move |typed, _| {
        let typed = typed.trim().to_owned();
        if typed.is_empty() || vault.resolve(&typed).is_some() {
            return Task::ready(Ok(Vec::new()));
        }
        let title = typed.clone();
        let act = make.act(move |app, _, cx| app.make(&title, app.beside(), cx));
        let command = PaletteCommand::new("make", format!("Make {typed}"), act)
            .icon(icons::FILE_PLUS)
            .detail("A new note by that name");
        Task::ready(Ok(vec![PaletteGroup::new("Make", [command])]))
    });
    let groups = [
        opens("Recent", &app.backend.prefs.recent, app, hand),
        opens("Notes", app.vault().by_name(), app, hand),
    ];
    CommandPalette::new("switcher", groups)
        .filter(PaletteFilter::Terms)
        .placeholder("Open a note by name")
        .title("Open a note")
        .empty("No note is named that.")
        .foot(PaletteFoot::new().mark(MARK).name("Notes").keys("mod-o"))
        .search(search)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.switching = false))
}

pub fn shortcuts(app: &Notes, hand: &Hand) -> Vec<Shortcut> {
    let everywhere = [
        Shortcut::new("mod-o", hand.act(|app, _, _| app.switching = true)).label("Open a note by name"),
        Shortcut::new(
            "mod-shift-d",
            hand.act(|app, window, cx| app.open_day(today(cx), window, cx)),
        )
        .label("Open today's note"),
        Shortcut::new("mod-shift-f", hand.act(|app, _, _| app.go("search"))).label("Search the vault"),
    ];
    let mut keys: Vec<Shortcut> = everywhere.into_iter().map(|key| key.group("Notes")).collect();
    if app.note().is_some() {
        let view = hand.act(|app, _, _| {
            if let Some(id) = app.note().map(|note| note.id.clone()) {
                app.backend.set_view(&id, app.backend.view(&id).next());
            }
        });
        let here = [
            Shortcut::new("mod-e", view).label("Show the editor, both or the page"),
            Shortcut::new("mod-s", hand.act(|app, _, cx| app.save(cx))).label("Save now"),
        ];
        keys.extend(here.into_iter().map(|key| key.group("This note")));
    }
    keys.into_iter().map(Shortcut::in_fields).collect()
}

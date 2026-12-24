//! What stands around the pages: the rail with the vault's tree, the trail and its search, the
//! status line and the window's keys.

use gpui::{App, Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Crumb, DragData, Empty, IconButton, MarkdownScale, MarkdownView, MenuItem, PaletteFilter,
    Rail, RailBody, RailEntry, RailGroup, Search, SearchField, SearchHit, Shell, ShellPage, StartRename, StatusItem,
    StatusLine, StatusTone, TopBar, Tree, TreeMove, TreeNode, TreeOrder, TreeRename, dates::clock_time, icons, listen,
    row, tokens, zone,
};
use tidevann_shared::{Demo as _, MARK, account_menu};

use crate::app::{Hand, Notes};
use crate::backend::{Asking, Placing, SaveState};
use crate::model::{Order, word_count};
use crate::pages::{self, NOTE_KIND};
use crate::search::quick_search;
use crate::vault::vault_tree;
use crate::{dialogs, palette, settings};

/// A tree row's folder, or none where it stands for a note.
fn folder_of(id: &str) -> Option<&str> {
    id.strip_prefix("folder:")
}

impl Notes {
    /// Whether the panel beside a note shows: a column kept shown or hidden on a wide window, a sheet
    /// opened for a moment on a narrow one.
    pub fn panel_shown(&self, wide: bool) -> bool {
        if wide { self.backend.prefs.panel } else { self.sheet }
    }

    pub fn show_panel(&mut self, wide: bool, show: bool) {
        if wide {
            self.backend.prefs.panel = show;
        } else {
            self.sheet = show;
        }
    }

    pub fn places(&self, hand: &Hand) -> [RailGroup; 2] {
        let page = self.frame.page();
        let page = match page {
            "" | "note" | "folder" => "notes",
            page => page,
        };
        let entry = |id: &'static str, label: &'static str, icon| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .active(page == id)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let vault = self.vault();
        [
            RailGroup::new(
                "vault",
                [
                    entry("notes", "All notes", icons::LIBRARY).count(vault.notes.len()),
                    entry("daily", "Daily", icons::CALENDAR_DAYS),
                    entry("tags", "Tags", icons::HASH).count(vault.tags().len()),
                    entry("graph", "Graph", icons::NETWORK),
                    entry("search", "Search", icons::SEARCH),
                ],
            ),
            RailGroup::new("system", [entry("settings", "Settings", icons::SETTINGS)]).title("System"),
        ]
    }

    fn rail(&self, hand: &Hand, cx: &Context<Self>) -> Rail {
        let (home, account) = (hand.go("notes"), hand.clone());
        let search = row()
            .w_full()
            .gap(px(4.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(SearchField::new(&self.filter).placeholder("Filter").shortcut(false)),
            )
            .child(new_note(hand))
            .child(
                IconButton::new("new-folder", icons::FOLDER_PLUS, "New folder")
                    .on_click(hand.press(|app, window, cx| app.ask(Asking::NewFolder { parent: None }, window, cx))),
            );
        Rail::new("rail", "Notes", self.places(hand))
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .body(
                RailBody::new(self.tree(hand, cx))
                    .title("Vault")
                    .search(search)
                    .under_places(),
            )
            .foot(move |room, _, _| account_menu(room, "ada", &account))
    }

    fn tree(&self, hand: &Hand, cx: &Context<Self>) -> Tree {
        let prefs = &self.backend.prefs;
        let nodes = vault_tree(self.vault(), prefs.daily_folder.as_deref(), prefs.order);
        let chosen = match self.frame.page() {
            "note" => Some(self.rest()),
            "folder" => Some(format!("folder:{}", self.rest())),
            _ => None,
        };
        let (app, acts) = (cx.weak_entity(), hand.clone());
        Tree::new("tree", "Vault", nodes)
            .query(self.filter.read(cx).value())
            .selected(chosen)
            .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
                let Some(id) = ids.first() else { return };
                match folder_of(id) {
                    Some(folder) => app.go(&format!("folder/{folder}")),
                    None => app.open(id, None),
                }
            }))
            .default_open(["folder:runbooks", "folder:jobs"])
            .open_on_choose()
            .actions(move |node, rename| row_actions(node, rename, &acts))
            // a name the vault refuses is said under the field, which stays open with it
            .on_rename(move |to: &TreeRename, window, cx| {
                let renamed = app.update(cx, |app, cx| match folder_of(&to.id) {
                    Some(folder) => {
                        cx.notify();
                        app.backend.rename_folder(folder, &to.name).map_err(Into::into)
                    }
                    None => app.rename_note(&to.id, &to.name, window, cx),
                });
                renamed.ok()?.err()
            })
            .on_move(hand.hear(|app, to: &TreeMove, window, cx| {
                let into = to.to.parent.as_deref().and_then(folder_of);
                let (what, id) = match folder_of(&to.id) {
                    Some(folder) => (Placing::Folder, folder),
                    None => (Placing::Note, to.id.as_ref()),
                };
                app.place(what, id, into, Some(to.to.index), window, cx);
            }))
            .order(TreeOrder {
                band: Some(std::rc::Rc::new(|node: &TreeNode| {
                    if folder_of(&node.id).is_some() {
                        "folder"
                    } else {
                        "note"
                    }
                })),
                sorted: prefs.order == Order::Name,
            })
            .accepts(|drag: &DragData| drag.kind == NOTE_KIND)
            .node_of(|drag: &DragData| Some(drag.id.clone()))
    }

    fn top(&self, label: SharedString, hand: &Hand) -> TopBar {
        let vault = self.vault().clone();
        let go = |path: String| {
            let go = hand.go(path);
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| go(window, cx)
        };
        let mut trail = vec![Crumb::new("Notes").on_click(go("notes".to_owned()))];
        if let Some(folder) = self.beside() {
            trail.push(Crumb::new(vault.path(Some(&folder))).on_click(go(format!("folder/{folder}"))));
        }
        let tag = self.rest();
        if self.frame.page() == "tags" && !tag.is_empty() {
            trail.push(Crumb::new("Tags").on_click(go("tags".to_owned())));
            trail.push(Crumb::new(format!("#{tag}")));
        } else {
            trail.push(Crumb::new(label));
        }
        let (asked, shown) = (vault.clone(), vault);
        let search = Search::new("search", move |query, _| Task::ready(Ok(quick_search(&asked, query))))
            .placeholder("Search notes")
            .on_open(hand.hear(|app, hit: &SearchHit, _, _| app.open(&hit.result.id, None)))
            .on_see_all(hand.hear(|app, query: &SharedString, _, _| app.go(&format!("search/{query}"))))
            .preview(move |hit, _, _| {
                let note = shown.note(&hit.result.id)?;
                Some(MarkdownView::new("preview", note.body.clone()).scale(MarkdownScale::Document))
            });
        TopBar::new("top").trail(trail).search(search).action(new_note(hand))
    }

    fn status(&self, cx: &App) -> StatusLine {
        let line = StatusLine::new();
        let line = match &self.backend.save {
            _ if self.backend.is_drafted() => line.note("Saving").live(),
            SaveState::Idle => line.note("All changes saved"),
            SaveState::Saved { at } => line.note(format!("Saved at {}", clock_time(*at, &zone(cx)))),
            SaveState::Failed { reason } => line.note(format!("Not saved: {reason}")).tone(StatusTone::Warn),
        };
        let Some(note) = self.note() else { return line };
        let links = self.vault().backlinks(&note.id).len();
        line.item(StatusItem::new(word_count(&note.body).to_string()).label("words"))
            .item(StatusItem::new(links.to_string()).label("links in"))
    }

    /// What the page is called in the trail.
    fn label(&self) -> SharedString {
        let vault = self.vault();
        let named = match self.frame.page() {
            "" | "notes" => Some("All notes".to_owned()),
            "daily" => Some("Daily".to_owned()),
            "tags" => Some("Tags".to_owned()),
            "graph" => Some("Graph".to_owned()),
            "search" => Some("Search".to_owned()),
            "note" => self.note().map(|note| note.title.clone()),
            "folder" => vault.folder(&self.rest()).map(|folder| folder.name.clone()),
            _ => None,
        };
        named.unwrap_or_else(|| "Not found".to_owned()).into()
    }
}

/// The button that makes a note beside the one shown.
fn new_note(hand: &Hand) -> IconButton {
    IconButton::new("new-note", icons::FILE_PLUS, "New note").on_click(hand.press(|app, window, cx| {
        let beside = app.beside();
        app.new_note(beside, window, cx);
    }))
}

/// What the note or the folder a tree row stands for offers; Rename renames the row in place.
fn row_actions(node: &TreeNode, rename: StartRename, hand: &Hand) -> Vec<MenuItem> {
    let ask = |label: &'static str, icon, asking: Asking| {
        let act = hand.press(move |app, window, cx| app.ask(asking.clone(), window, cx));
        MenuItem::action(label, act).icon(icon)
    };
    let renames = MenuItem::action("Rename", move |_, window, cx| rename(window, cx)).icon(icons::PENCIL);
    if let Some(id) = folder_of(&node.id).map(str::to_owned) {
        let within = id.clone();
        let note = hand.press(move |app, window, cx| app.new_note(Some(within.clone()), window, cx));
        let parent = Some(id.clone());
        return vec![
            MenuItem::action("New note", note).icon(icons::FILE_PLUS).into(),
            ask("New folder", icons::FOLDER_PLUS, Asking::NewFolder { parent }).into(),
            MenuItem::Separator,
            renames.into(),
            ask("Move to", icons::FOLDER_INPUT, Asking::MoveFolder { id: id.clone() }).into(),
            MenuItem::Separator,
            ask("Delete", icons::TRASH_2, Asking::DeleteFolder { id })
                .destructive()
                .into(),
        ];
    }
    let id = node.id.to_string();
    let shown = id.clone();
    let open = hand.press(move |app, _, _| app.open(&shown, None));
    vec![
        MenuItem::action("Open", open).icon(icons::FILE_TEXT).into(),
        renames.into(),
        ask("Move to", icons::FOLDER_INPUT, Asking::MoveNote { id: id.clone() }).into(),
        MenuItem::Separator,
        ask("Delete", icons::TRASH_2, Asking::DeleteNote { id })
            .destructive()
            .into(),
    ]
}

/// A page for an address that leads nowhere: a note or a folder deleted since, or a mistyped one.
fn gone(what: &str, hand: &Hand) -> ShellPage {
    let home = Button::new("home", "All notes")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, _| app.go("notes")));
    ShellPage::new().child(
        Empty::new("gone", format!("No {what} here"))
            .description("It was deleted, or the address is wrong.")
            .action(home),
    )
}

impl Render for Notes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let t = tokens(window, cx);
        let wide = window.viewport_size().width >= t.length("breakpoint-lg");
        listen("keys", palette::shortcuts(self, &hand), window, cx);

        let label = self.label();
        let rest = self.rest();
        let note = self.note().map(|note| note.id.clone());
        let folder = self.vault().folder(&rest).map(|folder| folder.id.clone());
        let content = match (self.frame.page(), note, folder) {
            ("" | "notes", ..) => pages::all_notes(self, None, &hand).into_any_element(),
            ("folder", _, Some(folder)) => pages::all_notes(self, Some(folder), &hand).into_any_element(),
            ("folder", ..) => gone("folder", &hand).into_any_element(),
            ("note", Some(note), _) => pages::note(self, &note, &hand, window, cx).into_any_element(),
            ("note", ..) => gone("note", &hand).into_any_element(),
            ("daily", ..) => pages::daily(self, &hand, window, cx).into_any_element(),
            ("tags", ..) if rest.is_empty() => pages::tags(self, &hand, window, cx).into_any_element(),
            ("tags", ..) => pages::tag(self, &rest, &hand).into_any_element(),
            ("graph", ..) => pages::graph(self, &hand, window, cx).into_any_element(),
            ("search", ..) => pages::search(self, &hand, window, cx).into_any_element(),
            _ => gone("page", &hand).into_any_element(),
        };

        // the search page's address follows what is typed there, which is not going to another page
        let route = match self.frame.page() {
            "search" => "search".to_owned(),
            _ => self.frame.path.join("/"),
        };
        let commands = palette::commands(self, wide, &hand, cx);
        let shell = Shell::new("notes")
            .rail(self.rail(&hand, cx))
            .top(self.top(label, &hand))
            .foot(self.status(cx))
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        let shell = match self.note().map(|note| note.id.clone()) {
            Some(note) => shell
                .panel(pages::note_panel(self, &note, &hand))
                .panel_open(self.panel_shown(wide))
                .on_panel_open_change(hand.hear(move |app, open: &bool, _, _| app.show_panel(wide, *open))),
            None => shell,
        };
        let settings = self
            .frame
            .settings
            .clone()
            .map(|section| settings::draw(self, section, &hand, window, cx));
        div()
            .size_full()
            .child(shell.child(content))
            .children(settings)
            .children(dialogs::question(self, &hand, cx))
            .children(dialogs::reset(self, &hand))
            .children(self.switching.then(|| palette::switcher(self, &hand)))
    }
}

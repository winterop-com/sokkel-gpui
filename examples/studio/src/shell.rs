//! What stands around the pages: the rail with the workspace's tree, the trail, the status line and
//! the window's keys.

use gpui::{App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Crumb, Empty, Icon, IconButton, MenuItem, PaletteFilter, Rail, RailBody, RailEntry, RailGroup,
    SearchField, Shell, ShellPage, StartRename, StatusItem, StatusLine, StatusTone, Tokens, TopBar, Tree, TreeMove,
    TreeNode, TreeRename, icons, listen, numbers::locale_number, row, tokens, zone,
};
use tidevann_shared::{Demo as _, MARK, account_menu, backend::Saving};

use crate::app::{Asking, Hand, Studio};
use crate::model::{FileKind, KINDS, PROJECTS, Project, RunState, WorkFile, clock, counted, file_order, kind_of};
use crate::{dialogs, pages, palette, settings};

pub fn kind_icon(kind: FileKind) -> Icon {
    match kind {
        FileKind::Pipeline => icons::WORKFLOW,
        FileKind::Schema => icons::BRACES,
        FileKind::Query => icons::DATABASE,
    }
}

/// The project a tree row stands for, and the kind when it is one of its groups.
fn place_of(id: &str) -> Option<(Project, Option<FileKind>)> {
    if let Some(project) = id.strip_prefix("project:") {
        return Some((Project::named(project)?, None));
    }
    let (project, kind) = id.strip_prefix("group:")?.split_once(':')?;
    let kind = KINDS.iter().find(|one| one.kind.name() == kind)?;
    Some((Project::named(project)?, Some(kind.kind)))
}

fn group_id(project: Project, kind: FileKind) -> String {
    format!("group:{}:{}", project.name(), kind.name())
}

impl Studio {
    /// The workspace as a tree: each project's files by kind, then the tables its queries read.
    fn tree_nodes(&self, dirty: &[String], t: &Tokens) -> Vec<TreeNode> {
        let file = |file: &WorkFile| {
            let node = TreeNode::new(file.id.clone(), file.name.clone()).icon(kind_icon(file.kind));
            if dirty.contains(&file.id) {
                node.dot(t.color("warning"), "Not saved")
            } else {
                node
            }
        };
        let group = |project: Project, kind: FileKind| {
            let files = self.backend.files.iter();
            let mut files: Vec<&WorkFile> = files
                .filter(|file| file.project == project && file.kind == kind)
                .collect();
            files.sort_by(|a, b| file_order(a, b));
            TreeNode::new(group_id(project, kind), kind_of(kind).plural)
                .keeps_name()
                .children(files.into_iter().map(file))
        };
        let projects = PROJECTS.iter().map(|project| {
            TreeNode::new(format!("project:{}", project.name()), project.name())
                .icon(icons::FOLDER_OPEN)
                .keeps_name()
                .children(KINDS.iter().map(|kind| group(*project, kind.kind)))
        });
        let tables = self.tables();
        let tables = tables.iter().map(|table| {
            TreeNode::new(format!("table:{}", table.name), table.name.clone())
                .icon(icons::SHEET)
                .meta(locale_number(table.rows.len() as f64))
                .keeps_name()
        });
        let tables = TreeNode::new("tables", "Tables")
            .icon(icons::SQUARE_TERMINAL)
            .keeps_name()
            .children(tables);
        projects.chain([tables]).collect()
    }

    fn tree(&self, dirty: &[String], hand: &Hand, t: &Tokens, cx: &Context<Self>) -> Tree {
        let mut open = vec!["project:harbor".to_owned()];
        open.extend(KINDS.iter().map(|kind| group_id(Project::Harbor, kind.kind)));
        if let Some(file) = self.file() {
            open.push(format!("project:{}", file.project.name()));
            open.push(group_id(file.project, file.kind));
        }
        let (app, acts) = (cx.weak_entity(), hand.clone());
        let kinds: Vec<(String, Project, FileKind)> = self
            .backend
            .files
            .iter()
            .map(|file| (file.id.clone(), file.project, file.kind))
            .collect();
        let dirty_ones = dirty.to_vec();
        Tree::new("tree", "Workspace", self.tree_nodes(dirty, t))
            .query(self.filter.read(cx).value())
            .selected(self.tab())
            .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
                if let Some(id) = ids.first().filter(|id| app.has_tab(id)) {
                    app.open(id);
                }
            }))
            .default_open(open)
            .actions({
                let files = self.backend.files.clone();
                move |node, rename| row_actions(node, rename, &files, &dirty_ones, &acts)
            })
            // a name the workspace refuses is said under the field, which stays open with it
            .on_rename(move |to: &TreeRename, _, cx| {
                let renamed = app.update(cx, |app, cx| {
                    cx.notify();
                    app.rename(&to.id, &to.name)
                });
                renamed.ok()?.err()
            })
            .on_move(hand.hear(|app, to: &TreeMove, _, _| {
                if let Some((project, kind)) = to.to.parent.as_deref().and_then(place_of) {
                    // dropped on a project, a file goes to the end of its kind's group there
                    app.backend.move_file(&to.id, project, kind.map(|_| to.to.index));
                }
            }))
            .can_move(move |id, into| {
                let moving = kinds.iter().find(|(one, ..)| one == id.as_ref());
                match moving.zip(into.and_then(|into| place_of(into))) {
                    // a file reorders within its kind's group, and moves into another project's
                    Some(((_, _, kind), (_, Some(into)))) => into == *kind,
                    Some(((_, from, _), (project, None))) => project != *from,
                    None => false,
                }
            })
    }

    pub fn places(&self, hand: &Hand) -> [RailGroup; 2] {
        let page = self.frame.page();
        let entry = |id: &'static str, label: &'static str, icon, path: &str, active: bool| {
            let go = hand.go(path);
            RailEntry::new(id, label)
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let work = matches!(page, "" | "file" | "table");
        [
            RailGroup::new(
                "studio",
                [
                    entry("workspace", "Workspace", icons::FILE_CODE, "", work),
                    entry("runs", "Runs", icons::HISTORY, "runs", page == "runs").count(self.backend.runs.len()),
                ],
            ),
            RailGroup::new(
                "system",
                [entry("settings", "Settings", icons::SETTINGS, "settings", false)],
            )
            .title("System"),
        ]
    }

    fn rail(&self, dirty: &[String], hand: &Hand, t: &Tokens, cx: &Context<Self>) -> Rail {
        let (home, account) = (hand.go(""), hand.clone());
        let search = row()
            .w_full()
            .gap(px(4.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(SearchField::new(&self.filter).placeholder("Filter")),
            )
            .child(new_file("rail-new", ControlSize::Md, hand));
        Rail::new("rail", "Studio", self.places(hand))
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .body(
                RailBody::new(self.tree(dirty, hand, t, cx))
                    .title("Workspace")
                    .search(search)
                    .under_places(),
            )
            .foot(move |room, _, _| account_menu(room, "ada", &account))
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let named = self.frame.path.get(1).cloned().unwrap_or_default();
        match self.frame.page() {
            "file" if self.file().is_some() => {
                let file = self.file().into_iter();
                file.flat_map(|file| {
                    [
                        Crumb::new(file.project.name()),
                        Crumb::new(kind_of(file.kind).plural),
                        Crumb::new(file.name.clone()).code(),
                    ]
                })
                .collect()
            }
            "table" => vec![Crumb::new("Tables"), Crumb::new(named).code()],
            "runs" => {
                let go = hand.go("runs");
                let run = self.backend.runs.iter().find(|run| run.id == named);
                [Crumb::new("Runs").on_click(move |_, window, cx| go(window, cx))]
                    .into_iter()
                    .chain(run.map(|run| Crumb::new(format!("Run {}", run.number))))
                    .collect()
            }
            _ => vec![Crumb::new("Workspace")],
        }
    }

    fn status(&self, dirty: &[String], cx: &App) -> StatusLine {
        let files = &self.backend.files;
        let going = self.backend.runs.iter().filter(|run| run.state == RunState::Running);
        let going = going.count();
        let line = StatusLine::new();
        let line = match (self.frame.saving(), self.saved_at) {
            (Saving::Saving, _) => line.note("Saving").live(),
            (Saving::Failed(why), _) => line.note(format!("Not saved: {why}")).tone(StatusTone::Warn),
            _ if !dirty.is_empty() => line.note(format!("{} not saved", counted(dirty.len() as f64, "file", None))),
            (_, Some(at)) => line.note(format!("Saved at {}", clock(at, &zone(cx)))),
            _ => line.note("All changes saved"),
        };
        let line = if going > 0 {
            line.live().item(StatusItem::new(going.to_string()).label("running"))
        } else {
            line
        };
        let tabs = self.backend.prefs.tabs.iter();
        let open = tabs.filter(|tab| self.backend.file(tab).is_some()).count();
        let line = if open > 0 {
            line.item(StatusItem::new(open.to_string()).label("open"))
        } else {
            line
        };
        line.item(StatusItem::new(files.len().to_string()).label("files"))
    }
}

/// The button that makes a file beside the one shown.
pub fn new_file(id: &'static str, size: ControlSize, hand: &Hand) -> IconButton {
    let ask = hand.press(|app, window, cx| app.ask(app.beside(), window, cx));
    IconButton::new(id, icons::FILE_PLUS, "New file")
        .size(size)
        .on_click(ask)
}

/// What a tree row offers; Rename renames the row in place.
fn row_actions(
    node: &TreeNode,
    rename: StartRename,
    files: &[WorkFile],
    dirty: &[String],
    hand: &Hand,
) -> Vec<MenuItem> {
    if let Some((project, only)) = place_of(&node.id) {
        let kinds = KINDS.iter().filter(|kind| only.is_none_or(|only| only == kind.kind));
        let new = kinds.map(|kind| {
            let asking = Asking::New {
                project,
                kind: kind.kind,
            };
            let ask = hand.press(move |app, window, cx| app.ask(asking.clone(), window, cx));
            MenuItem::action(format!("New {}", kind.label.to_lowercase()), ask)
                .icon(kind_icon(kind.kind))
                .into()
        });
        return new.collect();
    }
    let id = node.id.to_string();
    let opened = id.clone();
    let open = hand.press(move |app, _, _| app.open(&opened));
    let open = MenuItem::action("Open", open);
    if id.starts_with("table:") {
        return vec![open.icon(icons::SHEET).into()];
    }
    let Some(file) = files.iter().find(|file| file.id == id) else {
        return Vec::new();
    };
    let mut items = vec![
        open.icon(icons::FILE_CODE).into(),
        MenuItem::action("Rename", move |_, window, cx| rename(window, cx))
            .icon(icons::PENCIL)
            .into(),
    ];
    if dirty.contains(&id) {
        let saved = id.clone();
        let save = hand.press(move |app, _, cx| app.save(&saved, cx));
        items.push(MenuItem::action("Save", save).icon(icons::SAVE).into());
    }
    items.push(MenuItem::Separator);
    let others = PROJECTS.iter().filter(|project| **project != file.project);
    items.extend(others.map(|project| {
        let (id, project) = (id.clone(), *project);
        let act = hand.press(move |app, _, _| app.backend.move_file(&id, project, None));
        MenuItem::action(format!("Move to {}", project.name()), act)
            .icon(icons::FOLDER_INPUT)
            .into()
    }));
    let delete = hand.press(move |app, window, cx| app.ask(Asking::Delete { id: id.clone() }, window, cx));
    items.push(MenuItem::Separator);
    items.push(
        MenuItem::action("Delete", delete)
            .icon(icons::TRASH_2)
            .destructive()
            .into(),
    );
    items
}

/// The workspace with no tab open: a way to open a file or make one.
fn home(hand: &Hand) -> ShellPage {
    let new = hand.press(|app, window, cx| app.ask(app.beside(), window, cx));
    let actions = row()
        .flex_wrap()
        .justify_center()
        .gap(px(8.0))
        .child(
            Button::new("open", "Open a file")
                .icon(icons::FOLDER_OPEN)
                .size(ControlSize::Sm)
                .on_click(hand.press(|app, _, _| app.switching = true)),
        )
        .child(
            Button::new("new", "New pipeline")
                .icon(icons::FILE_PLUS)
                .outline()
                .size(ControlSize::Sm)
                .on_click(new),
        );
    ShellPage::new().fill().child(
        Empty::new("home", "No file open")
            .description("Open a pipeline, a schema or a query from the workspace, or make a new one.")
            .action(actions),
    )
}

/// What stands for an address that leads nowhere.
pub fn gone(why: &'static str, hand: &Hand) -> Empty {
    let home = Button::new("home", "Back to the workspace")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, _| app.go("")));
    Empty::new("gone", "Nothing here").description(why).action(home)
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let t = tokens(window, cx);
        listen("keys", palette::shortcuts(self, &hand), window, cx);
        self.arrive();
        self.sit_down(window, cx);

        let content = match (self.frame.page(), self.frame.path.get(1).cloned()) {
            ("file" | "table", _) => pages::work(self, &hand, window, cx).into_any_element(),
            ("runs", None) => pages::runs(self, &hand, cx).into_any_element(),
            ("runs", Some(id)) => pages::run(self, &id, &hand, cx).into_any_element(),
            ("", _) => home(&hand).into_any_element(),
            _ => {
                let gone = gone("The address is wrong, or what it named was deleted.", &hand);
                ShellPage::new().fill().child(gone).into_any_element()
            }
        };

        let dirty = self.dirty(cx);
        let save_all = IconButton::new("save-all", icons::SAVE, "Save all")
            .disabled(dirty.is_empty())
            .on_click(hand.press(|app, _, cx| app.save_all(cx)));
        let top = TopBar::new("top")
            .trail(self.trail(&hand))
            .action(save_all)
            .action(new_file("top-new", ControlSize::Md, &hand));
        let shell = Shell::new("studio")
            .rail(self.rail(&dirty, &hand, &t, cx))
            .top(top)
            .foot(self.status(&dirty, cx))
            .route(self.frame.path.join("/"))
            .commands(palette::commands(self, &hand, cx))
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        let settings = self.frame.settings.clone();
        let settings = settings.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell.child(content))
            .children(settings)
            .children(dialogs::question(self, &hand, cx))
            .children(dialogs::leaving(self, &hand))
            .children(dialogs::reset(self, &hand))
            .children(self.switching.then(|| palette::switcher(self, &hand)))
    }
}

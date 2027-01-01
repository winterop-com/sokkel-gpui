//! The app around its pages: the rail, the palette, the status line, and what is asked over a page.

use gpui::{App, Context, IntoElement, Render, Window, div, prelude::*};
use sokkel_gpui::{
    ControlSize, Crumb, IconButton, NotFound, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup, RailMode,
    Shell, ShellPage, StatusItem, TopBar, icons, place_commands, tokens,
};
use tidevann_shared::{Demo as _, account_menu, demo_commands, reset_question, saving_line};

use crate::app::{Asking, Cut, Hand, ME};
use crate::model::length_text;
use crate::{dialogs, editor, pages, settings};

/// How many projects the rail lists under Recent.
const RECENT: usize = 5;

impl Cut {
    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let entry = |id: String, path: String, label: gpui::SharedString, icon, active| {
            let go = hand.go(path);
            RailEntry::new(id, label)
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let place = |id: &str, label: &'static str, icon, active| {
            entry(id.to_owned(), id.to_owned(), label.into(), icon, active)
        };
        let here = self.open_project().map(|project| &project.id);
        let recent = self.by_updated().into_iter().take(RECENT).map(|project| {
            let path = format!("p/{}", project.id);
            let active = here == Some(&project.id);
            entry(project.id.clone(), path, project.name.clone(), icons::FILM, active)
        });
        let projects = matches!(self.frame.page(), "" | "projects");
        [
            RailGroup::new(
                "home",
                [place("projects", "Projects", icons::CLAPPERBOARD, projects).keywords(["edits", "list"])],
            ),
            RailGroup::new("recent", recent.collect::<Vec<_>>()).title("Recent"),
            RailGroup::new("system", [place("settings", "Settings", icons::SETTINGS_2, false)]).title("System"),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let new = hand.act(|app, window, cx| app.ask(Asking::New, window, cx));
        let mut commands = vec![PaletteCommand::new("new", "New project", new).icon(icons::PLUS)];
        if let Some(project) = self.open_project() {
            let (one, other) = (project.id.clone(), project.id.clone());
            let rename = hand.act(move |app, window, cx| app.ask(Asking::Rename(one.clone()), window, cx));
            let copy = hand.act(move |app, window, cx| app.duplicate(&other, window, cx));
            commands.extend([
                PaletteCommand::new("rename", "Rename this project", rename).icon(icons::PENCIL_LINE),
                PaletteCommand::new("duplicate", "Duplicate this project", copy).icon(icons::COPY),
            ]);
        }
        place_commands(places, cx)
            .into_iter()
            .chain([PaletteGroup::new("Projects", commands).rank(5)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let up = |label: &'static str| {
            let go = hand.go("projects");
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        match self.open_project() {
            Some(project) => vec![up("Tidevann"), up("Projects"), Crumb::new(project.name.clone())],
            None => vec![up("Tidevann"), Crumb::new("Projects")],
        }
    }
}

impl Render for Cut {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.stills.begin();
        self.follow_address(window, cx);
        let hand = Hand::new(cx);
        let places = self.places(&hand);
        let commands = self.commands(&places, &hand, cx);
        let route = self.frame.path.join("/");

        // the editor needs the width, and its sidebar is the media; on a phone the rail is the drawer behind the menu
        // button, the way back to the projects
        let mode = if self.editor.is_some() && !tokens(window, cx).phone {
            RailMode::None
        } else {
            RailMode::App
        };
        let content = match (self.frame.path.as_slice(), &self.editor) {
            (_, Some(_)) => ShellPage::new().fill().children(editor::draw(self, &hand, window, cx)),
            ([], _) => ShellPage::new().children(pages::projects::draw(self, &hand, window, cx)),
            ([page, ..], _) if page == "projects" => {
                ShellPage::new().children(pages::projects::draw(self, &hand, window, cx))
            }
            _ => {
                let home = hand.press(|app, _, _| app.go("projects"));
                ShellPage::new().child(NotFound::new("missing", format!("#/{route}")).on_home(home))
            }
        };

        let (home, account) = (hand.go("projects"), hand.clone());
        let rail = Rail::new("rail", "Tidevann", places)
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account));
        let new = IconButton::new("new-project", icons::PLUS, "New project")
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, window, cx| app.ask(Asking::New, window, cx)));
        let trail = self.trail(&hand);
        let top = match self.editor {
            Some(_) => editor::top(self, trail, &hand),
            None => TopBar::new("top").trail(trail).action(new),
        };
        let mut shell = Shell::new("cut")
            .rail(rail)
            .top(top)
            .rail_mode(mode)
            .route(route)
            .commands(commands);
        if let Some(project) = self.open_project() {
            let length = StatusItem::new(length_text(project.edit.length())).label("length");
            shell = shell.foot(saving_line(&self.frame).item(length));
        }
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell.child(content))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(dialogs::draw(self, &hand, cx))
            .children(editor::export_dialog::draw(self, &hand, window, cx))
            .children(reset_question(&self.frame, &hand))
    }
}

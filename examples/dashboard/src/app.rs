//! The app's state and its frame: the dashboards in the rail, the one the address names, the list of
//! them all, and the live source's own line at the foot.

use std::rc::Rc;

use gpui::{App, Context, IntoElement, Render, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    Button, ControlSize, Crumb, Empty, IconButton, Moved, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup,
    Shell, ShellPage, StatusItem, StatusLine, StatusTone, TopBar, icons, now, place_commands, zone,
};
use sokkel_gpui_charts::DashboardEdit;
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands, reset_question};

use crate::configure::{self, ConfigureForm};
use crate::live::{Live, clock_of};
use crate::model::{Dashboard, Prefs, Todo, Widget, in_order, seed_dashboards, seed_todos};
use crate::naming::{self, NameForm};
use crate::{board, list, settings};

pub type Hand = tidevann_shared::Hand<Dashboards>;

/// What is kept for the next start; no rows while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    boards: Option<Vec<Dashboard>>,
    todos: Option<Vec<Todo>>,
}

pub struct Dashboards {
    pub frame: Frame,
    pub prefs: Prefs,
    pub boards: Collection<Dashboard>,
    pub todos: Collection<Todo>,
    pub live: Rc<Live>,
    /// The widgets of the dashboard shown while they are arranged.
    pub edit: DashboardEdit<Widget>,
    pub configuring: Option<ConfigureForm>,
    pub naming: Option<NameForm>,
    /// The dashboard asked about before it is deleted.
    pub deleting: Option<String>,
    /// The question before the edits are thrown away stands.
    pub leaving: bool,
}

impl Demo for Dashboards {
    const NAME: &'static str = "dashboard";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = now(cx);
        let mut app = Self {
            frame: Frame::new("live", window, cx),
            prefs: Prefs::default(),
            boards: Collection::new("dashboard", seed_dashboards(now)),
            todos: Collection::new("todo", seed_todos(now)),
            live: Rc::new(Live::begin(now, zone(cx))),
            edit: DashboardEdit::default(),
            configuring: None,
            naming: None,
            deleting: None,
            leaving: false,
        };
        app.go("");
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            boards: self.boards.kept(),
            todos: self.todos.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.boards.restore(kept.boards);
        self.todos.restore(kept.todos);
        self.go("");
    }

    /// Reads the source once it is time to, while anyone can see it.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        if self.prefs.live && window.is_visible() && now - self.live.at >= self.prefs.pace.every() {
            Rc::make_mut(&mut self.live).tick(now);
            cx.notify();
        }
    }

    /// A bare address is the first dashboard's. Going to another one leaves the edits of this one.
    fn go(&mut self, path: &str) {
        let was = self.frame.path.clone();
        self.frame.go(path);
        if self.frame.path.is_empty()
            && let Some(first) = self.order().first()
        {
            self.frame.path = vec!["d".into(), first.clone()];
        }
        if self.frame.path != was {
            self.edit = DashboardEdit::default();
            self.configuring = None;
        }
    }

    /// Everything as the demo started, on its first dashboard: the one shown may be gone.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::start(window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.rail_collapsed = was.frame.rail_collapsed;
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "live" => (prefs.live, prefs.pace, prefs.twelve_hour) = (fresh.live, fresh.pace, fresh.twelve_hour),
            "editing" => prefs.confirm_cancel = fresh.confirm_cancel,
            _ => {}
        }
    }
}

impl Dashboards {
    /// Every dashboard, as the rail lists them.
    pub fn in_order(&self) -> Vec<&Dashboard> {
        in_order(self.boards.rows(), &self.prefs.order)
    }

    /// Their ids in that order.
    pub fn order(&self) -> Vec<String> {
        self.in_order().iter().map(|board| board.id.clone()).collect()
    }

    /// The dashboard the address names.
    pub fn board(&self) -> Option<&Dashboard> {
        match self.frame.path.as_slice() {
            [page, id] if page == "d" => self.boards.get(id),
            _ => None,
        }
    }

    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let shown = self.board().map(|board| board.id.as_str());
        let to = |entry: RailEntry, path: String| {
            let go = hand.go(path);
            entry.on_go(move |_, window, cx| go(window, cx))
        };
        let all = RailEntry::new("dashboards", "All dashboards")
            .icon(icons::LAYOUT_GRID)
            .active(self.frame.page() == "dashboards")
            .keywords(["list", "order", "manage"])
            .count(self.boards.rows().len());
        let boards = self.in_order().into_iter().map(|board| {
            let entry = RailEntry::new(board.id.clone(), board.name.clone())
                .icon(icons::LAYOUT_DASHBOARD)
                .active(shown == Some(board.id.as_str()));
            to(entry, format!("d/{}", board.id))
        });
        let settings = RailEntry::new("settings", "Settings").icon(icons::SETTINGS_2);
        [
            RailGroup::new("home", [to(all, "dashboards".into())]),
            RailGroup::new("boards", boards)
                .title("Dashboards")
                .on_move(hand.hear(|app, moved: &Moved, _, _| app.reorder(moved))),
            RailGroup::new("system", [to(settings, "settings".into())]).title("System"),
        ]
    }

    /// What follows or holds the source: its words and its icon.
    fn turn_live(&self) -> (&'static str, sokkel_gpui::Icon) {
        if self.prefs.live {
            ("Pause live data", icons::PAUSE)
        } else {
            ("Follow live data", icons::PLAY)
        }
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let new = PaletteCommand::new(
            "new",
            "New dashboard",
            hand.act(|app, window, cx| app.ask_name(None, window, cx)),
        );
        let mut commands = vec![new.icon(icons::PLUS)];
        if let Some(board) = self.board() {
            let (rename, duplicate) = (board.id.clone(), board.id.clone());
            let rename = hand.act(move |app, window, cx| app.ask_name(Some(&rename), window, cx));
            let duplicate = hand.act(move |app, window, cx| app.duplicate(&duplicate, window, cx));
            commands.push(PaletteCommand::new("rename", "Rename this dashboard", rename).icon(icons::PENCIL_LINE));
            commands.push(PaletteCommand::new("duplicate", "Duplicate this dashboard", duplicate).icon(icons::COPY));
        }
        let (words, icon) = self.turn_live();
        let live = hand.act(|app, _, _| app.prefs.live = !app.prefs.live);
        let live = PaletteCommand::new("live", words, live).icon(icon);
        commands.push(live.keywords(["live", "stream", "pause"]));
        place_commands(places, cx)
            .into_iter()
            .chain([PaletteGroup::new("Dashboards", commands).rank(5)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// When the source was last read, and how it goes.
    fn foot(&self, cx: &App) -> StatusLine {
        let (live, prefs) = (&self.live, &self.prefs);
        let last = clock_of(live.at, prefs.twelve_hour, true, &zone(cx));
        let line = if prefs.live {
            let pace = prefs.pace.label().to_lowercase();
            StatusLine::new()
                .live()
                .note(format!("Live, read {pace}, last at {last}"))
        } else {
            StatusLine::new().note(format!("Paused at {last}"))
        };
        let troubled = live.troubled();
        let line = if troubled > 0 {
            line.tone(StatusTone::Warn)
        } else {
            line
        };
        line.item(StatusItem::new(live.running().to_string()).label("running"))
            .item(StatusItem::new(troubled.to_string()).label("sites in trouble"))
    }

    fn page(&self, hand: &Hand, cx: &App) -> ShellPage {
        let page = ShellPage::new();
        if self.frame.page() == "dashboards" {
            return page.fill().children(list::draw(self, hand));
        }
        if let Some(board) = self.board() {
            return page.children(board::draw(self, board, hand, cx));
        }
        let act = |label: &'static str| Button::new("on", label).outline().size(ControlSize::Sm);
        page.child(if self.boards.rows().is_empty() {
            let new = hand.press(|app, window, cx| app.ask_name(None, window, cx));
            Empty::new("none", "No dashboards")
                .description("Make a dashboard to put widgets on.")
                .action(act("New dashboard").on_click(new))
        } else {
            let address = self.frame.path.join("/");
            Empty::new("none", "Nothing at this address")
                .description(format!("There is no dashboard at #/{address}."))
                .action(act("See every dashboard").on_click(hand.press(|app, _, _| app.go("dashboards"))))
        })
    }

    fn top(&self, hand: &Hand) -> TopBar {
        let home = hand.go("");
        let home = Crumb::new("Tidevann").on_click(move |_, window, cx| home(window, cx));
        let here = if self.frame.page() == "dashboards" {
            Some(Crumb::new("Dashboards"))
        } else {
            self.board().map(|board| Crumb::new(board.name.clone()))
        };
        let act = |id: &'static str, icon, label| IconButton::new(id, icon, label).size(ControlSize::Sm);
        let (words, icon) = self.turn_live();
        TopBar::new("top")
            .trail([Some(home), here].into_iter().flatten())
            .action(
                act("new", icons::PLUS, "New dashboard")
                    .on_click(hand.press(|app, window, cx| app.ask_name(None, window, cx))),
            )
            .action(act("live", icon, words).on_click(hand.press(|app, _, _| app.prefs.live = !app.prefs.live)))
    }
}

impl Render for Dashboards {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let places = self.places(&hand);
        let commands = self.commands(&places, &hand, cx);
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Tidevann", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account).local());
        let leaving = self.board().filter(|_| self.leaving);
        let deleting = self.deleting.as_ref().and_then(|id| self.boards.get(id));
        gpui::div()
            .size_full()
            .child(
                Shell::new("dashboard")
                    .rail(rail)
                    .top(self.top(&hand))
                    .foot(self.foot(cx))
                    .route(self.frame.path.join("/"))
                    .commands(commands)
                    .child(self.page(&hand, cx)),
            )
            .children(self.configuring.as_ref().map(|form| configure::draw(form, &hand)))
            .children(leaving.map(|board| board::leaving(board, &hand)))
            .children(self.naming.as_ref().map(|form| naming::draw(self, form, &hand, cx)))
            .children(deleting.map(|board| naming::deleting(board, &hand)))
            .children(
                self.frame
                    .settings
                    .clone()
                    .map(|section| settings::draw(self, section, &hand, cx)),
            )
            .children(reset_question(&self.frame, &hand))
    }
}

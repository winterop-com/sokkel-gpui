//! The app's state and its frame: the places and the boards in the rail, the page the address
//! names with what it holds while it is open, and the palette's commands.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Context, IntoElement, Render, SharedString, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Crumb, PageState, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup, Shell, ShellPage, Toast, ToastKind,
    TopBar, desktop, icons, place_commands,
};
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands, reset_question, saving_line};

use crate::chart_view::Drawings;
use crate::dialogs::{self, Over};
use crate::model::{Board, Choice, Dataset, Preferences, SavedChart, order_boards};
use crate::pages::{self, Page};
use crate::seed::{seed_boards, seed_charts, seed_datasets};
use crate::shape::Readings;
use crate::{settings, share};

pub type Hand = tidevann_shared::Hand<Visualizer>;

/// What is kept for the next start; nothing of what is as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Preferences,
    datasets: Option<Vec<Dataset>>,
    charts: Option<Vec<SavedChart>>,
    boards: Option<Vec<Board>>,
}

pub struct Visualizer {
    pub frame: Frame,
    pub prefs: Preferences,
    pub datasets: Collection<Dataset>,
    pub charts: Collection<SavedChart>,
    pub boards: Collection<Board>,
    pub page: Page,
    pub over: Option<Over>,
    /// Where the person was going when a chart's unsaved changes held them.
    leaving: Option<Leaving>,
    /// The packed chart of the link last opened, until its page is made.
    pub link: Option<String>,
    /// How many links have been opened, which tells their pages apart.
    links: usize,
    /// The datasets' values read by type, each until its rows or its columns change.
    readings: RefCell<HashMap<String, Rc<Readings>>>,
    pub drawings: Drawings,
}

enum Leaving {
    To(String),
    /// Out of the app: its window was asked to close.
    Window,
}

impl Demo for Visualizer {
    const NAME: &'static str = "dataviz";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn title() -> String {
        "Visualizer".to_owned()
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = cx.weak_entity();
        desktop::before_closing(window, cx, move |_, cx| {
            let asks = app.update(cx, |app, cx| {
                let asks = app.unsaved(cx);
                if asks {
                    app.leaving = Some(Leaving::Window);
                    cx.notify();
                }
                asks
            });
            !asks.unwrap_or(false)
        });
        let mut app = Self {
            frame: Frame::new("charts", window, cx),
            prefs: Preferences::default(),
            datasets: Collection::new("dataset", seed_datasets()),
            charts: Collection::new("chart", seed_charts()),
            boards: Collection::new("board", seed_boards()),
            page: Page::Unmade,
            over: None,
            leaving: None,
            link: None,
            links: 0,
            readings: RefCell::default(),
            drawings: Drawings::default(),
        };
        app.open("");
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
            datasets: self.datasets.kept(),
            charts: self.charts.kept(),
            boards: self.boards.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.datasets.restore(kept.datasets);
        self.charts.restore(kept.charts);
        self.boards.restore(kept.boards);
        self.page = Page::Unmade;
    }

    /// The question before unsaved changes are left stands from the next draw on, as only that
    /// knows the draft's name.
    fn go(&mut self, path: &str) {
        let over = path == "settings" || path.starts_with("settings/");
        let elsewhere = key_of(path.split('/')) != self.key();
        if !over && elsewhere && matches!(self.page, Page::Builder(_)) {
            self.leaving = Some(Leaving::To(path.to_owned()));
        } else {
            self.open(path);
        }
    }

    /// Everything as the demo started, on its first page: the one shown may be gone.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::start(window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.rail_collapsed = was.frame.rail_collapsed;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Preferences::default(), &mut self.prefs);
        match section {
            "charts" => {
                (prefs.palette, prefs.aggregate, prefs.suggestions) =
                    (fresh.palette, fresh.aggregate, fresh.suggestions);
            }
            "numbers" => (prefs.numbers, prefs.decimals) = (fresh.numbers, fresh.decimals),
            _ => return,
        }
        self.frame.follow(Ok(()), cx);
    }
}

/// What tells one page from the next: its name and what it shows. A board presented is the same
/// page as the board.
fn key_of<'a>(path: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    path.filter(|part| !part.is_empty()).take(2).collect()
}

impl Visualizer {
    fn key(&self) -> Vec<&str> {
        key_of(self.frame.path.iter().map(String::as_str))
    }

    /// Goes to an address, whatever the page held.
    pub fn open(&mut self, path: &str) {
        let was: Vec<String> = self.key().into_iter().map(str::to_owned).collect();
        match path.trim_start_matches('/').strip_prefix("shared/") {
            Some(packed) => {
                self.links += 1;
                self.link = Some(packed.to_owned());
                self.frame.go(&format!("shared/{}", self.links));
            }
            None => self.frame.go(path),
        }
        if self.frame.settings.is_some() {
            return;
        }
        if self.frame.path.is_empty() {
            self.frame.path = vec!["datasets".to_owned()];
        }
        if self.key() != was {
            self.page = Page::Unmade;
            self.over = None;
            self.drawings.clear();
            let datasets = &self.datasets;
            let current = |id: &String, read: &mut Rc<Readings>| datasets.get(id).is_some_and(|one| read.read(one));
            self.readings.borrow_mut().retain(current);
        }
    }

    pub fn set_prefs(&mut self, change: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        change(&mut self.prefs);
        self.frame.follow(Ok(()), cx);
    }

    /// A dataset's values read by type.
    pub fn readings(&self, dataset: &Dataset) -> Rc<Readings> {
        let mut all = self.readings.borrow_mut();
        if let Some(read) = all.get(&dataset.id).filter(|read| read.read(dataset)) {
            return read.clone();
        }
        let read = Rc::new(Readings::of(dataset));
        all.insert(dataset.id.clone(), read.clone());
        read
    }

    /// The second part of the address: what the page shows.
    pub fn shown(&self) -> Option<&str> {
        self.frame.path.get(1).map(String::as_str)
    }

    pub fn dataset(&self) -> Option<&Dataset> {
        (self.frame.page() == "datasets")
            .then(|| self.shown())?
            .and_then(|id| self.datasets.get(id))
    }

    pub fn board(&self) -> Option<&Board> {
        (self.frame.page() == "boards")
            .then(|| self.shown())?
            .and_then(|id| self.boards.get(id))
    }

    pub fn presenting(&self) -> bool {
        self.frame.page() == "boards" && self.frame.path.get(2).is_some_and(|mode| mode == "present")
    }

    pub fn ordered_boards(&self) -> Vec<&Board> {
        order_boards(self.boards.rows(), self.prefs.board_order.as_deref())
    }

    fn leave(&mut self, window: &mut Window) {
        match self.leaving.take() {
            Some(Leaving::To(to)) => self.open(&to),
            Some(Leaving::Window) => window.remove_window(),
            None => {}
        }
    }

    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let to = |entry: RailEntry, path: String| {
            let go = hand.go(path);
            entry.on_go(move |_, window, cx| go(window, cx))
        };
        let (page, shown) = (self.frame.page(), self.shown());
        let counts = |entry: RailEntry, count: usize| if count > 0 { entry.count(count) } else { entry };
        let datasets = RailEntry::new("datasets", "Datasets")
            .description("Tables of data to chart")
            .icon(icons::DATABASE)
            .active(matches!(page, "datasets" | "build"))
            .keywords(["data", "import", "tables"]);
        let charts = RailEntry::new("charts", "Charts")
            .description("Saved charts")
            .icon(icons::CHART_COLUMN)
            .active(page == "charts")
            .keywords(["saved", "views"]);
        let boards = RailEntry::new("boards", "Boards")
            .description("Charts arranged together")
            .icon(icons::LAYOUT_GRID)
            .active(page == "boards" && shown.is_none())
            .keywords(["dashboards"]);
        let each = self.ordered_boards().into_iter().map(|board| {
            let entry = RailEntry::new(format!("board-{}", board.id), board.name.clone())
                .icon(icons::LAYOUT_DASHBOARD)
                .active(page == "boards" && shown == Some(&board.id));
            to(entry, format!("boards/{}", board.id))
        });
        let settings = RailEntry::new("settings", "Settings")
            .icon(icons::SETTINGS_2)
            .keywords(["preferences", "palette", "numbers"]);
        [
            RailGroup::new(
                "main",
                [
                    to(counts(datasets, self.datasets.rows().len()), "datasets".into()),
                    to(counts(charts, self.charts.rows().len()), "charts".into()),
                    to(boards, "boards".into()),
                ],
            ),
            RailGroup::new("board-list", each).title("Boards"),
            RailGroup::new("system", [to(settings, "settings".into())]).title("System"),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let import = hand.act(|app, window, cx| app.ask_import(window, cx));
        let mut actions = vec![
            PaletteCommand::new("import", "Import data", import)
                .hint("CSV, TSV or JSON")
                .icon(icons::UPLOAD),
        ];
        if let Some(first) = self.datasets.rows().first() {
            let build = hand.go(format!("build/{}", first.id));
            let build = PaletteCommand::new("chart-new", "New chart", build);
            actions.push(build.hint(format!("From {}", first.name)).icon(icons::PLUS));
        }
        let board = hand.act(|app, window, cx| app.ask_board(None, None, window, cx));
        actions.push(PaletteCommand::new("board-new", "New board", board).icon(icons::PLUS));
        let link = hand.act(|app, window, cx| app.ask_link(window, cx));
        actions.push(
            PaletteCommand::new("link-open", "Open a shared link", link)
                .icon(icons::LINK)
                .keywords(["paste", "shared chart"]),
        );
        let datasets = self.datasets.rows().iter().map(|one| {
            let go = hand.go(format!("datasets/{}", one.id));
            PaletteCommand::new(format!("dataset-{}", one.id), one.name.clone(), go)
                .hint(format!("{} rows", locale_number(one.rows.len() as f64)))
                .icon(icons::DATABASE)
                .keywords(one.columns.iter().map(|column| column.name.clone()))
        });
        let charts = self.charts.rows().iter().map(|chart| {
            let go = hand.go(format!("charts/{}", chart.id));
            let command = PaletteCommand::new(format!("chart-{}", chart.id), chart.name.clone(), go)
                .icon(chart.spec.view.icon())
                .keywords([chart.spec.view.id()]);
            match self.datasets.get(&chart.dataset_id) {
                Some(dataset) => command.hint(dataset.name.clone()),
                None => command,
            }
        });
        let boards = self.ordered_boards().into_iter().flat_map(|board| {
            let go = hand.go(format!("boards/{}", board.id));
            let present = hand.go(format!("boards/{}/present", board.id));
            [
                PaletteCommand::new(format!("board-{}", board.id), board.name.clone(), go)
                    .hint(format!("{} charts", board.items.len()))
                    .icon(icons::LAYOUT_DASHBOARD),
                PaletteCommand::new(
                    format!("board-present-{}", board.id),
                    format!("Present {}", board.name),
                    present,
                )
                .icon(icons::PRESENTATION)
                .keywords(["full screen", "present"]),
            ]
        });
        let own = match &self.page {
            Page::Builder(builder) => pages::builder::commands(self, builder, hand, cx),
            Page::Board(desk) => pages::board::commands(self, desk, hand),
            _ => None,
        };
        own.into_iter()
            .chain(place_commands(places, cx))
            .chain([
                PaletteGroup::new("Actions", actions).rank(5),
                PaletteGroup::new("Datasets", datasets).rank(6),
                PaletteGroup::new("Charts", charts).rank(7),
                PaletteGroup::new("Boards", boards).rank(8),
            ])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn top(&self, hand: &Hand) -> TopBar {
        let to = |label: &'static str, path: &'static str| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let named = |name: Option<&String>, else_: &'static str| {
            Crumb::new(name.map_or(SharedString::from(else_), |name| name.clone().into()))
        };
        let shown = self.shown();
        let trail = match (self.frame.page(), shown) {
            ("datasets", None) => vec![Crumb::new("Datasets")],
            ("datasets", _) => {
                let name = self.dataset().map(|one| &one.name);
                vec![to("Datasets", "datasets"), named(name, "Dataset")]
            }
            ("build", _) => vec![to("Datasets", "datasets"), Crumb::new("New chart")],
            ("charts", None) => vec![Crumb::new("Charts")],
            ("charts", Some(id)) => {
                let name = self.charts.get(id).map(|one| &one.name);
                vec![to("Charts", "charts"), named(name, "Chart")]
            }
            ("boards", None) => vec![Crumb::new("Boards")],
            ("boards", _) => {
                let name = self.board().map(|one| &one.name);
                vec![to("Boards", "boards"), named(name, "Board")]
            }
            ("shared", _) => vec![Crumb::new("Shared chart")],
            _ => Vec::new(),
        };
        TopBar::new("top").trail(trail)
    }

    fn draw_page(&self, hand: &Hand, window: &mut Window, cx: &mut App) -> ShellPage {
        let page = ShellPage::new();
        match &self.page {
            Page::Datasets(listing) => page.fill().children(pages::datasets::draw(self, listing, hand, cx)),
            Page::Dataset(desk) => match self.dataset() {
                Some(dataset) => page
                    .fill()
                    .children(pages::dataset::draw(self, dataset, desk, hand, window, cx)),
                None => page.child(PageState::failed(
                    "missing",
                    "There is no such dataset here. It may have been deleted.",
                )),
            },
            Page::Builder(builder) => page
                .fill()
                .children(pages::builder::draw(self, builder, hand, window, cx)),
            Page::Charts(listing) => page.fill().children(pages::charts::draw(self, listing, hand, cx)),
            Page::Boards => page.fill().children(pages::boards::draw(self, hand)),
            Page::Board(desk) => match self.board() {
                Some(board) => page.children(pages::board::draw(self, board, desk, hand)),
                None => page.child(PageState::failed(
                    "missing",
                    "There is no such board here. It may have been deleted.",
                )),
            },
            Page::Shared(opened) => page.children(pages::shared::draw(self, opened, hand, window, cx)),
            Page::Unmade | Page::Missing => page.child(PageState::empty(
                "missing",
                if self.frame.page() == "charts" {
                    "There is no such chart here. It may have been deleted."
                } else {
                    "Nothing is here. Pick a place in the rail."
                },
            )),
        }
    }

    /// Opens the chart a link carries, or the packed chart itself.
    pub fn open_link(&mut self, link: &str) {
        self.go(&format!("shared/{}", share::packed_in(link)));
    }
}

/// Says that something was done.
pub fn say(words: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    Toast::new(words).kind(ToastKind::Success).show(window, cx);
}

impl Render for Visualizer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.leaving, Some(Leaving::To(_))) && !self.unsaved(cx) {
            self.leave(window);
        }
        if matches!(self.page, Page::Unmade) {
            self.page = self.make_page(window, cx);
        }
        let hand = Hand::new(cx);
        let places = self.places(&hand);
        let commands = self.commands(&places, &hand, cx);
        let (home, account) = (hand.go("datasets"), hand.clone());
        let rail = Rail::new("rail", "Visualizer", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account).local());
        let page = self.draw_page(&hand, window, cx);
        let section = self.frame.settings.clone();
        let leaving = self.leaving.as_ref().map(|_| {
            let leave = hand.press(|app, window, _| app.leave(window));
            sokkel_gpui::ConfirmDialog::leaving("leaving", leave, cx)
                .on_close(hand.hear(|app, _: &sokkel_gpui::DialogClose, _, _| app.leaving = None))
        });
        gpui::div()
            .size_full()
            .child(
                Shell::new("visualizer")
                    .rail(rail)
                    .top(self.top(&hand))
                    .foot(saving_line(&self.frame))
                    .route(self.key().join("/"))
                    .commands(commands)
                    .child(page),
            )
            .children(dialogs::draw(self, &hand, cx))
            .children(section.map(|section| settings::draw(self, section, &hand, window, cx)))
            .children(leaving)
            .children(reset_question(&self.frame, &hand))
    }
}

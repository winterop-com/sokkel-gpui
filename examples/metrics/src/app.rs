//! The app's state and its frame: the dashboards in the rail, the page the address names, and what
//! the source last scraped at the foot.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, IntoElement, Render, Task, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    CountTone, Crumb, Moved, PageState, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup, RefreshBy, Shell,
    ShellPage, StatusColor, StatusItem, StatusLine, StatusLook, Toast, ToastKind, TopBar, Zone, desktop, icons, now,
    place_commands, zone,
};
use sokkel_gpui_charts::DashboardEdit;
use tidevann_shared::{Demo, Frame, account_menu, demo_commands, reset_question};

use crate::alerting::{AlertEvent, AlertRule, Alerting, seed_rules};
use crate::alerts::{self, Listing};
use crate::choice::Choice;
use crate::dialogs::Over;
use crate::editor::{self, Editor};
use crate::model::{Dashboard, Panel, PanelKind, Prefs, ReadsIn, seed_dashboards};
use crate::panel_data::{PanelData, panel_data};
use crate::place::{self, View};
use crate::query::{Range, clock_of};
use crate::source::Variables;
use crate::{board, dashboards, dialogs, settings};

pub type Hand = tidevann_shared::Hand<Metrics>;

/// What is kept for the next start; nothing of what is as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    boards: Option<Vec<Dashboard>>,
    rules: Option<Vec<AlertRule>>,
    fired: Option<Vec<AlertEvent>>,
}

/// What a panel was last read for.
#[derive(PartialEq)]
struct Asked {
    panel: Panel,
    vars: Variables,
    range: Range,
    at: f64,
    reads_in: ReadsIn,
}

pub struct Metrics {
    pub frame: Frame,
    pub prefs: Prefs,
    /// In the order the rail lists them.
    pub boards: Vec<Dashboard>,
    pub alerting: Alerting,
    /// What had fired as the demo started.
    seeded_events: Vec<AlertEvent>,
    /// The newest second the source has.
    pub scraped: f64,
    /// The second the panels are drawn up to.
    pub at: f64,
    pub view: View,
    pub paused: bool,
    pub refreshing: bool,
    refresh: Task<()>,
    /// The panel open in its window.
    pub viewing: Option<String>,
    /// The panel scrolled to, and how many have been, so that one is again.
    pub focus: Option<(String, usize)>,
    focused: usize,
    /// The panels of the dashboard shown while they are arranged.
    pub edit: DashboardEdit<Panel>,
    /// The panel being edited, on its page.
    pub editor: Option<Editor>,
    /// Where the person was going when the edits to a panel held them.
    leaving: Option<Leaving>,
    pub over: Option<Over>,
    pub listing: Listing,
    /// This computer's clock, which a range's times are always picked on.
    pub local: Zone,
    read: RefCell<HashMap<String, (Asked, Rc<PanelData>)>>,
}

enum Leaving {
    To(String),
    /// Out of the app: its window was asked to close.
    Window,
}

impl Demo for Metrics {
    const NAME: &'static str = "metrics";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        let looks = [
            ("firing", StatusColor::Critical),
            ("pending", StatusColor::Warning),
            ("normal", StatusColor::Good),
            ("paused", StatusColor::Neutral),
            ("resolved", StatusColor::Neutral),
            ("critical", StatusColor::Critical),
            ("warning", StatusColor::Warning),
        ];
        sokkel_gpui::set_statuses(cx, looks.map(|(id, color)| (id, StatusLook::new(id, color))));
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = cx.weak_entity();
        desktop::before_closing(window, cx, move |_, cx| {
            let asks = app.update(cx, |app, cx| {
                let asks = app.unsaved();
                if asks {
                    app.leaving = Some(Leaving::Window);
                    cx.notify();
                }
                asks
            });
            !asks.unwrap_or(false)
        });
        let scraped = second(cx);
        let alerting = Alerting::seeded(scraped);
        let mut app = Self {
            frame: Frame::new("dashboards", window, cx),
            prefs: Prefs::default(),
            boards: seed_dashboards(),
            seeded_events: alerting.events.clone(),
            alerting,
            scraped,
            at: scraped,
            view: View::default(),
            paused: false,
            refreshing: false,
            refresh: Task::ready(()),
            viewing: None,
            focus: None,
            focused: 0,
            edit: DashboardEdit::default(),
            editor: None,
            leaving: None,
            over: None,
            listing: Listing::default(),
            local: zone(cx),
            read: RefCell::default(),
        };
        app.read_rules();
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
        fn changed<T: Clone + PartialEq>(now: &[T], seed: &[T]) -> Option<Vec<T>> {
            (now != seed).then(|| now.to_vec())
        }
        Kept {
            prefs: self.prefs.clone(),
            boards: changed(&self.boards, &seed_dashboards()),
            rules: changed(&self.alerting.rules, &seed_rules()),
            fired: changed(&self.alerting.events, &self.seeded_events),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        if let Some(boards) = kept.boards {
            self.boards = boards;
        }
        let was = std::mem::take(&mut self.alerting);
        self.alerting = Alerting::of(kept.rules.unwrap_or(was.rules), kept.fired.unwrap_or(was.events));
        self.read_rules();
        self.go("");
    }

    /// A new second of the source, and what the rules make of it.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scraped = second(cx);
        if scraped != self.scraped {
            self.scraped = scraped;
            self.evaluate(window, cx);
            cx.notify();
        }
    }

    fn go(&mut self, path: &str) {
        let over = path == "settings" || path.starts_with("settings/");
        if !over && self.unsaved() {
            self.leaving = Some(Leaving::To(path.to_owned()));
        } else {
            self.open(path);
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
            "dashboards" => (prefs.range, prefs.refresh, prefs.reads_in) = (fresh.range, fresh.refresh, fresh.reads_in),
            "alerts" => (prefs.evaluate, prefs.notify, prefs.keep) = (fresh.evaluate, fresh.notify, fresh.keep),
            _ => {}
        }
    }
}

fn second(cx: &App) -> f64 {
    now(cx).div_euclid(1000) as f64
}

impl Metrics {
    /// Goes to an address, whatever the page held. A bare one is the first dashboard's; one
    /// dashboard's view stays as another is opened, and is left behind elsewhere.
    fn open(&mut self, address: &str) {
        let (path, query) = place::read(address, &self.local);
        let was = self.frame.path.clone();
        self.frame.go(&path);
        if self.frame.settings.is_some() {
            return;
        }
        if self.frame.path.is_empty() {
            self.frame.path = match self.boards.first() {
                Some(first) => vec!["d".into(), first.id.clone()],
                None => vec!["dashboards".into()],
            };
        }
        let query = query.unwrap_or_default();
        if self.frame.page() != "d" {
            self.view = View::default();
        } else if let Some(view) = query.view {
            self.view = view;
        }
        self.viewing = query.viewing;
        self.focus = query.focus.map(|panel| {
            self.focused += 1;
            (panel, self.focused)
        });
        if self.frame.path != was {
            self.edit = DashboardEdit::default();
            self.editor = None;
            self.over = None;
            self.refreshing = false;
            self.read.borrow_mut().clear();
        }
        self.at = self.scraped;
    }

    fn unsaved(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.unsaved(self))
    }

    pub fn leave(&mut self, window: &mut Window) {
        match self.leaving.take() {
            Some(Leaving::To(to)) => self.open(&to),
            Some(Leaving::Window) => window.remove_window(),
            None => {}
        }
    }

    pub fn stay(&mut self) {
        self.leaving = None;
    }

    /// The dashboard the address names.
    pub fn board(&self) -> Option<&Dashboard> {
        match self.frame.path.as_slice() {
            [page, id, ..] if page == "d" => self.boards.iter().find(|board| board.id == *id),
            _ => None,
        }
    }

    pub fn board_mut(&mut self) -> Option<&mut Dashboard> {
        let id = self.board()?.id.clone();
        self.boards.iter_mut().find(|board| board.id == id)
    }

    /// Whether the address names a panel's editor: the panel, or none for a new one.
    pub fn editing(&self) -> Option<Option<&str>> {
        self.board()?;
        match self.frame.path.as_slice() {
            [_, _, mode] if mode == "new" => Some(None),
            [_, _, mode, panel] if mode == "edit" => Some(Some(panel)),
            _ => None,
        }
    }

    pub fn next_board_id(&self) -> String {
        next("dashboard", |id| self.boards.iter().any(|board| board.id == id))
    }

    /// An id no panel has, on a dashboard or among those being arranged.
    pub fn next_panel_id(&self) -> String {
        let shown = self.board().map_or(&[][..], |board| self.edit.layout(&board.panels));
        next("panel", |id| {
            let mut all = self.boards.iter().flat_map(|board| &board.panels).chain(shown);
            all.any(|panel| panel.id == id)
        })
    }

    pub fn range(&self) -> Range {
        self.view.range.unwrap_or(Range::Last(self.prefs.range))
    }

    /// Seconds between refreshes; 0 is off.
    pub fn every(&self) -> u32 {
        self.view.refresh.unwrap_or(self.prefs.refresh)
    }

    /// The clock the times are read on.
    pub fn zone(&self) -> Zone {
        match self.prefs.reads_in {
            ReadsIn::Local => self.local.clone(),
            ReadsIn::Utc => Zone::utc(),
        }
    }

    pub fn look(&mut self, change: impl FnOnce(&mut View)) {
        change(&mut self.view);
        self.at = self.scraped;
    }

    /// Reads the source again: at once by the clock, and by hand after as long as a query takes.
    pub fn read_again(&mut self, by: RefreshBy, cx: &mut Context<Self>) {
        if by == RefreshBy::Interval {
            self.at = self.scraped;
            return;
        }
        self.refreshing = true;
        self.refresh = cx.spawn(async move |app, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            app.update(cx, |app, cx| {
                app.at = app.scraped;
                app.refreshing = false;
                cx.notify();
            })
            .ok();
        });
    }

    /// What a panel draws now, read again only once what it asks for changed.
    pub fn read(&self, panel: &Panel) -> Rc<PanelData> {
        let asked = Asked {
            panel: panel.clone(),
            vars: self.view.vars.clone(),
            range: self.range(),
            at: self.at,
            reads_in: self.prefs.reads_in,
        };
        let mut read = self.read.borrow_mut();
        if let Some((_, data)) = read.get(&panel.id).filter(|(was, _)| *was == asked) {
            return data.clone();
        }
        let data = panel_data(panel, &asked.vars, &asked.range, asked.at, &self.zone());
        let data = Rc::new(data);
        read.insert(panel.id.clone(), (asked, data.clone()));
        data
    }

    fn read_rules(&mut self) -> Vec<Toast> {
        let prefs = &self.prefs;
        self.alerting
            .evaluate(self.scraped, prefs.evaluate, prefs.notify, prefs.keep.seconds())
    }

    /// Reads every rule against the newest scrape, and says what fired or is over.
    pub fn evaluate(&mut self, window: &mut Window, cx: &mut App) {
        for said in self.read_rules() {
            said.show(window, cx);
        }
    }

    pub fn reorder(&mut self, moved: &Moved) {
        let Some(from) = self.boards.iter().position(|board| *board.id == *moved.id) else {
            return;
        };
        let board = self.boards.remove(from);
        self.boards.insert(moved.to.min(self.boards.len()), board);
    }

    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let to = |entry: RailEntry, path: String| {
            let go = hand.go(path);
            entry.on_go(move |_, window, cx| go(window, cx))
        };
        let page = self.frame.page();
        let shown = self.board().map(|board| board.id.as_str());
        let all = RailEntry::new("dashboards", "Dashboards")
            .icon(icons::LAYOUT_GRID)
            .active(page == "dashboards")
            .keywords(["list", "all"]);
        let firing = self.alerting.firing();
        let alerts = RailEntry::new("alerts", "Alerts")
            .icon(icons::BELL)
            .active(page == "alerts")
            .keywords(["rules", "fired", "firing"]);
        let alerts = if firing > 0 {
            alerts.count(firing).count_tone(CountTone::Critical)
        } else {
            alerts
        };
        let boards = self.boards.iter().map(|board| {
            let entry = RailEntry::new(board.id.clone(), board.title.clone())
                .icon(icons::LAYOUT_DASHBOARD)
                .active(shown == Some(board.id.as_str()));
            to(entry, format!("d/{}", board.id))
        });
        let settings = RailEntry::new("settings", "Settings").icon(icons::SETTINGS_2);
        [
            RailGroup::new("main", [to(all, "dashboards".into()), to(alerts, "alerts".into())]),
            RailGroup::new("boards", boards)
                .title("Dashboards")
                .on_move(hand.hear(|app, moved: &Moved, _, _| app.reorder(moved))),
            RailGroup::new("system", [to(settings, "settings".into())]).title("System"),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let panels = self.boards.iter().flat_map(|board| {
            board.panels.iter().map(|panel| {
                let way = if panel.kind == PanelKind::Stat { "focus" } else { "view" };
                let go = hand.go(format!("d/{}?{way}={}", board.id, panel.id));
                PaletteCommand::new(format!("panel-{}-{}", board.id, panel.id), panel.title.clone(), go)
                    .hint(board.title.clone())
                    .icon(panel.kind.icon())
                    .keywords([panel.kind.word(), panel.metric.word()])
            })
        });
        let create = hand.act(|app, window, cx| app.ask_details(false, window, cx));
        let mut actions = vec![PaletteCommand::new("dashboard-new", "New dashboard", create).icon(icons::PLUS)];
        if let Some(board) = self.board() {
            let add = PaletteCommand::new("panel-add", "Add panel", hand.go(format!("d/{}/new", board.id)));
            let share = hand.act(|app, window, cx| app.share(window, cx));
            actions.push(add.hint(board.title.clone()).icon(icons::PLUS));
            actions.push(PaletteCommand::new("share", "Share this view", share).icon(icons::SHARE_2));
        }
        let refresh = hand.act(|app, _, cx| app.read_again(RefreshBy::Press, cx));
        actions.push(PaletteCommand::new("refresh", "Refresh now", refresh).icon(icons::REFRESH_CW));
        if self.every() > 0 {
            let (words, icon) = if self.paused {
                ("Resume auto refresh", icons::PLAY)
            } else {
                ("Pause auto refresh", icons::PAUSE)
            };
            let pause = hand.act(|app, _, _| app.paused = !app.paused);
            actions.push(PaletteCommand::new("pause", words, pause).icon(icon));
        }
        let rule = hand.act(|app, window, cx| app.ask_rule(None, window, cx));
        actions.push(PaletteCommand::new("rule-new", "New alert rule", rule).icon(icons::BELL_PLUS));
        place_commands(places, cx)
            .into_iter()
            .chain([PaletteGroup::new("Panels", panels).rank(5)])
            .chain([PaletteGroup::new("Actions", actions).rank(10)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// The newest scrape, ticking every second, and how many alerts fire.
    fn foot(&self) -> StatusLine {
        let mode = match self.every() {
            0 => "refresh off".to_owned(),
            _ if self.paused => "refresh paused".to_owned(),
            every => format!("refresh every {every}s"),
        };
        let utc = match self.prefs.reads_in {
            ReadsIn::Local => "",
            ReadsIn::Utc => " UTC",
        };
        let scraped = clock_of(self.scraped, &self.zone());
        StatusLine::new()
            .note(format!("Scraped {scraped}{utc}, {mode}"))
            .item(StatusItem::new(self.alerting.firing().to_string()).label("firing"))
    }

    fn top(&self, hand: &Hand) -> TopBar {
        let to = |crumb: Crumb, path: String| {
            let go = hand.go(path);
            crumb.on_click(move |_, window, cx| go(window, cx))
        };
        let home = to(Crumb::new("Metrics"), "dashboards".into());
        let here = match (self.frame.page(), self.board()) {
            ("alerts", _) => vec![Crumb::new("Alerts")],
            ("dashboards", _) => vec![Crumb::new("Dashboards")],
            (_, Some(board)) if self.editing().is_some() => vec![
                to(Crumb::new(board.title.clone()), format!("d/{}", board.id)),
                Crumb::new("Edit panel"),
            ],
            (_, Some(board)) => vec![Crumb::new(board.title.clone())],
            _ => Vec::new(),
        };
        TopBar::new("top").trail([home].into_iter().chain(here))
    }

    fn page(&self, hand: &Hand, window: &mut Window, cx: &mut App) -> ShellPage {
        let page = ShellPage::new();
        match (self.frame.page(), self.board()) {
            ("alerts", _) => page.fill().children(alerts::draw(self, hand, window, cx)),
            ("dashboards", _) => page.fill().children(dashboards::draw(self, hand)),
            (_, Some(board)) if self.editing().is_some() => {
                page.fill().children(editor::draw(self, board, hand, window, cx))
            }
            (_, Some(board)) => page.children(board::draw(self, board, hand, cx)),
            _ => page.child(PageState::empty(
                "missing",
                "Nothing is here. Pick a dashboard in the rail.",
            )),
        }
    }
}

/// The first id of its kind that is free.
fn next(kind: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut ids = (1..).map(|n| format!("{kind}-{n}"));
    ids.find(|id| !taken(id)).unwrap_or_default()
}

/// Says that something was done.
pub fn say(words: impl Into<gpui::SharedString>, window: &mut Window, cx: &mut App) {
    Toast::new(words).kind(ToastKind::Success).show(window, cx);
}

impl Render for Metrics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.open_editor(window, cx);
        self.write_link(window, cx);
        let hand = Hand::new(cx);
        let places = self.places(&hand);
        let commands = self.commands(&places, &hand, cx);
        let (home, account) = (hand.go("dashboards"), hand.clone());
        let rail = Rail::new("rail", "Metrics", places)
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account).local());
        let page = self.page(&hand, window, cx);
        let section = self.frame.settings.clone();
        gpui::div()
            .size_full()
            .child(
                Shell::new("metrics")
                    .rail(rail)
                    .top(self.top(&hand))
                    .foot(self.foot())
                    .route(self.frame.path.join("/"))
                    .commands(commands)
                    .child(page),
            )
            .children(dialogs::draw(self, &hand, window, cx))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(self.leaving.as_ref().map(|_| editor::leaving(&hand, cx)))
            .children(reset_question(&self.frame, &hand))
    }
}

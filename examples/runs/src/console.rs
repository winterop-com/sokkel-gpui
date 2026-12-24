//! The console's state and its frame: the rail of its pages, the trail, the page the address names,
//! a run beside it, and the status line.

use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, Context, Entity, Pixels, Render, SharedString, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    Button, ControlSize, Crumb, Empty, InputState, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup, Shell,
    ShellCommands, ShellPage, StatusColor, StatusItem, StatusLine, StatusLook, StatusTone, TopBar, icons,
    place_commands,
};
use sokkel_gpui_charts::DashboardEdit;
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands};

use crate::backend::Backend;
use crate::model::{Person, Prefs, Run, Status, clock, day_of};
use crate::pages::{self, new_job::NewJobForm};
use crate::schedule::next_fire;
use crate::timeline::{RunAt, is_live, run_at};

/// A run with where it stands now.
#[derive(Clone, Debug)]
pub struct LiveRun {
    pub run: Rc<Run>,
    pub at: Rc<RunAt>,
}

impl LiveRun {
    pub fn live(&self) -> bool {
        is_live(self.at.state)
    }
}

/// Past every moment a run plans, so a settled run is read as it ended.
const LATER: i64 = 9_007_199_254_740_991;

/// What a part's handler reaches the console with.
pub type Hand = tidevann_shared::Hand<Console>;

/// What is kept for the next start, beside the look and the rail.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Kept {
    prefs: Prefs,
    user: Option<String>,
    brand_width: Option<f32>,
}

pub struct Console {
    pub backend: Backend,
    /// Every run as it stands now, newest first.
    pub runs: Rc<Vec<LiveRun>>,
    pub frame: Frame,
    /// The run the panel holds, whether the panel shows, and its tab.
    pub held: Option<String>,
    pub panel_shown: bool,
    pub panel_tab: SharedString,
    /// The runs and the job asked about, while the question stands.
    pub cancelling: Vec<String>,
    pub deleting: Option<String>,
    pub overview: DashboardEdit,
    pub every: Duration,
    pub updated: i64,
    pub list: pages::runs::Listing,
    pub jobs: pages::jobs::Listing,
    pub schedules: pages::schedules::Ahead,
    pub new_job: Option<NewJobForm>,
    /// The step chosen in the graph of a run's or a job's page.
    pub step: Option<String>,
    pub log_search: Entity<InputState>,
    pub door: pages::sign_in::Door,
    /// What the door keeps for the next visit: the username, and how wide the brand was dragged.
    pub kept_user: Option<SharedString>,
    pub brand_width: Option<Pixels>,
    now: i64,
}

impl Console {
    /// The console at a moment, its clock held there.
    pub fn at(now: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut backend = Backend::seeded(now);
        backend.start_engine(now);
        let mut console = Self {
            backend,
            runs: Rc::default(),
            frame: Frame::new("general", window, cx),
            held: None,
            panel_shown: true,
            panel_tab: "details".into(),
            cancelling: Vec::new(),
            deleting: None,
            overview: DashboardEdit::default(),
            every: Duration::ZERO,
            updated: now,
            list: pages::runs::Listing::new(Frame::input(window, cx)),
            jobs: pages::jobs::Listing::new(Frame::input(window, cx)),
            schedules: Default::default(),
            new_job: None,
            step: None,
            log_search: Frame::input(window, cx),
            door: pages::sign_in::Door::new(None, window, cx),
            kept_user: None,
            brand_width: None,
            now,
        };
        console.stand();
        console
    }

    pub fn now(&self) -> i64 {
        self.now
    }

    pub fn prefs(&self) -> Prefs {
        self.backend.prefs.first().cloned().unwrap_or_default()
    }

    pub fn set_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        if let Some(mine) = self.backend.prefs.first_mut() {
            change(mine);
        }
    }

    /// Who is signed in.
    pub fn me(&self) -> Person {
        self.prefs().user.unwrap_or(Person::Ada)
    }

    pub fn run(&self, id: &str) -> Option<&LiveRun> {
        self.runs.iter().find(|one| one.run.id == id)
    }

    /// Moves the clock and the engine on to `now`, saying what the person wants to hear of.
    fn move_on(&mut self, now: i64, window: &mut Window, cx: &mut App) {
        self.now = now;
        for settled in self.backend.tick(now) {
            self.tell(&settled.run, window, cx);
        }
        self.stand();
    }

    /// Reads every run anew as it stands now; call it after a change to the backend's runs.
    pub(crate) fn stand(&mut self) {
        let runs = self.backend.runs.iter().map(|run| {
            let live = matches!(run.state, Status::Running | Status::Queued);
            LiveRun {
                at: Rc::new(run_at(run, if live { self.now } else { LATER })),
                run: Rc::new(run.clone()),
            }
        });
        self.runs = Rc::new(runs.collect());
    }

    fn page(&self) -> &str {
        match self.frame.page() {
            "" => "overview",
            page => page,
        }
    }

    fn places(&self, hand: &Hand) -> Vec<RailGroup> {
        let live = self.runs.iter().filter(|run| run.live()).count();
        let entry = |id: &'static str, label: &'static str, icon| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .active(self.page() == id)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let runs = entry("runs", "Runs", icons::PLAY);
        let runs = if live > 0 { runs.count(live) } else { runs };
        vec![
            RailGroup::new("home", [entry("overview", "Overview", icons::LAYOUT_DASHBOARD)]),
            RailGroup::new(
                "operate",
                [runs, entry("schedules", "Schedules", icons::CALENDAR_CLOCK)],
            )
            .title("Operate"),
            RailGroup::new("build", [entry("jobs", "Jobs", icons::WORKFLOW)]).title("Build"),
            RailGroup::new("system", [entry("settings", "Settings", icons::SETTINGS)]).title("System"),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let jobs = self.backend.jobs.iter().map(|job| {
            PaletteCommand::new(
                format!("job-{}", job.id),
                job.name.clone(),
                hand.go(format!("jobs/{}", job.id)),
            )
            .code(job.id.clone())
            .icon(icons::LIST_CHECKS)
            .hint(job.project.word())
        });
        let starts = self.backend.jobs.iter().map(|job| {
            let id = job.id.clone();
            let start = hand.act(move |console, window, cx| console.run_now(&id, window, cx));
            PaletteCommand::new(format!("run-{}", job.id), format!("Run {} now", job.id), start)
                .icon(icons::PLAY)
                .keywords(["start".to_owned(), "run now".to_owned(), job.name.clone()])
        });
        let mut groups: Vec<PaletteGroup> = place_commands(places, cx).into_iter().collect();
        groups.push(PaletteGroup::new("Jobs", jobs).rank(5));
        groups.push(PaletteGroup::new("Run a job", starts).rank(6));
        groups.extend(demo_commands(hand, cx));
        let out = PaletteCommand::new("sign-out", "Sign out", hand.act(|console, _, _| console.sign_out()));
        groups.push(PaletteGroup::new("Account", [out.icon(icons::LOG_OUT)]).rank(40));
        groups
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let label = match self.page() {
            "overview" => "Overview",
            "runs" => "Runs",
            "schedules" => "Schedules",
            "jobs" => "Jobs",
            _ => "Not found",
        };
        let home = hand.go("");
        let mut trail = vec![Crumb::new("Tidevann").on_click(move |_, window, cx| home(window, cx))];
        match (self.page(), self.frame.path.get(1)) {
            (page @ ("runs" | "jobs"), Some(id)) => {
                let up = hand.go(page);
                trail.push(Crumb::new(label).on_click(move |_, window, cx| up(window, cx)));
                let job = self.backend.job(id).filter(|_| page == "jobs");
                trail.push(Crumb::new(job.map_or(id.clone(), |job| job.name.clone())));
            }
            _ => trail.push(Crumb::new(label)),
        }
        trail
    }

    fn status_line(&self, scheduler: bool) -> StatusLine {
        let next = self
            .backend
            .jobs
            .iter()
            .filter(|job| !job.paused)
            .filter_map(|job| Some((next_fire(job.schedule.as_ref()?, self.now)?, &job.id)))
            .min_by_key(|(at, _)| *at);
        let note = match next {
            _ if !scheduler => "The scheduler is off".to_owned(),
            Some((at, id)) => format!("Next: {id} at {} UTC", clock(at, false)),
            None => "No schedule is on".to_owned(),
        };
        let today = day_of(self.now);
        let count = |keep: &dyn Fn(&LiveRun) -> bool| self.runs.iter().filter(|run| keep(run)).count();
        let going = count(&|run| run.live());
        let failed = count(&|run| run.at.state == Status::Failed && day_of(run.run.created) == today);
        let line = StatusLine::new()
            .note(note)
            .item(StatusItem::new(going.to_string()).label("going"))
            .item(StatusItem::new(failed.to_string()).label("failed today"));
        let line = if scheduler { line } else { line.tone(StatusTone::Warn) };
        if self.runs.iter().any(|run| run.at.state == Status::Running) {
            line.live()
        } else {
            line
        }
    }

    fn content(&self, hand: &Hand, cx: &App) -> AnyElement {
        let page = ShellPage::new();
        let page = match (self.page(), self.frame.path.get(1)) {
            ("overview", _) => page.children(pages::overview::draw(self, hand)),
            ("runs", None) => page.fill().children(pages::runs::draw(self, hand, cx)),
            ("runs", Some(id)) => page
                .children(pages::run::draw(self, id, hand, cx))
                .child(ShellCommands(pages::run::commands(self, id, hand))),
            ("jobs", None) => page.fill().children(pages::jobs::draw(self, hand, cx)),
            ("jobs", Some(id)) => page
                .children(pages::job::draw(self, id, hand, cx))
                .child(ShellCommands(pages::job::commands(self, id, hand))),
            ("schedules", _) => page.fill().children(pages::schedules::draw(self, hand)),
            _ => {
                let home = hand.go("");
                let back = Button::new("home", "Go to the overview")
                    .size(ControlSize::Sm)
                    .outline()
                    .on_click(move |_, window, cx| home(window, cx));
                page.child(
                    Empty::new("missing", "Nothing at this address")
                        .description(format!("The console has no page at #/{}.", self.frame.path.join("/")))
                        .action(back),
                )
            }
        };
        page.into_any_element()
    }
}

impl Demo for Console {
    const NAME: &'static str = "runs";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    /// A job's paused schedule is named over the library's own states, and times are told in UTC.
    fn init(cx: &mut App) {
        sokkel_gpui::set_zone(sokkel_gpui::Zone::utc(), cx);
        sokkel_gpui::set_statuses(cx, [("paused", StatusLook::new("paused", StatusColor::Warning))]);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::at(sokkel_gpui::now(cx), window, cx)
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs(),
            user: self.kept_user.as_ref().map(ToString::to_string),
            brand_width: self.brand_width.map(f32::from),
        }
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        self.set_prefs(|prefs| *prefs = kept.prefs);
        self.kept_user = kept.user.map(Into::into);
        self.brand_width = kept.brand_width.map(px);
        self.door = pages::sign_in::Door::new(self.kept_user.clone(), window, cx);
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.move_on(sokkel_gpui::now(cx), window, cx);
        cx.notify();
    }

    fn go(&mut self, path: &str) {
        self.frame.go(path);
        if self.frame.settings.is_some() {
            return;
        }
        self.step = None;
        // a run shown on its own page is not shown beside it as well
        if self.frame.page() == "runs" && self.frame.path.get(1) == self.held.as_ref() {
            self.held = None;
        }
    }

    /// Everything as the demo started, on the overview; the clock and what the door keeps stay.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::at(self.now, window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.rail_collapsed = was.frame.rail_collapsed;
        self.kept_user = was.kept_user;
        self.brand_width = was.brand_width;
        self.door = was.door;
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        pages::settings::reset(self, section);
    }
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let prefs = self.prefs();
        if prefs.user.is_none() {
            return pages::sign_in::draw(self, &hand);
        }
        let places = self.places(&hand);
        let commands = self.commands(&places, &hand, cx);
        let content = self.content(&hand, cx);

        let me = self.me().word();
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Tidevann", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|console, to: &bool, _, _| console.frame.rail_collapsed = *to))
            .foot(move |room, _, _| {
                account_menu(room, me, &account)
                    .on_shortcuts(account.act(|console, _, _| console.frame.shortcuts = true))
                    .on_sign_out(account.act(|console, _, _| console.sign_out()))
            });
        let mut shell = Shell::new("console")
            .rail(rail)
            .top(TopBar::new("top").trail(self.trail(&hand)))
            .foot(self.status_line(prefs.scheduler))
            .route(self.frame.path.join("/"))
            .shortcuts_open(self.frame.shortcuts)
            .on_shortcuts_open_change(hand.hear(|console, open: &bool, _, _| console.frame.shortcuts = *open))
            .commands(commands)
            .child(content);
        if let Some(run) = self.held.as_ref().and_then(|id| self.run(id)) {
            shell = shell
                .panel(pages::run_panel::draw(self, run, &hand, cx))
                .panel_open(self.panel_shown)
                .on_panel_open_change(hand.hear(|console, open: &bool, _, _| console.panel_shown = *open));
        }
        gpui::div()
            .size_full()
            .child(shell)
            .children(
                self.frame
                    .settings
                    .clone()
                    .map(|section| pages::settings::draw(self, section, &hand, cx)),
            )
            .children(
                self.new_job
                    .as_ref()
                    .map(|form| pages::new_job::draw(self, form, &hand, cx)),
            )
            .children(self.questions(&hand))
            .into_any_element()
    }
}

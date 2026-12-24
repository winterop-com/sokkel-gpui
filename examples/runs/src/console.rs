//! The console's state and its frame: the rail of its pages, the trail, the page the address names,
//! a run beside it, and the status line.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, Pixels, Render, SharedString, WeakEntity, Window, prelude::*, px,
};
use sokkel_gpui::{
    AccountMenu, Button, ControlSize, Crumb, Empty, InputEvent, InputState, PaletteCommand, PaletteGroup, Rail,
    RailEntry, RailGroup, Shell, ShellCommands, ShellPage, StatusItem, StatusLine, StatusTone, TopBar,
    appearance_commands, icons, now_ms, place_commands,
};
use sokkel_gpui_charts::DashboardEdit;

use crate::MARK;
use crate::backend::{Backend, TICK};
use crate::model::{Person, Prefs, Run, Status, clock, day_of};
use crate::pages::{self, new_job::NewJobForm};
use crate::schedule::next_fire;
use crate::store::Kept;
use crate::timeline::{RunAt, is_live, run_at};

/// The themes the console offers, as the web's carries the styles of.
pub const THEMES: [&str; 4] = ["tidevann", "paper", "contrast", "ocean"];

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
#[derive(Clone)]
pub struct Hand(WeakEntity<Console>);

impl Hand {
    pub fn act(
        &self,
        act: impl Fn(&mut Console, &mut Window, &mut Context<Console>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let (console, act) = (self.0.clone(), Rc::new(act));
        move |window, cx| {
            let changed = console.update(cx, |console, cx| {
                act(console, window, cx);
                cx.notify();
            });
            changed.ok();
        }
    }

    pub fn press(
        &self,
        act: impl Fn(&mut Console, &mut Window, &mut Context<Console>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let act = self.act(act);
        move |_, window, cx| act(window, cx)
    }

    /// Goes to an address of the console.
    pub fn go(&self, path: impl Into<String>) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let path = path.into();
        self.act(move |console, _, _| console.go(&path))
    }

    /// Hears a value a part gives.
    pub fn hear<T: ToOwned + ?Sized>(
        &self,
        hear: impl Fn(&mut Console, &T, &mut Window, &mut Context<Console>) + 'static,
    ) -> impl Fn(&T, &mut Window, &mut App) + 'static
    where
        T::Owned: 'static,
    {
        let console = self.0.clone();
        move |value, window, cx| {
            let changed = console.update(cx, |console, cx| {
                hear(console, value, window, cx);
                cx.notify();
            });
            changed.ok();
        }
    }
}

pub struct Console {
    pub backend: Backend,
    /// Every run as it stands now, newest first.
    pub runs: Rc<Vec<LiveRun>>,
    /// The address, split at its slashes.
    pub path: Vec<String>,
    /// The settings' section, while they are open over the page.
    pub settings: Option<SharedString>,
    pub settings_search: Entity<InputState>,
    /// The run the panel holds, whether the panel shows, and its tab.
    pub held: Option<String>,
    pub panel_shown: bool,
    pub panel_tab: SharedString,
    /// The runs and the job asked about, while the question stands.
    pub cancelling: Vec<String>,
    pub deleting: Option<String>,
    pub resetting: bool,
    pub keys: bool,
    pub rail_collapsed: bool,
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
    /// The console on the wall clock, its settings as they were left.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut console = Self::at(now_ms(), window, cx);
        let mut kept = Kept::load();
        if let Some(kept) = kept.clone() {
            console.restore(kept, window, cx);
        }
        cx.spawn_in(window, async move |console, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(TICK as u64)).await;
                let told = console.update_in(cx, |console, window, cx| {
                    console.tick(now_ms(), window, cx);
                    let stands = console.kept(cx);
                    if kept.as_ref() != Some(&stands) {
                        stands.save();
                        kept = Some(stands);
                    }
                    cx.notify();
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
        console
    }

    /// The console at a moment, its clock held there.
    pub fn at(now: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut backend = Backend::seeded(now);
        backend.start_engine(now);
        let mut console = Self {
            backend,
            runs: Rc::default(),
            path: Vec::new(),
            settings: None,
            settings_search: input(window, cx),
            held: None,
            panel_shown: true,
            panel_tab: "details".into(),
            cancelling: Vec::new(),
            deleting: None,
            resetting: false,
            keys: false,
            rail_collapsed: false,
            overview: DashboardEdit::default(),
            every: Duration::ZERO,
            updated: now,
            list: pages::runs::Listing::new(input(window, cx)),
            jobs: pages::jobs::Listing::new(input(window, cx)),
            schedules: Default::default(),
            new_job: None,
            step: None,
            log_search: input(window, cx),
            door: pages::sign_in::Door::new(None, window, cx),
            kept_user: None,
            brand_width: None,
            now,
        };
        console.stand();
        console
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        self.set_prefs(|prefs| *prefs = kept.prefs);
        self.rail_collapsed = kept.rail_collapsed;
        self.kept_user = kept.user.map(Into::into);
        self.brand_width = kept.brand_width.map(px);
        self.door = pages::sign_in::Door::new(self.kept_user.clone(), window, cx);
        sokkel_gpui::set_appearance(kept.look, cx);
    }

    /// What is kept for the next start.
    fn kept(&self, cx: &App) -> Kept {
        Kept {
            prefs: self.prefs(),
            look: sokkel_gpui::appearance(cx).clone(),
            rail_collapsed: self.rail_collapsed,
            user: self.kept_user.as_ref().map(ToString::to_string),
            brand_width: self.brand_width.map(f32::from),
        }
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
    pub fn tick(&mut self, now: i64, window: &mut Window, cx: &mut App) {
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

    /// Goes to an address such as `jobs/nightly-export`; `settings` opens over the page shown.
    pub fn go(&mut self, path: &str) {
        let mut parts = path.split('/').filter(|part| !part.is_empty()).map(str::to_owned);
        let first = parts.next();
        if first.as_deref() == Some("settings") {
            self.settings = Some(parts.next().unwrap_or_else(|| "general".to_owned()).into());
            return;
        }
        self.path = first.into_iter().chain(parts).collect();
        self.settings = None;
        self.step = None;
        // a run shown on its own page is not shown beside it as well
        if self.path.first().is_some_and(|page| page == "runs") && self.path.get(1) == self.held.as_ref() {
            self.held = None;
        }
    }

    /// Everything as the demo started; the look and the clock stay.
    pub fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::at(self.now, window, cx);
        let was = std::mem::replace(self, fresh);
        self.rail_collapsed = was.rail_collapsed;
        self.kept_user = was.kept_user;
        self.brand_width = was.brand_width;
        self.door = was.door;
    }

    fn page(&self) -> &str {
        self.path.first().map_or("overview", String::as_str)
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
        groups.extend(appearance_commands(&THEMES, cx).into_iter().map(|group| group.rank(20)));
        let reset = hand.act(|console, _, _| console.resetting = true);
        let reset = PaletteCommand::new("demo-reset", "Reset demo data", reset).icon(icons::ROTATE_CCW);
        groups.push(PaletteGroup::new("Demo", [reset]).rank(30));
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
        match (self.page(), self.path.get(1)) {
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
        let page = match (self.page(), self.path.get(1)) {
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
                        .description(format!("The console has no page at #/{}.", self.path.join("/")))
                        .action(back),
                )
            }
        };
        page.into_any_element()
    }
}

/// An input the console hears, so it draws again as its words change.
fn input(window: &mut Window, cx: &mut Context<Console>) -> Entity<InputState> {
    let input = cx.new(|cx| InputState::new(window, cx));
    cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    input
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand(cx.weak_entity());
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
            .collapsed(self.rail_collapsed)
            .on_collapsed_change(hand.hear(|console, to: &bool, _, _| console.rail_collapsed = *to))
            .foot(move |room, _, _| {
                AccountMenu::new("account", room, me)
                    .location("tidevann.example.org")
                    .on_settings(account.go("settings"))
                    .on_appearance(account.go("settings/appearance"))
                    .on_shortcuts(account.act(|console, _, _| console.keys = true))
                    .on_sign_out(account.act(|console, _, _| console.sign_out()))
            });
        let mut shell = Shell::new("console")
            .rail(rail)
            .top(TopBar::new("top").trail(self.trail(&hand)))
            .foot(self.status_line(prefs.scheduler))
            .route(self.path.join("/"))
            .shortcuts_open(self.keys)
            .on_shortcuts_open_change(hand.hear(|console, open: &bool, _, _| console.keys = *open))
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
                self.settings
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

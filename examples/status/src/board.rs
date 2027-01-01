//! The board's state and its frame: the rail of its places, the palette, the status line, a banner
//! while something is wrong, and the page the address names.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Render, SharedString, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{
    Banner, BannerTone, Button, ControlSize, CountTone, Crumb, NotFound, PaletteCommand, PaletteGroup, Rail, RailEntry,
    RailGroup, Shell, ShellPage, StatusColor, StatusItem, StatusLine, StatusLook, StatusTone, TopBar, UptimeDay, icons,
    now, place_commands, today, tokens, zone,
};
use sokkel_gpui_charts::DashboardEdit;
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame, account_menu, demo_commands, reset_question};

use crate::data::{
    Deploy, HOUR, Handover, Incident, Maintenance, OnCall, SERVICE_IDS, SERVICES, SITES, Service, Shift, State,
    Subscriber, monday_of, seed_deploys, seed_handovers, seed_incidents, seed_maintenance, seed_on_call, seed_shifts,
    seed_subscribers, service_at,
};
use crate::dialogs::{self, Asked};
use crate::history::uptime_days;
use crate::live::{Health, Live, worst_of};
use crate::pages::{self, incidents::Listing, public::Subscribing, regions::Map};
use crate::prefs::{Arranged, Prefs};
use crate::settings;
use crate::words::Clock;

pub type Hand = tidevann_shared::Hand<Board>;

/// Who is signed in to the board.
pub const ME: &str = "ada";

/// What is kept for the next start; no rows while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    arranged: Arranged,
    incidents: Option<Vec<Incident>>,
    maintenance: Option<Vec<Maintenance>>,
    deploys: Option<Vec<Deploy>>,
    on_call: Option<Vec<OnCall>>,
    shifts: Option<Vec<Shift>>,
    handovers: Option<Vec<Handover>>,
    subscribers: Option<Vec<Subscriber>>,
}

pub struct Board {
    pub frame: Frame,
    pub prefs: Prefs,
    pub arranged: Arranged,
    pub incidents: Collection<Incident>,
    pub maintenance: Collection<Maintenance>,
    pub deploys: Collection<Deploy>,
    pub on_call: Collection<OnCall>,
    pub shifts: Collection<Shift>,
    pub handovers: Collection<Handover>,
    pub subscribers: Collection<Subscriber>,
    pub live: Live,
    /// Each service's last ninety days, in the order of [`SERVICES`].
    pub uptime: Vec<Rc<[UptimeDay]>>,
    /// The incidents as they last stood, to tell what changed.
    pub(crate) seen: HashMap<String, State>,
    /// What an incident was opened for already, so one that is resolved does not open again.
    pub(crate) opened_for: Vec<String>,
    pub overview: DashboardEdit,
    pub sites: Map,
    pub regions: Map,
    pub listing: Listing,
    pub post: pages::incident::Post,
    pub subscribing: Subscribing,
    pub settings: settings::Fields,
    pub(crate) asked: Option<Asked>,
}

impl Demo for Board {
    const NAME: &'static str = "status";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    /// Every state the board says: a service's health, an incident's state and its severity, and
    /// where a window and a shift stand.
    fn init(cx: &mut App) {
        let looks = [
            ("operational", "operational", StatusColor::Good),
            ("degraded", "degraded", StatusColor::Warning),
            ("outage", "outage", StatusColor::Critical),
            ("maintenance", "maintenance", StatusColor::Info),
            ("investigating", "investigating", StatusColor::Critical),
            ("identified", "identified", StatusColor::Warning),
            ("monitoring", "monitoring", StatusColor::Info),
            ("resolved", "resolved", StatusColor::Good),
            ("minor", "minor", StatusColor::Warning),
            ("major", "major", StatusColor::Critical),
            ("critical", "critical", StatusColor::Critical),
            ("scheduled", "scheduled", StatusColor::Info),
            ("in_progress", "in progress", StatusColor::Running),
            ("completed", "completed", StatusColor::Succeeded),
            ("cancelled", "cancelled", StatusColor::Cancelled),
            ("on_call", "on call", StatusColor::Good),
        ];
        sokkel_gpui::set_statuses(cx, looks.map(|(id, label, color)| (id, StatusLook::new(label, color))));
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (now, today, zone) = (now(cx), today(cx), zone(cx));
        let monday = at_clock(monday_of(today), 9 * HOUR / 60_000, &zone);
        let prefs = Prefs::default();
        let mut board = Self {
            frame: Frame::new("board", window, cx),
            live: Live::new(now, prefs.interval),
            arranged: Arranged::default(),
            incidents: Collection::new("incidents", seed_incidents(now)),
            maintenance: Collection::new("maintenance", seed_maintenance(today, &zone)),
            deploys: Collection::new("deploys", seed_deploys(now)),
            on_call: Collection::new("on-call", seed_on_call(monday)),
            shifts: Collection::new("shifts", seed_shifts(today)),
            handovers: Collection::new("handovers", seed_handovers(monday)),
            subscribers: Collection::new("subscribers", seed_subscribers(now)),
            uptime: Vec::new(),
            seen: HashMap::new(),
            opened_for: Vec::new(),
            overview: DashboardEdit::default(),
            sites: Map::new(cx),
            regions: Map::new(cx),
            listing: Listing::new(window, cx),
            post: pages::incident::Post::new(window, cx),
            subscribing: Subscribing::new(window, cx),
            settings: settings::Fields::new(window, cx),
            asked: None,
            prefs,
        };
        board.look_again(cx);
        board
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
            arranged: self.arranged.clone(),
            incidents: self.incidents.kept(),
            maintenance: self.maintenance.kept(),
            deploys: self.deploys.kept(),
            on_call: self.on_call.kept(),
            shifts: self.shifts.kept(),
            handovers: self.handovers.kept(),
            subscribers: self.subscribers.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.set_prefs(|prefs| *prefs = kept.prefs);
        self.arranged = kept.arranged;
        self.incidents.restore(kept.incidents);
        self.maintenance.restore(kept.maintenance);
        self.deploys.restore(kept.deploys);
        self.on_call.restore(kept.on_call);
        self.shifts.restore(kept.shifts);
        self.handovers.restore(kept.handovers);
        self.subscribers.restore(kept.subscribers);
        self.look_again(cx);
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        // the ticks are a second apart, and a little more
        if self.prefs.live && now - self.live.at >= self.prefs.interval - 500 {
            self.read(now, window, cx);
            cx.notify();
        }
    }

    /// The rows go back to how the demo started; the settings and the arrangement stay.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::start(window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.path = was.frame.path;
        self.frame.settings = was.frame.settings;
        self.frame.rail_collapsed = was.frame.rail_collapsed;
        self.prefs = was.prefs;
        self.arranged = was.arranged;
        self.settings = was.settings;
        self.settings.resetting = false;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        settings::reset(self, section);
        cx.notify();
    }
}

impl Board {
    pub fn set_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
    }

    /// Works out what hangs on the rows, as they were put here rather than changed.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        self.reckon(cx);
        let stand = self.incidents.rows().iter();
        self.seen = stand.map(|row| (row.id.clone(), row.state)).collect();
    }

    pub(crate) fn reckon(&mut self, cx: &App) {
        let (now, zone) = (now(cx), zone(cx));
        let days = |service: &Service| {
            let (incidents, windows) = (self.incidents.rows(), self.maintenance.rows());
            uptime_days(service.id, incidents, windows, now, 90, &zone).into()
        };
        self.uptime = SERVICES.iter().map(days).collect();
    }

    pub fn clock(&self, cx: &App) -> Clock {
        Clock {
            zone: zone(cx),
            twelve: self.prefs.twelve_hour,
        }
    }

    pub fn open(&self) -> impl Iterator<Item = &Incident> {
        self.incidents.rows().iter().filter(|row| row.open())
    }

    pub fn incident(&self, id: &str) -> Option<&Incident> {
        self.incidents.get(id)
    }

    /// Who is on call now.
    pub fn on_call_now(&self) -> &str {
        self.on_call.rows().first().map_or(ME, |now| &now.person)
    }

    /// Every service in the person's order: those they placed first, any other after in the
    /// board's own order.
    pub fn services(&self) -> Vec<&'static Service> {
        let placed = self.arranged.services.iter().flatten().map(AsRef::as_ref);
        let mut order: Vec<usize> = Vec::new();
        for at in placed.chain(SERVICE_IDS).filter_map(service_at) {
            if !order.contains(&at) {
                order.push(at);
            }
        }
        order.into_iter().map(|at| &SERVICES[at]).collect()
    }

    pub fn update_incident(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Incident),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = self.incidents.update(id, change);
        self.saved(answer, window, cx);
    }

    /// Posts a person's update, which takes the incident over from the responder.
    pub fn post_update(&mut self, id: &str, state: State, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let post = |row: &mut Incident| {
            row.post(state, message, ME, at);
            row.cause = None;
        };
        self.update_incident(id, post, window, cx);
    }

    /// Resolves an incident, or opens it again.
    pub fn turn(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.incident(id) else { return };
        let (state, message) = match row.open() {
            true => (State::Resolved, "This incident is resolved."),
            false => (State::Investigating, "We are looking into this again."),
        };
        self.post_update(id, state, message, window, cx);
    }

    /// Asks what is wrong, with the service whose page is shown ticked.
    pub fn report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.service().map(|service| service.id);
        let form = dialogs::NewIncident::new(self.on_call_now(), service, window, cx);
        self.asked = Some(Asked::Incident(form));
    }

    pub fn hand_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = dialogs::HandOver::new(self.on_call_now(), window, cx);
        self.asked = Some(Asked::HandOver(form));
    }

    /// The service whose page is shown.
    fn service(&self) -> Option<&'static Service> {
        let id = self.frame.path.get(1).filter(|_| self.frame.page() == "services")?;
        service_at(id).map(|at| &SERVICES[at])
    }

    fn places(&self, hand: &Hand, cx: &App, window: &Window) -> [RailGroup; 3] {
        let t = tokens(window, cx);
        let shown = match self.frame.page() {
            "" => "overview",
            page => page,
        };
        let entry = |id: &'static str, label: &'static str, icon, words: SharedString| {
            RailEntry::new(id, label)
                .icon(icon)
                .description(words)
                .active(shown == id)
                .on_go(hand.press(move |board, _, _| board.go(if id == "overview" { "" } else { id })))
        };
        let dotted = |entry: RailEntry, worst: Health| match worst {
            Health::Operational => entry,
            worst => entry.dot(t.color(worst.color())),
        };
        let open = self.open().count();
        let incidents = entry("incidents", "Incidents", icons::SIREN, "Open and past".into());
        let services = entry("services", "Services", icons::BOXES, "Latency and deploys".into());
        let regions = entry("regions", "Regions", icons::GLOBE, "Sites on a map".into());
        let on_call = format!("{} now", self.on_call_now());
        [
            RailGroup::new(
                "board",
                [
                    entry(
                        "overview",
                        "Overview",
                        icons::LAYOUT_DASHBOARD,
                        "Everything at a glance".into(),
                    ),
                    if open > 0 {
                        incidents.count(open).count_tone(CountTone::Critical)
                    } else {
                        incidents
                    },
                    dotted(services, worst_of(self.live.health.iter().copied())),
                    dotted(regions, worst_of(self.live.site_health.iter().copied())),
                    entry("on-call", "On call", icons::PHONE_CALL, on_call.into()),
                ],
            ),
            RailGroup::new(
                "public",
                [entry(
                    "public",
                    "Status page",
                    icons::SQUARE_ARROW_OUT_UP_RIGHT,
                    "What customers see".into(),
                )],
            )
            .title("Customers"),
            RailGroup::new(
                "system",
                [entry(
                    "settings",
                    "Settings",
                    icons::SETTINGS,
                    "Readings, notices, demo".into(),
                )],
            ),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let (words, icon) = match self.prefs.live {
            true => ("Pause live readings", icons::PAUSE),
            false => ("Resume live readings", icons::PLAY),
        };
        let status = [
            PaletteCommand::new(
                "report",
                "Report an incident",
                hand.act(|board, window, cx| board.report(window, cx)),
            )
            .icon(icons::SIREN),
            PaletteCommand::new(
                "hand-over",
                "Hand over on call",
                hand.act(|board, window, cx| board.hand_over(window, cx)),
            )
            .icon(icons::ARROW_RIGHT_LEFT),
            PaletteCommand::new("live", words, hand.act(|board, _, _| board.turn_live())).icon(icon),
            PaletteCommand::new("public", "Open the status page", hand.go("public"))
                .icon(icons::SQUARE_ARROW_OUT_UP_RIGHT),
        ];
        let services = SERVICES.iter().enumerate().map(|(at, service)| {
            PaletteCommand::new(
                format!("service-{}", service.id),
                service.id,
                hand.go(format!("services/{}", service.id)),
            )
            .icon(if service.store { icons::DATABASE } else { icons::SERVER })
            .hint(self.live.health[at].word())
            .detail(service.description)
            .keywords([service.host, service.group])
        });
        let past = self.incidents.rows().iter().filter(|row| !row.open());
        let incidents = self.open().chain(past).map(|row| {
            let mut words = row.touches();
            words.push(row.assignee.clone().into());
            PaletteCommand::new(
                format!("incident-{}", row.id),
                row.title.clone(),
                hand.go(format!("incidents/{}", row.id)),
            )
            .icon(icons::CIRCLE_ALERT)
            .code(row.code.clone())
            .hint(row.state.word())
            .keywords(words)
        });
        [PaletteGroup::new("Status", status)]
            .into_iter()
            .chain(place_commands(places, cx).into_iter().map(|group| group.title("Go to")))
            .chain([
                PaletteGroup::new("Services", services),
                PaletteGroup::new("Incidents", incidents),
            ])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    pub fn turn_live(&mut self) {
        self.set_prefs(|prefs| prefs.live = !prefs.live);
    }

    fn trail(&self, missing: bool, hand: &Hand) -> Vec<Crumb> {
        let up = |label: &'static str, path: &'static str| {
            Crumb::new(label).on_click(hand.press(move |board, _, _| board.go(path)))
        };
        let mut trail = vec![up("Status", "")];
        match (self.frame.page(), self.frame.path.get(1)) {
            _ if missing => trail.push(Crumb::new("Not found")),
            ("services", Some(id)) => trail.extend([up("Services", "services"), Crumb::new(id.clone())]),
            ("incidents", Some(id)) => {
                let code = self.incident(id).map_or(id, |row| &row.code);
                trail.extend([up("Incidents", "incidents"), Crumb::new(code.clone()).code()]);
            }
            ("incidents", None) => trail.push(Crumb::new("Incidents")),
            ("services", None) => trail.push(Crumb::new("Services")),
            ("regions", _) => trail.push(Crumb::new("Regions")),
            ("on-call", _) => trail.push(Crumb::new("On call")),
            _ => trail.push(Crumb::new("Overview")),
        }
        trail
    }

    /// What is wrong now, over the page, and the way to its incident or to a new one.
    fn banner(&self, hand: &Hand) -> Option<Banner> {
        let health = |service: &Service| service_at(service.id).map(|at| self.live.health[at]);
        let wrong = SERVICE_IDS.iter().filter_map(|id| Some(&SERVICES[service_at(id)?]));
        let wrong: Vec<&Service> = wrong
            .filter(|service| health(service).is_some_and(Health::wrong))
            .collect();
        if wrong.is_empty() {
            return None;
        }
        let words = wrong.iter().map(|service| match health(service) {
            Some(Health::Outage) => format!("{} is down", service.id),
            _ => format!("{} is degraded", service.id),
        });
        let covers = |row: &&Incident| {
            row.services
                .iter()
                .any(|id| wrong.iter().any(|service| service.id == id))
        };
        let button = |words: String| Button::new("banner-act", words).outline().size(ControlSize::Sm);
        let act = match self.open().find(covers) {
            Some(row) => {
                let path = format!("incidents/{}", row.id);
                button(format!("Open {}", row.code)).on_click(hand.press(move |board, _, _| board.go(&path)))
            }
            None => button("Report incident".into()).on_click(hand.press(|board, window, cx| board.report(window, cx))),
        };
        let worst = worst_of(self.live.health.iter().copied());
        Some(
            Banner::new("wrong", words.collect::<Vec<_>>().join(", "))
                .tone(if worst == Health::Outage {
                    BannerTone::Critical
                } else {
                    BannerTone::Warning
                })
                .action(act),
        )
    }

    fn status_line(&self, cx: &App) -> StatusLine {
        let working = self.live.health.iter().filter(|one| **one == Health::Operational);
        let line = StatusLine::new()
            .item(StatusItem::new(format!("{}/{}", working.count(), SERVICES.len())).label("operational"))
            .item(StatusItem::new(self.open().count().to_string()).label("open"))
            .item(StatusItem::new(self.on_call_now().to_owned()).label("on call"));
        if self.prefs.live {
            line.note(format!("Live, last reading {}", self.clock(cx).exact(self.live.at)))
                .tone(StatusTone::Live)
                .live()
        } else {
            line.note("Paused").tone(StatusTone::Quiet)
        }
    }

    /// The page the address names; none where it leads nowhere.
    fn page(&self, hand: &Hand, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = ShellPage::new();
        let path: Vec<&str> = self.frame.path.iter().map(String::as_str).collect();
        // the listings fill the page's height, so their tables scroll inside it
        let page = match path.as_slice() {
            [] | ["overview", ..] => page.children(pages::overview::draw(self, hand, window, cx)),
            ["incidents"] => page.fill().children(pages::incidents::draw(self, hand, window, cx)),
            ["incidents", id, ..] => page.children(pages::incident::draw(self, id, hand, window, cx)),
            ["services"] => page.fill().children(pages::services::draw(self, hand, window, cx)),
            ["services", _, day @ ..] => {
                let service = self.service()?;
                page.children(pages::service::draw(
                    self,
                    service,
                    day.first().copied(),
                    hand,
                    window,
                    cx,
                ))
            }
            ["regions", ..] => page.fill().children(pages::regions::draw(self, hand, window, cx)),
            ["on-call", ..] => page.children(pages::on_call::draw(self, hand, cx)),
            _ => return None,
        };
        Some(page.into_any_element())
    }
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settings.follow(&self.prefs, window, cx);
        let hand = Hand::new(cx);
        if self.frame.page() == "public" {
            let page = pages::public::draw(self, &hand, window, cx);
            return self.around(page, &hand, window, cx);
        }
        let places = self.places(&hand, cx, window);
        let commands = self.commands(&places, &hand, cx);
        let page = self.page(&hand, window, cx);
        let trail = self.trail(page.is_none(), &hand);
        let page = page.unwrap_or_else(|| {
            let address = format!("#/{}", self.frame.path.join("/"));
            let missing = NotFound::new("missing", address).on_home(hand.press(|board, _, _| board.go("")));
            ShellPage::new().child(missing).into_any_element()
        });
        let (icon, words, name) = match self.prefs.live {
            true => (icons::PAUSE, "Live", "Pause live readings"),
            false => (icons::PLAY, "Paused", "Resume live readings"),
        };
        let live = Button::new("live", words)
            .named(name)
            .ghost()
            .size(ControlSize::Sm)
            .icon(icon)
            .on_click(hand.press(|board, _, _| board.turn_live()));

        let account = hand.clone();
        let rail = Rail::new("rail", "Status", places)
            .on_home(hand.press(|board, _, _| board.go("")))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|board, to: &bool, _, _| board.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account).on_sign_out(account.go("public")));
        let mut shell = Shell::new("status")
            .rail(rail)
            .top(TopBar::new("top").trail(trail).action(live))
            .foot(self.status_line(cx))
            .route(self.frame.path.join("/"))
            .commands(commands)
            .child(page);
        if let Some(banner) = self.banner(&hand) {
            shell = shell.banner(banner);
        }
        self.around(shell, &hand, window, cx)
    }
}

impl Board {
    /// The page shown and what stands over it.
    fn around(&self, page: Shell, hand: &Hand, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let section = self.frame.settings.clone();
        gpui::div()
            .size_full()
            .child(page)
            .children(
                self.asked
                    .as_ref()
                    .map(|asked| dialogs::draw(self, asked, hand, window, cx)),
            )
            .children(section.map(|section| settings::draw(self, section, hand, cx)))
            .children(settings::question(self, hand))
            .children(reset_question(&self.frame, hand))
    }

    /// How many sites answer as they should.
    pub fn sites_working(&self) -> usize {
        let health = self.live.site_health.iter().take(SITES.len());
        health.filter(|one| **one == Health::Operational).count()
    }
}

//! One service: its latency and errors live, what it calls on, its last ninety days, its deploys
//! and its maintenance.

use gpui::{AnyElement, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, Day, MetaLine, PageHeader, RowAction, Sort, StackPlace, Stat, Table, TextLink,
    TextLinkVariant, Timeline, TimelineEvent, UptimeBar, UptimeDay, col, format_uptime, icons, now, overall_uptime,
    zone,
};
use sokkel_gpui_charts::{ChartStep, DashboardGrid, DashboardPanel, KpiRow, PanelSeries, PanelSpan, TimeSeriesPanel};
use sokkel_gpui_graph::{GraphCanvas, GraphFrame, GraphLink, GraphNode, GraphNodeWords, GraphOptioned};

use crate::board::{Board, Hand, ME};
use crate::data::{
    DAY, Deploy, DeployState, MINUTE, Maintenance, SERVICES, Service, Window as Stands, dependents, previous_version,
    service_at,
};
use crate::dialogs::{self, Asked};
use crate::live::{Health, Reading};
use crate::parts::{Cx, export, person, state, to, uptime, usually, when};
use crate::words::{count, hundredths, rate};

impl Board {
    /// The version of a service that runs now.
    pub fn running(&self, service: &Service) -> String {
        let out = |deploy: &&Deploy| deploy.service == service.id && deploy.state == DeployState::Succeeded;
        let last = self.deploys.rows().iter().filter(out).max_by_key(|deploy| deploy.at);
        last.map_or_else(|| service.version.to_owned(), |deploy| deploy.version.clone())
    }

    fn deploy(&mut self, service: &'static Service, window: &mut Window, cx: &mut Context<Self>) {
        let form = dialogs::NewDeploy::new(service, self.running(service), window, cx);
        self.asked = Some(Asked::Deploy(form));
    }

    fn schedule(&mut self, service: &'static Service, window: &mut Window, cx: &mut Context<Self>) {
        self.asked = Some(Asked::Maintenance(dialogs::NewWindow::new(service, window, cx)));
    }

    fn roll_back(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(deploy) = self.deploys.get(id).cloned() else {
            return;
        };
        let at = now(cx);
        let answer = self.deploys.create(|id| Deploy {
            id,
            version: previous_version(&deploy.version),
            at,
            by: ME.into(),
            state: DeployState::Running,
            note: format!("Rolled back from {}", deploy.version),
            service: deploy.service,
        });
        self.saved(answer, window, cx);
    }

    fn change_window(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Maintenance, i64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = now(cx);
        let answer = self.maintenance.update(id, |one| change(one, at));
        self.saved(answer, window, cx);
    }
}

fn header(board: &Board, service: &'static Service, hand: &Hand, cx: &Cx) -> PageHeader {
    let busy = board
        .deploys
        .rows()
        .iter()
        .any(|deploy| deploy.service == service.id && deploy.state == DeployState::Running);
    let health = service_at(service.id).map_or(Health::Operational, |at| board.live.health[at]);
    PageHeader::new("header", service.id)
        .code(service.host)
        .description(service.description)
        .on_back(to(hand, "services"))
        .meta(state(service.id, health.word(), cx))
        .action(
            Button::new("report", "Report incident")
                .outline()
                .icon(icons::SIREN)
                .on_click(hand.press(|board, window, cx| board.report(window, cx))),
        )
        .action(
            Button::new("schedule", "Schedule maintenance")
                .outline()
                .icon(icons::CALENDAR_CLOCK)
                .on_click(hand.press(move |board, window, cx| board.schedule(service, window, cx))),
        )
        .action(
            Button::new("deploy", "Deploy")
                .icon(icons::ROCKET)
                .reason(busy.then(|| "A deploy is running.".into()))
                .on_click(hand.press(move |board, window, cx| board.deploy(service, window, cx))),
        )
}

fn figures(board: &Board, service: &Service, at: usize, last: &Reading) -> KpiRow {
    KpiRow::new([
        Stat::new("state", "State", board.live.health[at].words()),
        Stat::new("p95", "Latency p95", format!("{}", last.p95.round()))
            .unit("ms")
            .note(usually(service.latency)),
        Stat::new("errors", "Errors", rate(last.errors)).note(format!("usually {}", rate(service.errors))),
        Stat::new("load", "Requests", count(last.load)).unit("/s"),
        Stat::new("uptime", "Uptime, 90 days", uptime(board, at)),
        Stat::new("version", "Running", board.running(service)),
    ])
}

/// Good, a warning from one value and critical from another.
fn steps(warning: f64, critical: f64) -> [ChartStep; 3] {
    [
        ChartStep::new(None).color("good"),
        ChartStep::new(Some(warning)).color("warning"),
        ChartStep::new(Some(critical)).color("critical"),
    ]
}

/// Every service and what it calls on, each in its state now, this one marked. A store is drawn
/// round with a cylinder.
fn graph(board: &Board, service: &'static Service, hand: &Hand) -> GraphCanvas {
    let nodes = SERVICES.iter().zip(&board.live.health).map(|(one, health)| {
        let node = GraphNode::new(one.id).status(health.word());
        match one.store {
            true => node.round().kind("store").icon(icons::DATABASE),
            false => node.kind("service").icon(icons::SERVER),
        }
    });
    let links = SERVICES
        .iter()
        .flat_map(|one| one.depends_on.iter().map(|id| GraphLink::new(one.id, *id).arrow()));
    GraphCanvas::new("graph", nodes.collect::<Vec<_>>(), links.collect::<Vec<_>>())
        .selected([service.id])
        .frame(GraphFrame::Fitted)
        .label("Services and what they call on")
        .on_select(hand.hear(|board, id: &Option<SharedString>, _, _| {
            if let Some(id) = id {
                tidevann_shared::Demo::go(board, &format!("services/{id}"));
            }
        }))
}

fn dependencies(board: &Board, service: &'static Service, hand: &Hand) -> DashboardPanel {
    let calls_on = match service.depends_on.is_empty() {
        true => "nothing".into(),
        false => service.depends_on.join(", "),
    };
    let callers: Vec<&str> = dependents(service.id).map(|one| one.id).collect();
    let called = match callers.is_empty() {
        true => "nothing calls on it".into(),
        false => format!("called by {}", callers.join(", ")),
    };
    DashboardPanel::new("dependencies", "Dependencies")
        .subtitle("every service, this one marked")
        .flush()
        .footer(MetaLine::new().item(format!("Calls on {calls_on}")).item(called))
        .child(graph(board, service, hand))
}

/// What happened on a day pressed in the bar.
fn on_day(board: &Board, service: &Service, day: &str, hand: &Hand, cx: &Cx) -> AnyElement {
    let shown = Day::parse(day);
    let from = shown.map_or(0, |day| at_clock(day, 0, &zone(cx)));
    let words = shown.map_or_else(|| day.to_owned(), Day::medium);
    let happened: Vec<TimelineEvent> = board
        .incidents
        .rows()
        .iter()
        .filter(|row| row.services.iter().any(|id| id == service.id))
        .filter(|row| row.opened < from + DAY && row.resolved.unwrap_or_else(|| now(cx)) > from)
        .map(|row| {
            let id = SharedString::from(row.id.clone());
            TimelineEvent::new(id.clone(), title(&row.id, &format!("{} {}", row.code, row.title), hand))
                .at(words.clone())
                .detail(format!("{}, {}", row.severity.word(), row.state.word()))
                .tone(row.state.word())
        })
        .collect();
    if happened.is_empty() {
        let words = format!("Nothing happened to {} on {words}.", service.id);
        return MetaLine::new().item(words).into_any_element();
    }
    Timeline::new("on-day", happened).into_any_element()
}

fn title(id: &str, words: &str, hand: &Hand) -> impl IntoElement + use<> {
    TextLink::new(SharedString::from(id.to_owned()), words.to_owned())
        .variant(TextLinkVariant::Quiet)
        .on_click(to(hand, format!("incidents/{id}")))
}

fn record(
    board: &Board,
    service: &'static Service,
    at: usize,
    day: Option<&str>,
    hand: &Hand,
    cx: &Cx,
) -> DashboardPanel {
    let days = board.uptime[at].clone();
    let subtitle = match overall_uptime(&days) {
        Some(overall) => format!("{} over 90 days", format_uptime(overall)),
        None => "the last 90 days".into(),
    };
    let bar = UptimeBar::new("days", format!("{}, the last 90 days", service.id), days).on_select(hand.hear(
        |board, day: &UptimeDay, _, _| {
            tidevann_shared::Demo::go(board, &format!("services/{}/{}", service.id, day.day));
        },
    ));
    let told = match day {
        Some(day) => on_day(board, service, day, hand, cx),
        None => MetaLine::new()
            .item("Press a day to see what happened on it.")
            .into_any_element(),
    };
    DashboardPanel::new("uptime-panel", "Uptime")
        .subtitle(subtitle)
        .child(col().w_full().gap(px(16.0)).child(bar).child(told))
}

fn deploys(board: &Board, service: &'static Service, hand: &Hand) -> DashboardPanel {
    let out = board.running(service);
    let mut rows = board.deploys.rows().to_vec();
    rows.retain(|deploy| deploy.service == service.id);
    let columns = [
        Column::new("version", "Version", |deploy: &Deploy| {
            Cell::code(deploy.version.clone())
        })
        .width(px(104.0))
        .sort(|deploy| deploy.version.clone()),
        Column::drawn("state", "State", |deploy: &Deploy, _, cx| {
            Cell::element(state(&deploy.id, deploy.state.word(), cx))
        })
        .width(px(120.0))
        .stack(StackPlace::Secondary),
        Column::new("note", "What it changed", |deploy: &Deploy| {
            Cell::text(if deploy.note.is_empty() {
                "-".into()
            } else {
                deploy.note.clone()
            })
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::Primary),
        Column::new("by", "By", |deploy: &Deploy| Cell::element(person(&deploy.by)))
            .width(px(104.0))
            .stack(StackPlace::Secondary),
        Column::new("at", "When", |deploy: &Deploy| {
            Cell::element(when(&deploy.id, deploy.at))
        })
        .width(px(120.0))
        .sort(|deploy| deploy.at)
        .stack(StackPlace::Secondary),
    ];
    let (acts, now_out) = (hand.clone(), out.clone());
    let table = Table::new("deploys", "Deploys", rows, |deploy| deploy.id.clone().into(), columns)
        .named(|deploy| deploy.version.clone())
        .list()
        .unframed()
        .min_width(None)
        .stack_below(px(420.0))
        .default_sort(Sort::down("at"))
        .actions(move |deploy| {
            if deploy.state != DeployState::Succeeded || deploy.version != now_out {
                return Vec::new();
            }
            let id = deploy.id.clone();
            let back = acts.act(move |board, window, cx| board.roll_back(&id, window, cx));
            let words = format!("Roll back to {}", previous_version(&deploy.version));
            vec![RowAction::new(words, back).icon(icons::UNDO_2)]
        })
        .empty("No deploys yet.");
    DashboardPanel::new("deploys-panel", "Deploys")
        .subtitle(format!("{out} running"))
        .flush()
        .child(table)
}

fn window_actions(one: &Maintenance, now: i64, hand: &Hand) -> Vec<RowAction> {
    let id = one.id.clone();
    let change = |put: fn(&mut Maintenance, i64)| {
        let id = id.clone();
        hand.act(move |board, window, cx| board.change_window(&id, put, window, cx))
    };
    match one.stands(now) {
        Stands::Scheduled => vec![
            RowAction::new(
                "Start now, for two minutes",
                change(|one, now| (one.starts, one.ends) = (now, now + 2 * MINUTE)),
            )
            .icon(icons::PLAY),
            RowAction::new("Cancel", change(|one, _| one.cancelled = true))
                .icon(icons::X)
                .destructive(),
        ],
        Stands::InProgress => {
            vec![RowAction::new("End now", change(|one, now| one.ends = now)).icon(icons::CIRCLE_STOP)]
        }
        Stands::Completed | Stands::Cancelled => {
            let remove = hand.act(move |board, window, cx| {
                let answer = board.maintenance.remove(&id);
                board.saved(answer, window, cx);
            });
            vec![RowAction::new("Remove", remove).icon(icons::X).destructive()]
        }
    }
}

fn maintenance(board: &Board, service: &'static Service, hand: &Hand, cx: &Cx) -> DashboardPanel {
    let now = board.live.at;
    let clock = board.clock(cx);
    let mut rows = board.maintenance.rows().to_vec();
    rows.retain(|one| one.service == service.id);
    rows.sort_by_key(|one| std::cmp::Reverse(one.starts));
    let ahead = rows.iter().filter(|one| one.stands(now) == Stands::Scheduled).count();
    let columns = [
        Column::new("title", "Work", |one: &Maintenance| one.title.clone()).share(px(128.0), 1.0),
        Column::drawn("state", "State", move |one: &Maintenance, _, cx| {
            Cell::element(state(&one.id, one.stands(now).word(), cx))
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary),
        Column::new("when", "When", move |one: &Maintenance| {
            format!("{} to {}", clock.moment(one.starts), clock.time(one.ends))
        })
        .width(px(192.0))
        .sort(|one| one.starts)
        .stack(StackPlace::Secondary),
    ];
    let acts = hand.clone();
    let table = Table::new("windows", "Maintenance", rows, |one| one.id.clone().into(), columns)
        .named(|one| one.title.clone())
        .list()
        .unframed()
        .min_width(None)
        .stack_below(px(420.0))
        .actions(move |one| window_actions(one, now, &acts))
        .empty("Nothing scheduled.");
    DashboardPanel::new("maintenance-panel", "Maintenance")
        .subtitle(format!("{ahead} scheduled"))
        .flush()
        .action(
            Button::new("schedule-one", "Schedule")
                .ghost()
                .size(ControlSize::Sm)
                .on_click(hand.press(move |board, window, cx| board.schedule(service, window, cx))),
        )
        .child(table)
}

pub fn draw(
    board: &Board,
    service: &'static Service,
    day: Option<&str>,
    hand: &Hand,
    _: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let Some(at) = service_at(service.id) else {
        return Vec::new();
    };
    let readings = &board.live.readings[at];
    let Some(last) = readings.last() else { return Vec::new() };
    let clock = board.clock(cx);
    let times: Vec<String> = readings.iter().map(|one| clock.exact(one.at)).collect();
    let line =
        |name: &str, pick: fn(&Reading) -> f64| PanelSeries::new(name, readings.iter().map(pick).collect::<Vec<_>>());
    let latency = TimeSeriesPanel::new(
        "latency",
        "Latency",
        times.clone(),
        [line("p95", |one| one.p95.round()), line("p50", |one| one.p50.round())],
    )
    .subtitle("live, in milliseconds")
    .unit("ms")
    .thresholds(steps((service.latency * 1.8).round(), (service.latency * 3.5).round()))
    .label_every(15)
    .min(0.0)
    .on_export(export("chart"));
    let errors = TimeSeriesPanel::new(
        "errors",
        "Errors",
        times,
        [line("Errors", |one| hundredths(one.errors))],
    )
    .subtitle("live, share of requests")
    .unit("%")
    .decimals(2)
    .thresholds(steps(1.5, 5.0))
    .label_every(15)
    .min(0.0)
    .on_export(export("chart"));
    let grid = DashboardGrid::new("service")
        .panel(PanelSpan::Half, latency)
        .panel(PanelSpan::Half, errors)
        .panel(PanelSpan::Half, dependencies(board, service, hand))
        .panel(PanelSpan::Half, record(board, service, at, day, hand, cx))
        .panel(PanelSpan::Half, deploys(board, service, hand))
        .panel(PanelSpan::Half, maintenance(board, service, hand, cx));
    vec![
        header(board, service, hand, cx).into_any_element(),
        figures(board, service, at, last).into_any_element(),
        grid.into_any_element(),
    ]
}

//! The board's front page: the figures, every service as a tile in the person's order, and the
//! panels they arranged: the sites on a map, the open incidents and the last ninety days to begin
//! with.

use std::rc::Rc;

use gpui::{AnyElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AvatarSize, Button, ControlSize, Empty, Icon, ListInset, ListRow, ListRows, PageHeader, PersonAvatar, Stat,
    format_uptime, icons, now, overall_uptime, today,
};
use sokkel_gpui_charts::{
    DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem, DashboardPanel, DashboardWidget, KpiRow,
    PanelSeries, PanelSpan, TimeSeriesPanel,
};

use super::regions::sites_map;
use crate::board::{Board, Hand};
use crate::data::{Incident, SERVICES, SITES, Service, service_at};
use crate::live::{Health, Reading};
use crate::parts::{Cx, export, incident_table, service_tiles, state, to, uptime_list, when};
use crate::words::{count, hundredths, ms};

/// Every panel the board can show, each fed by the live readings and the board's rows. The first
/// three are the board as it comes.
const WIDGETS: [(&str, &str, Icon, PanelSpan); 9] = [
    ("sites", "Sites", icons::GLOBE, PanelSpan::TwoThirds),
    ("open", "Open incidents", icons::SIREN, PanelSpan::Third),
    ("uptime", "Uptime", icons::ACTIVITY, PanelSpan::Full),
    ("latency", "Latency", icons::GAUGE, PanelSpan::Half),
    ("requests", "Requests", icons::WAVES, PanelSpan::Half),
    ("errors", "Errors", icons::TRIANGLE_ALERT, PanelSpan::Half),
    ("on-call", "On call", icons::PHONE_CALL, PanelSpan::Third),
    ("maintenance", "Maintenance", icons::CALENDAR_CLOCK, PanelSpan::Third),
    ("deploys", "Deploys", icons::ROCKET, PanelSpan::Third),
];

fn default_layout() -> Vec<DashboardItem> {
    let first = WIDGETS.iter().take(3);
    first.map(|(id, _, _, span)| DashboardItem::new(*id, *span)).collect()
}

fn label(id: &str) -> SharedString {
    let widget = WIDGETS.iter().find(|widget| widget.0 == id);
    widget.map_or_else(SharedString::default, |widget| widget.1.into())
}

fn figures(board: &Board) -> KpiRow {
    let last = |at: usize| board.live.readings[at].last();
    let working = board.live.health.iter().filter(|one| **one == Health::Operational);
    let requests: f64 = (0..SERVICES.len()).filter_map(last).map(|one| one.load).sum();
    let api = service_at("api").and_then(last).map_or(0.0, |one| one.p95);
    let over: Vec<f64> = board.uptime.iter().filter_map(|days| overall_uptime(days)).collect();
    let average = match over.len() {
        0 => "-".into(),
        services => format_uptime(over.iter().sum::<f64>() / services as f64),
    };
    let open = Stat::new("open", "Open incidents", board.open().count().to_string());
    KpiRow::new([
        Stat::new(
            "services",
            "Services operational",
            format!("{} of {}", working.count(), SERVICES.len()),
        ),
        Stat::new(
            "sites",
            "Sites operational",
            format!("{} of {}", board.sites_working(), SITES.len()),
        ),
        match board.open().next() {
            Some(first) => open.note(first.code.clone()),
            None => open,
        },
        Stat::new("uptime", "Uptime, 90 days", average),
        Stat::new("requests", "Requests", count(requests))
            .unit("/s")
            .note(format!("api p95 {}", ms(api))),
        Stat::new("on-call", "On call", board.on_call_now().to_owned()).note("Hand over on the On call page"),
    ])
}

fn readings(
    board: &Board,
    id: &'static str,
    subtitle: &'static str,
    pick: impl Fn(&Reading) -> f64,
    cx: &Cx,
) -> TimeSeriesPanel {
    let clock = board.clock(cx);
    let times = board.live.readings[0].iter().map(|reading| clock.exact(reading.at));
    let line = |service: &'static Service| {
        let own = service_at(service.id).map_or(&[][..], |at| &board.live.readings[at]);
        PanelSeries::new(service.id, own.iter().map(&pick).collect::<Vec<f64>>())
    };
    let series: Vec<PanelSeries> = board.services().into_iter().map(line).collect();
    TimeSeriesPanel::new(id, label(id), times.collect::<Vec<_>>(), series)
        .subtitle(subtitle)
        .label_every(15)
        .min(0.0)
        .on_export(export(id))
}

fn mark(icon: Icon) -> impl IntoElement {
    icon.size(px(16.0))
}

fn quiet(id: &'static str, words: &'static str) -> Button {
    Button::new(id, words).ghost().size(ControlSize::Sm)
}

fn on_call(board: &Board, hand: &Hand, cx: &Cx) -> DashboardPanel {
    let face = |name: &str| PersonAvatar::new(name.to_owned()).size(AvatarSize::Sm);
    let now = board.on_call.rows().first();
    let today = today(cx);
    let next = board.shifts.rows().iter().filter(|shift| shift.starts > today);
    let mut rows = Vec::new();
    rows.extend(now.map(|now| {
        let words = if now.note.is_empty() { "On call now" } else { &now.note };
        ListRow::new("now", now.person.clone())
            .icon(face(&now.person))
            .detail(words.to_owned())
            .aside(when("now", now.since))
            .wrap()
    }));
    rows.extend(next.min_by_key(|shift| shift.starts).map(|shift| {
        ListRow::new("next", shift.person.clone())
            .icon(face(&shift.person))
            .detail("Next on call")
            .aside(shift.starts.to_string())
    }));
    DashboardPanel::new("on-call", label("on-call"))
        .subtitle("now")
        .flush()
        .action(quiet("rotation", "Rotation").on_click(to(hand, "on-call")))
        .child(ListRows::new("on-call-rows", rows).flush(ListInset::Panel))
}

fn maintenance(board: &Board, hand: &Hand, cx: &Cx) -> DashboardPanel {
    let clock = board.clock(cx);
    let rows = board.maintenance.rows().iter();
    let mut ahead: Vec<_> = rows
        .filter(|window| !window.cancelled && window.ends > board.live.at)
        .collect();
    ahead.sort_by_key(|window| window.starts);
    ahead.truncate(5);
    let panel = DashboardPanel::new("maintenance", label("maintenance"))
        .subtitle("coming up")
        .flush();
    if ahead.is_empty() {
        return panel.empty("No maintenance is planned.");
    }
    let rows = ahead.into_iter().map(|window| {
        ListRow::new(SharedString::from(window.id.clone()), window.title.clone())
            .icon(mark(icons::CALENDAR_CLOCK))
            .detail(format!("{}, {}", window.service, clock.moment(window.starts)))
            .on_press(to(hand, format!("services/{}", window.service)))
    });
    panel.child(ListRows::new("windows", rows).flush(ListInset::Panel))
}

fn deploys(board: &Board, hand: &Hand, cx: &Cx) -> DashboardPanel {
    let mut latest: Vec<_> = board.deploys.rows().iter().collect();
    latest.sort_by_key(|deploy| std::cmp::Reverse(deploy.at));
    let rows = latest.into_iter().take(6).map(|deploy| {
        let title = format!("{} {}", deploy.service, deploy.version);
        ListRow::new(SharedString::from(deploy.id.clone()), title)
            .icon(mark(icons::ROCKET))
            .detail(when(&deploy.id, deploy.at).tab_stop(false))
            .aside(state(&deploy.id, deploy.state.word(), cx))
            .on_press(to(hand, format!("services/{}", deploy.service)))
    });
    DashboardPanel::new("deploys", label("deploys"))
        .subtitle("the latest")
        .flush()
        .child(ListRows::new("deploy-rows", rows.collect::<Vec<_>>()).flush(ListInset::Panel))
}

fn panel(board: &Board, id: &str, hand: &Hand, window: &Window, cx: &mut Cx) -> AnyElement {
    match id {
        "sites" => {
            DashboardPanel::new("sites", label(id))
                .subtitle("by state, live")
                .flush()
                .child(div().flex().flex_col().flex_1().min_h(px(320.0)).child(sites_map(
                    board,
                    &board.sites,
                    hand,
                    cx,
                )))
                .into_any_element()
        }
        "open" => {
            let rows: Vec<Incident> = board.open().cloned().collect();
            let words = match rows.len() {
                0 => "none".into(),
                open => open.to_string(),
            };
            let nothing = Empty::new("nothing-open", "Nothing open")
                .icon(icons::CIRCLE_CHECK)
                .description("Every incident is resolved.");
            DashboardPanel::new("open", label(id))
                .subtitle(words)
                .flush()
                .action(quiet("all", "All").on_click(to(hand, "incidents")))
                .child(incident_table(rows, true, now(cx), nothing, hand))
                .into_any_element()
        }
        "uptime" => DashboardPanel::new("uptime", label(id))
            .subtitle("the last 90 days")
            .child(uptime_list(board, &board.services(), Some(hand), window, cx))
            .into_any_element(),
        "latency" => readings(board, "latency", "p95 of each service, live", |one| one.p95.round(), cx)
            .unit("ms")
            .into_any_element(),
        "requests" => readings(board, "requests", "per second, live", |one| one.load.round(), cx)
            .stacked()
            .into_any_element(),
        "errors" => readings(
            board,
            "errors",
            "share of requests, live",
            |one| hundredths(one.errors),
            cx,
        )
        .unit("%")
        .decimals(2)
        .into_any_element(),
        "on-call" => on_call(board, hand, cx).into_any_element(),
        "maintenance" => maintenance(board, hand, cx).into_any_element(),
        _ => deploys(board, hand, cx).into_any_element(),
    }
}

pub fn draw(board: &Board, hand: &Hand, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let edit = &board.overview;
    let kept = board.arranged.overview.clone().unwrap_or_else(default_layout);
    let kept: Vec<DashboardItem> = kept.into_iter().filter(|item| !label(&item.id).is_empty()).collect();
    let live = board.prefs.live;
    let (words, icon) = match live {
        true => ("Pause", icons::PAUSE),
        false => ("Resume", icons::PLAY),
    };
    let actions = DashboardEditActions::new("edit", edit, &kept)
        .size(ControlSize::Md)
        .default_layout(&default_layout())
        .action(
            Button::new("pause", words)
                .outline()
                .icon(icon)
                .on_click(hand.press(|board, _, _| board.turn_live())),
        )
        .primary(
            Button::new("report", "Report incident")
                .icon(icons::SIREN)
                .on_click(hand.press(|board, window, cx| board.report(window, cx))),
        )
        .on_change(hand.hear(|board, edit: &DashboardEdit, _, _| board.overview = edit.clone()))
        .on_save(hand.hear(|board, layout: &[DashboardItem], _, _| board.arranged.overview = Some(layout.to_vec())));
    let at = board.clock(cx).exact(board.live.at);
    let header = PageHeader::new("header", "Overview")
        .description(if edit.editing() {
            "Drag a panel by its grip to move it, set its width or remove it, and drag a widget in to add it.".into()
        } else if live {
            let every = board.prefs.interval / 1000;
            format!("Live, a reading every {every} s, the last at {at}.")
        } else {
            format!("Paused at {at}.")
        })
        .action(actions);

    let layout = edit.layout(&kept).to_vec();
    // a panel is drawn where the dashboard places it, and by then the board is lent out
    let drawn: Vec<_> = layout
        .iter()
        .map(|item| (item.id.clone(), panel(board, &item.id, hand, window, cx)))
        .collect();
    let drawn = Rc::new(std::cell::RefCell::new(drawn));
    let draw = move |item: &DashboardItem, _: &mut Window, _: &mut gpui::App| {
        let mut drawn = drawn.borrow_mut();
        let at = drawn.iter().position(|(id, _)| *id == item.id);
        at.map_or_else(|| div().into_any_element(), |at| drawn.swap_remove(at).1)
    };
    let spare = WIDGETS
        .iter()
        .filter(|(id, ..)| !layout.iter().any(|item| item.id == *id))
        .map(|(id, label, icon, span)| DashboardWidget::new(*id, *label).icon(*icon).span(*span));
    let adds = hand.clone();
    let add = {
        let layout = layout.clone();
        move |widget: &DashboardWidget, at: usize, window: &mut Window, cx: &mut gpui::App| {
            let mut layout = layout.clone();
            layout.insert(at.min(layout.len()), DashboardItem::new(widget.id.clone(), widget.span));
            adds.act(move |board, _, _| board.overview.change(&layout))(window, cx);
        }
    };
    let arrange = DashboardArrange::new("overview", &layout, |item| label(&item.id), draw)
        .arranging(edit.editing())
        .palette(spare.collect::<Vec<_>>(), add)
        .on_change(hand.hear(|board, layout: &[DashboardItem], _, _| board.overview.change(layout)));
    vec![
        header.into_any_element(),
        figures(board).into_any_element(),
        service_tiles(board, hand, window, cx).into_any_element(),
        arrange.into_any_element(),
    ]
}

//! The map's side panel: the busiest hosts to pick from, or the picked host with where it is, what
//! talks to it and each of its connections.

use gpui::{IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, DescriptionList, Fact, Freshness, PaneTab, PanelSection, SidePanel, SoleTab,
    StackPlace, Table, TextExt as _, TextRole, col, icons, tokens,
};
use sokkel_gpui_tracking::{ConnectionFlow, RemoteFlow};

use super::two_lines;
use crate::app::{Hand, Network};
use crate::format::{bytes, endpoint, rate};
use crate::watch::{place_of, scope_word};

fn host_columns() -> [Column<RemoteFlow>; 2] {
    [
        Column::drawn("host", "Host", |flow: &RemoteFlow, window, cx| {
            let t = tokens(window, cx);
            let place = flow.location.as_ref().map(|place| place.label.clone());
            let place = place.unwrap_or_else(|| scope_word(flow.scope).into());
            let address = div().code_role(&t, TextRole::Body).child(flow.group.key.clone());
            Cell::element(two_lines(address, div().child(place), &t))
        })
        .share(px(144.0), 1.0)
        .sort(|flow| flow.group.key.clone())
        .free_title(),
        Column::new("rate", "Rate", |flow: &RemoteFlow| rate(flow.group.rate.sum()))
            .width(px(96.0))
            .end()
            .sort(|flow| flow.group.rate.sum())
            .stack(StackPlace::Secondary),
    ]
}

fn connection_columns() -> [Column<ConnectionFlow>; 3] {
    [
        Column::drawn("process", "Process", |flow: &ConnectionFlow, window, cx| {
            let t = tokens(window, cx);
            let end = format!("{} {}", flow.protocol, endpoint(&flow.local));
            let end = div().code_role(&t, TextRole::Body).child(end);
            Cell::element(two_lines(process(flow), end, &t))
        })
        .share(px(112.0), 1.0)
        .sort(|flow| flow.process.clone().unwrap_or_default())
        .free_title(),
        Column::new("state", "State", |flow: &ConnectionFlow| {
            flow.state.clone().unwrap_or("No state".into())
        })
        .width(px(104.0))
        .stack(StackPlace::Secondary),
        Column::new("rate", "Rate", |flow: &ConnectionFlow| rate(flow.rate.sum()))
            .width(px(88.0))
            .end()
            .sort(|flow| flow.rate.sum())
            .stack(StackPlace::Secondary),
    ]
}

/// The name of a connection's process.
pub fn process(flow: &ConnectionFlow) -> SharedString {
    flow.process.clone().unwrap_or("Unknown".into())
}

/// What is known of the host at `address`, and none of its traffic when it is not connected.
fn facts(app: &Network, address: &SharedString) -> DescriptionList {
    let shown = app.shown();
    let host = shown.remotes.iter().find(|flow| flow.group.key == *address);
    let group = host.map(|flow| &flow.group);
    let place = place_of(address).map_or("Not placed".into(), |place| place.location.label);
    let moved = |a_second: f64, moved: f64| format!("{}, {} in 10 s", rate(a_second), bytes(moved));
    let or_none = |words: Option<String>, none: &'static str| match words {
        Some(words) if !words.is_empty() => words,
        _ => none.to_owned(),
    };
    let processes = or_none(group.map(|group| group.processes.join(", ")), "None now");
    let ports = group.map(|group| {
        let ports = group.remote_ports.iter().map(u16::to_string);
        ports.collect::<Vec<_>>().join(", ")
    });
    let received = group.map(|group| moved(group.rate.received, group.bytes.received));
    let sent = group.map(|group| moved(group.rate.sent, group.bytes.sent));
    let now = app.shown_at.unwrap_or(app.watch.at());
    DescriptionList::new([
        Fact::new("Address", address.clone()).code(),
        Fact::new("Place", place),
        Fact::new("Connections", group.map_or(0, |group| group.connections).to_string()).numeric(),
        Fact::new("Processes", processes),
        Fact::new("Ports", or_none(ports, "None now")).code(),
        Fact::new("In", or_none(received, "None")).numeric(),
        Fact::new("Out", or_none(sent, "None")).numeric(),
        match group {
            Some(group) => Fact::element("Last seen", Freshness::new("last-seen", group.last_seen).now(now)),
            None => Fact::new("Last seen", "Not connected now"),
        },
    ])
    .small()
}

pub fn panel(app: &Network, hand: &Hand) -> SidePanel {
    let shown = app.shown();
    let (label, content) = match &app.picked {
        None => {
            let pick = hand.hear(|app, flow: &RemoteFlow, _, _| app.picked = Some(flow.group.key.clone()));
            let key = |flow: &RemoteFlow| flow.group.key.clone();
            let hosts = Table::new("hosts", "Busiest hosts", shown.remotes.clone(), key, host_columns())
                .list()
                .unframed()
                .on_open(pick)
                .empty("No connections now.");
            let busiest = PanelSection::new("Busiest hosts").last(true).child(hosts);
            ("Hosts", busiest.into_any_element())
        }
        Some(address) => {
            let all = Button::new("all", "All hosts")
                .icon(icons::ARROW_LEFT)
                .ghost()
                .size(ControlSize::Xs)
                .on_click(hand.press(|app, _, _| app.picked = None));
            let mine: Vec<_> = shown.to(address).cloned().collect();
            let key = |flow: &ConnectionFlow| flow.key.clone();
            let mine = Table::new("connections", "Connections", mine, key, connection_columns())
                .list()
                .unframed()
                .empty("No connection to this host now.");
            let picked = col()
                .child(PanelSection::new("Host").action(all).child(facts(app, address)))
                .child(PanelSection::new("Connections").last(true).child(mine));
            ("Host", picked.into_any_element())
        }
    };
    let tab = PaneTab::new("hosts", label).icon(icons::SERVER).content(content);
    SidePanel::new("hosts", [tab]).sole_tab(SoleTab::Tab)
}

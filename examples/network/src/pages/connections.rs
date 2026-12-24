//! Every connection open now, or at the time looked back at: searchable, and gathered by process or
//! by remote host.

use gpui::{SharedString, div, prelude::*, px};
use sokkel_gpui::{Cell, Chip, Column, PageHeader, RowAction, ShellPage, Sort, StackPlace, Table, icons};
use sokkel_gpui_tracking::{AddressScope, ConnectionFlow};

use super::choose;
use super::host::process;
use crate::app::{Hand, Network};
use crate::format::{bytes, endpoint, rate};
use crate::model::GroupBy;
use crate::tones::Phase;
use crate::watch::{place_of, scope_word};

fn place(flow: &ConnectionFlow) -> Option<SharedString> {
    flow.location.as_ref().map(|place| place.label.clone())
}

/// A place, or what kind of address has none.
fn placed(flow: &ConnectionFlow) -> SharedString {
    place(flow).unwrap_or_else(|| match flow.scope {
        AddressScope::Public => "Not known".into(),
        scope => {
            let (first, rest) = scope_word(scope).split_at(1);
            format!("{}{rest}", first.to_uppercase()).into()
        }
    })
}

/// A column of figures at the row's end, with their sum in a group's head.
fn figure(
    id: &'static str,
    header: &'static str,
    width: f32,
    of: fn(&ConnectionFlow) -> f64,
    written: fn(f64) -> String,
) -> Column<ConnectionFlow> {
    Column::new(id, header, move |flow| written(of(flow)))
        .width(px(width))
        .end()
        .sort(of)
        .aggregate(move |flows| written(flows.iter().map(|flow| of(flow)).sum()))
        .stack(StackPlace::Secondary)
}

fn columns() -> [Column<ConnectionFlow>; 10] {
    [
        Column::new("process", "Process", process)
            .share(px(128.0), 1.0)
            .sort(|flow| flow.process.clone().unwrap_or_default()),
        Column::new("pid", "PID", |flow: &ConnectionFlow| {
            flow.pid.map(|pid| pid.to_string()).unwrap_or_default()
        })
        .width(px(72.0))
        .end()
        .sort(|flow| flow.pid.unwrap_or(0))
        .stack(StackPlace::Secondary),
        Column::new("protocol", "Protocol", |flow: &ConnectionFlow| {
            flow.protocol.to_uppercase()
        })
        .width(px(96.0))
        .sort(|flow| flow.protocol.clone())
        .stack(StackPlace::Secondary),
        Column::new("local", "Local", |flow: &ConnectionFlow| {
            Cell::code(endpoint(&flow.local))
        })
        .content()
        .sort(|flow| u32::from(flow.local.1)),
        Column::new("remote", "Remote", |flow: &ConnectionFlow| {
            Cell::code(endpoint(&flow.remote))
        })
        .content()
        .sort(|flow| flow.remote.0.clone()),
        Column::new("place", "Place", placed)
            .share(px(144.0), 1.0)
            .sort(|flow| place(flow).unwrap_or_else(|| format!("~{}", scope_word(flow.scope)).into())),
        Column::drawn("state", "State", |flow: &ConnectionFlow, _, cx| {
            let status = Phase::of(flow.state.as_deref()).status();
            let label = flow.state.clone().unwrap_or("No state".into());
            Cell::element(Chip::status("state", status, cx).label(label))
        })
        .width(px(144.0))
        .sort(|flow| flow.state.clone().unwrap_or_default())
        .stack(StackPlace::Secondary),
        figure("in", "In", 96.0, |flow| flow.total.received, bytes),
        figure("out", "Out", 96.0, |flow| flow.total.sent, bytes),
        figure("rate", "Rate", 104.0, |flow| flow.rate.sum(), rate),
    ]
}

/// What the search reads of a connection.
fn words(flow: &ConnectionFlow) -> String {
    let part = |words: &Option<SharedString>| words.clone().unwrap_or_default();
    let ((local, at), (remote, to)) = (&flow.local, &flow.remote);
    format!(
        "{} {} {} {local} {at} {remote} {to} {} {}",
        part(&flow.process),
        flow.pid.map(|pid| pid.to_string()).unwrap_or_default(),
        flow.protocol,
        part(&flow.state),
        part(&place(flow)),
    )
}

pub fn draw(app: &Network, hand: &Hand) -> ShellPage {
    let shown = app.shown();
    let (open, hosts) = (shown.connections.len(), shown.remotes.len());
    let header = PageHeader::new("header", "Connections").count(format!("{open} open to {hosts} hosts"));
    let group = choose(
        "group-by",
        "Group by",
        [
            (GroupBy::None, "No groups"),
            (GroupBy::Process, "Process"),
            (GroupBy::Remote, "Remote host"),
        ],
        app.prefs.group_by,
        |app, by| app.prefs.group_by = by,
        hand,
    );
    let to_map = hand.clone();
    let key = |flow: &ConnectionFlow| flow.key.clone();
    let table = Table::new("connections", "Connections", shown.connections.clone(), key, columns())
        .named(process)
        .fill()
        .search_by(words)
        .toolbar(group)
        .default_sort(Sort::down("rate"))
        .actions(move |flow| {
            let remote = flow.remote.0.clone();
            let show = to_map.act(move |app, _, _| app.show_on_map(remote.clone()));
            let placed = flow.location.as_ref();
            placed
                .map(|_| RowAction::new("Show on the map", show).icon(icons::MAP_PIN))
                .into_iter()
                .collect()
        })
        .on_open(hand.hear(|app, flow: &ConnectionFlow, _, _| {
            if flow.location.is_some() {
                app.show_on_map(flow.remote.0.clone());
            }
        }))
        .empty("No connections open now.");
    let table = match app.prefs.group_by {
        GroupBy::None => table,
        GroupBy::Process => table.group_by(process),
        GroupBy::Remote => {
            table
                .group_by(|flow| flow.remote.0.clone())
                .group_label(|address| match place_of(address) {
                    Some(place) => format!("{address}, {}", place.location.label),
                    None => address.to_string(),
                })
        }
    };
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}

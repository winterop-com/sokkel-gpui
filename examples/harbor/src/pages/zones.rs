//! The watch's zones in a table beside a map of them: each with its tone, how it is drawn, its size
//! and what is in it now, shown or hidden, and edited.

use gpui::{App, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Cell, Column, PageHeader, RowAction, ShellPage, SplitPane, StackPlace, Switch, Table, dot, icons, row, tokens,
};
use sokkel_gpui_maps::{DistanceUnit, MapTone, ZoneEdge, ZoneFill};

use crate::app::{Hand, Harbor};
use crate::data::ZoneRow;
use crate::dialogs::Asked;
use crate::{format, map};

/// The tones a zone is drawn in, as the watch names them.
pub const TONES: [(MapTone, &str); 6] = [
    (MapTone::Hostile, "Hostile"),
    (MapTone::Friend, "Friend"),
    (MapTone::Neutral, "Neutral"),
    (MapTone::Unknown, "Unknown"),
    (MapTone::Pending, "Pending"),
    (MapTone::Plain, "Plain"),
];

pub const FILLS: [(ZoneFill, &str); 3] = [
    (ZoneFill::Solid, "Wash"),
    (ZoneFill::Hatched, "Lines"),
    (ZoneFill::None, "Edge only"),
];

pub const EDGES: [(ZoneEdge, &str); 2] = [(ZoneEdge::Solid, "Solid"), (ZoneEdge::Dashed, "Dashed")];

fn word<T: PartialEq>(words: &[(T, &'static str)], value: T) -> &'static str {
    let found = words.iter().find(|(one, _)| *one == value);
    found.map_or("", |(_, word)| word)
}

/// A zone and how many tracks are in it now.
#[derive(Clone)]
struct Line {
    zone: ZoneRow,
    inside: usize,
}

fn columns(unit: DistanceUnit, hand: &Hand) -> [Column<Line>; 6] {
    let hand = hand.clone();
    [
        Column::drawn("name", "Zone", |line: &Line, window, cx| {
            let color = tokens(window, cx).color(line.zone.tone.token());
            let name = div().min_w_0().truncate().child(line.zone.label.clone());
            Cell::element(row().min_w_0().gap(px(8.0)).child(dot(px(10.0), color)).child(name))
        })
        .share(px(144.0), 1.2)
        .sort(|line| line.zone.label.clone()),
        Column::new("tone", "Tone", |line: &Line| word(&TONES, line.zone.tone))
            .width(px(88.0))
            .sort(|line| word(&TONES, line.zone.tone))
            .stack(StackPlace::Secondary),
        Column::new("drawn", "Drawn", |line: &Line| {
            let edge = word(&EDGES, line.zone.edge).to_lowercase();
            format!("{}, {edge}", word(&FILLS, line.zone.fill))
        })
        .share(px(112.0), 1.0)
        .stack(StackPlace::Secondary),
        Column::new("area", "Area", move |line: &Line| format::area(line.zone.area(), unit))
            .width(px(104.0))
            .end()
            .sort(|line| line.zone.area())
            .stack(StackPlace::Secondary),
        Column::new("inside", "Tracks", |line: &Line| line.inside.to_string())
            .width(px(80.0))
            .end()
            .sort(|line| line.inside)
            .stack(StackPlace::Secondary),
        Column::new("shown", "Shown", move |line: &Line| {
            let id = line.zone.id.clone();
            let show = hand.hear(move |app, visible: &bool, _, cx| app.show_zone(&id, *visible, cx));
            let switch = Switch::new("shown", format!("Show {}", line.zone.label));
            Cell::element(switch.checked(line.zone.visible).on_change(show))
        })
        .width(px(80.0))
        .sort(|line| line.zone.visible),
    ]
}

fn actions(zone: &ZoneRow, hand: &Hand) -> Vec<RowAction> {
    let edited = zone.clone();
    let edit = hand.act(move |app, window, cx| app.asked = Some(Asked::zone(&edited, window, cx)));
    let (id, visible) = (zone.id.clone(), !zone.visible);
    let show = hand.act(move |app, _, cx| app.show_zone(&id, visible, cx));
    let show = match zone.visible {
        true => RowAction::new("Hide", show).icon(icons::EYE_OFF),
        false => RowAction::new("Show", show).icon(icons::EYE),
    };
    vec![RowAction::new("Edit", edit).icon(icons::PENCIL).inline(), show]
}

pub fn draw(app: &Harbor, hand: &Hand, cx: &App) -> ShellPage {
    let zones = app.zones.rows();
    let shown = zones.iter().filter(|zone| zone.visible).count();
    let header = PageHeader::new("header", "Zones").count(format!("{shown} of {} shown", zones.len()));
    let tracks = &app.live().tracks;
    let lines = zones.iter().map(|zone| Line {
        zone: zone.clone(),
        inside: tracks.iter().filter(|track| zone.holds(track.position)).count(),
    });
    let key = |line: &Line| SharedString::from(line.zone.id.clone());
    let acts = hand.clone();
    let columns = columns(app.settings().unit, hand);
    let table = Table::new("zones", "Zones", lines.collect::<Vec<_>>(), key, columns)
        .named(|line| line.zone.label.clone())
        .fill()
        .search_by(|line| {
            let zone = &line.zone;
            format!("{} {} {}", zone.label, zone.note, word(&TONES, zone.tone))
        })
        .opened(app.picked().cloned())
        .on_open(hand.hear(|app, line: &Line, _, _| app.pick(Some(line.zone.id.clone().into()))))
        .actions(move |line| actions(&line.zone, &acts))
        .empty("No zone matches.");
    let map = div().size_full().children(map::draw(app, false, hand, cx));
    let panes = SplitPane::new("zones-and-map", table, map)
        .default_share(0.6)
        .limits(0.35, 0.7);
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(panes))
}

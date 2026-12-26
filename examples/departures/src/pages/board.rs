//! One station's next departures, in the shell and on its own for a screen on the wall.

use gpui::{AnyElement, App, IntoElement, prelude::*, px};
use sokkel_gpui::dates::clock_time;
use sokkel_gpui::{
    Alert, AlertTicker, AlertTone, Button, ControlSize, Departure, DepartureBoard, DepartureBoardSize, Kiosk,
    LineBadge, PageHeader, ServiceNoticeKind, Zone, icons, now, zone,
};
use tidevann_shared::{Demo as _, MARK};

use crate::app::{Departures, Hand};
use crate::network::{Trip, departures, line_of, minute_of, notices, station_id};

fn departure(trip: Trip, zone: &Zone) -> Departure {
    let mut row = Departure::new(clock_time(trip.at, zone), trip.destination)
        .via(trip.via)
        .track(trip.track.to_string())
        .status(trip.status);
    if let Some(line) = line_of(trip.line) {
        row = row.line(LineBadge::new("line", line.code).hue(line.hue).name(line.name));
    }
    if let Some(expected) = trip.expected {
        row = row.expected(clock_time(expected, zone));
    }
    match trip.note {
        Some(note) => row.note(note),
        None => row,
    }
}

/// The station's board as the settings have it, and how many departures it lists.
fn board(app: &Departures, station: &'static str, cx: &App) -> (DepartureBoard, usize) {
    let (now, zone) = (now(cx), zone(cx));
    let trips = departures(station, minute_of(now), app.settings.rows, &zone);
    let count = trips.len();
    let board = DepartureBoard::new("board", trips.into_iter().map(|trip| departure(trip, &zone)))
        .clock(clock_time(now, &zone))
        .show_via(app.settings.via);
    let board = if app.settings.two_languages {
        board.subtitle("Avganger")
    } else {
        board
    };
    (board, count)
}

pub fn draw(app: &Departures, station: &'static str, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let (board, count) = board(app, station, cx);
    let wall = format!("stations/{}/wall", station_id(station));
    let show = Button::new("wall", "Show on a wall")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::MONITOR_PLAY)
        .on_click(hand.press(move |app, _, _| app.go(&wall)));
    let header = PageHeader::new("header", station)
        .count(format!("{count} next departures"))
        .action(show);
    [header.into_any_element(), board.into_any_element()]
}

/// The board large, the disruptions running along its foot.
pub fn wall(app: &Departures, station: &'static str, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let (zone, minute) = (zone(cx), minute_of(now(cx)));
    let troubles = notices(minute, &zone)
        .into_iter()
        .filter(|notice| notice.troubles(minute, &zone));
    let alerts = troubles.map(|notice| {
        let tone = match notice.kind {
            ServiceNoticeKind::Incident => AlertTone::Critical,
            _ => AlertTone::Warning,
        };
        Alert::new(notice.id, format!("{}: {}", notice.title, notice.body)).tone(tone)
    });
    let back = format!("stations/{}", station_id(station));
    let leave = Button::new("leave", "Leave the wall")
        .ghost()
        .size(ControlSize::Sm)
        .icon(icons::MINIMIZE_2)
        .on_click(hand.press(move |app, _, _| app.go(&back)));
    Kiosk::new("wall", format!("{station} station"))
        .mark(MARK.size(px(16.0)))
        .awake()
        .action(leave)
        .foot(AlertTicker::new("disruptions", "Disruptions", alerts))
        .child(board(app, station, cx).0.size(DepartureBoardSize::Lg))
}

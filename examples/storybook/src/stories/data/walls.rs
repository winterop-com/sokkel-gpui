use std::time::Duration;

use gpui::{prelude::*, px};
use sokkel_gpui::{
    Alert, AlertTicker, AlertTone, ControlSize, Countdown, CountdownShape, Departure, DepartureBoard,
    DepartureBoardSize, DepartureStatus, DepartureTone, KindColor, LineBadge, StatusTile, StatusWall, WallStatus, col,
    icons, row,
};

use super::{NOW, wide};
use crate::{Story, still};

const LATENCY: [f64; 14] = [
    38.0, 41.0, 40.0, 44.0, 39.0, 42.0, 47.0, 43.0, 41.0, 40.0, 45.0, 42.0, 39.0, 42.0,
];

fn sources() -> Vec<StatusTile> {
    let tile = StatusTile::new;
    vec![
        tile("api", "api", WallStatus::Up)
            .caption("Service")
            .icon(icons::SERVER)
            .value("42")
            .unit("ms")
            .detail("p95 over the last 5 minutes")
            .series(LATENCY)
            .series_label("Latency")
            .updated_at(Some(NOW - 12_000))
            .now(NOW),
        tile("queue", "Run queue", WallStatus::Degraded)
            .caption("Queue")
            .icon(icons::LIST_ORDERED)
            .value("1,204")
            .unit("waiting")
            .detail("sync-inventory holds six of eight workers, and the runs behind it wait longer than usual")
            .detail_lines(2)
            .series([3.0, 4.0, 4.0, 9.0, 14.0, 22.0, 40.0, 61.0, 80.0, 96.0])
            .updated_at(Some(NOW - 96_000))
            .now(NOW),
        tile("archive", "Archive", WallStatus::Down)
            .caption("Storage")
            .icon(icons::DATABASE)
            .value("0")
            .unit("of 3 copies")
            .detail("Refused the last 14 connections")
            .series([3.0, 3.0, 3.0, 3.0, 2.0, 2.0, 1.0, 0.0, 0.0, 0.0])
            .updated_at(Some(NOW - 1_260_000))
            .now(NOW),
        tile("larkspur", "larkspur", WallStatus::Unknown)
            .caption("Worker")
            .flag("Simulated")
            .detail("Not heard from since it was added")
            .updated_at(None)
            .now(NOW),
        tile("weather", "Weather feed", WallStatus::Up)
            .caption("Feed, one reading")
            .value("8.4")
            .unit("m/s")
            .series([8.4]),
        tile("bare", "webhook", WallStatus::Up),
    ]
}

fn pressed() -> Vec<StatusTile> {
    let tile = |id: &'static str, name: &'static str, status| StatusTile::new(id, name, status).value("4").unit("jobs");
    vec![
        tile("harbor", "harbor", WallStatus::Up).on_select(|_, _, _| {}),
        tile("juniper", "juniper", WallStatus::Down)
            .selected(true)
            .on_select(|_, _, _| {}),
        tile("open", "larkspur", WallStatus::Degraded).href("https://tidevann.example/larkspur"),
    ]
}

fn line(id: &'static str) -> LineBadge {
    let hue = match id {
        "H1" => KindColor::Blue,
        "H2" => KindColor::Green,
        "J4" => KindColor::Violet,
        "R10" => KindColor::Pink,
        _ => KindColor::Teal,
    };
    LineBadge::new(id, id).hue(hue).name(format!("Line {id}"))
}

/// A station's next departures at five to twelve: some on time, one of each trouble.
fn departures() -> Vec<Departure> {
    vec![
        Departure::new("11:59", "Larkspur")
            .line(line("H1"))
            .track("3")
            .operator("Tidevann")
            .via(["North quay", "Old town", "Hillcrest"]),
        Departure::new("12:00", "Riverside")
            .line(line("R10"))
            .track("1")
            .operator("Larkspur Rail")
            .operator_mark(px(20.0), |_, _| icons::SAILBOAT.size(px(20.0)))
            .via(["Juniper", "Mill bridge"]),
        Departure::new("12:05", "Airport")
            .line(line("H2"))
            .track("5")
            .status(DepartureStatus::Cancelled)
            .note("Cancelled between Juniper and the airport"),
        Departure::new("12:09", "Old town")
            .expected("12:16")
            .line(line("J4"))
            .track("4")
            .via(["Juniper", "Market"]),
        Departure::new("12:10", "Hillcrest")
            .line(line("H1"))
            .track("1")
            .status(DepartureStatus::Replaced)
            .note("A bus runs in its place from the station square"),
        Departure::new("12:12", "Airport")
            .line(line("X1"))
            .track("2")
            .status(DepartureStatus::Changed)
            .note("Leaves from track 2"),
        Departure::new("12:16", "Larkspur")
            .line(line("R10"))
            .track("5")
            .via(["Mill bridge"]),
        Departure::new("12:18", "Juniper")
            .line(line("J4"))
            .track("6")
            .via(["North quay", "Old town"]),
    ]
}

fn toned() -> Vec<Departure> {
    vec![
        Departure::new("11:59", "Larkspur")
            .line(line("H1"))
            .track("3")
            .tone(DepartureTone::Warning)
            .status_word("Boarding")
            .note("Boarding at the front of the train"),
        Departure::new("12:00", "Riverside")
            .line(line("R10"))
            .track("1")
            .via(["Juniper", "Mill bridge"]),
        Departure::new("12:04", "Airport")
            .expected("12:07")
            .line(line("X1"))
            .track("2")
            .tone(DepartureTone::Critical)
            .status_word("Last call")
            .note("Doors close in two minutes"),
    ]
}

fn alerts() -> Vec<Alert> {
    vec![
        Alert::new(
            "sync-failed",
            "sync-inventory failed for the third time tonight, and juniper waits for it",
        )
        .tone(AlertTone::Critical)
        .icon(icons::TRIANGLE_ALERT)
        .when("4 min"),
        Alert::new("slow", "nightly-export takes 18 min, six times its usual")
            .tone(AlertTone::Warning)
            .when("12 min"),
        Alert::new("schedule", "ada moved the juniper schedule to 02:00 UTC").when("31 min"),
        Alert::new("back", "larkspur's worker is back after 4 minutes")
            .tone(AlertTone::Good)
            .when("1 h"),
        Alert::new("done", "nightly-export finished in 3 min 12 s")
            .tone(AlertTone::Quiet)
            .when("2 h"),
    ]
}

fn ticker(id: &'static str) -> AlertTicker {
    AlertTicker::new(id, "Latest alerts", alerts()).paused(true)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("StatusWall", "Sources", (980.0, 470.0), |_, cx| {
            still(cx, |_, _| StatusWall::new("wall", "Sources", sources()))
        }),
        Story::new("StatusWall", "Pressed and sized", (980.0, 560.0), |_, cx| {
            still(cx, |window, cx| {
                col().w_full().gap(px(24.0)).children([
                    wide(
                        "a button, chosen, a link",
                        StatusWall::new("pressed", "Projects", pressed())
                            .size(ControlSize::Sm)
                            .fill(),
                        window,
                        cx,
                    ),
                    wide(
                        "two in a wide room",
                        StatusWall::new("two", "Two", sources().into_iter().skip(4)).size(ControlSize::Sm),
                        window,
                        cx,
                    ),
                    wide(
                        "sharing the row",
                        StatusWall::new("fill", "Filled", sources().into_iter().skip(4))
                            .size(ControlSize::Sm)
                            .fill(),
                        window,
                        cx,
                    ),
                ])
            })
        })
        .act("hover", |s| s.hover("harbor Up"))
        .act("focus", |s| s.keys("tab"))
        .act("focus_link", |s| s.keys("tab tab tab")),
        Story::new("DepartureBoard", "Morning", (980.0, 860.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        DepartureBoard::new("wide", departures())
                            .subtitle("Avganger")
                            .clock("11:55"),
                    )
                    .child(
                        row()
                            .items_start()
                            .gap(px(16.0))
                            .child(
                                col().w(px(390.0)).child(
                                    DepartureBoard::new("narrow", departures().into_iter().take(6)).clock("11:55"),
                                ),
                            )
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(16.0))
                                    .child(DepartureBoard::new("empty", []).clock("11:55"))
                                    .child(DepartureBoard::new("toned", toned()).clock("11:55").show_via(false)),
                            ),
                    )
            })
        }),
        Story::new("DepartureBoard", "Own words", (980.0, 520.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        DepartureBoard::new("wide", departures().into_iter().take(3))
                            .title("From the north pier")
                            .track_word("Berth"),
                    )
                    .child(
                        DepartureBoard::new("bare", departures().into_iter().take(2))
                            .title("From the south pier")
                            .track_word(""),
                    )
                    .child(
                        DepartureBoard::new("none", [])
                            .title("From the fuel dock")
                            .empty_word("Nothing before noon"),
                    )
            })
        }),
        Story::new("DepartureBoard", "On a wall", (980.0, 720.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        DepartureBoard::new("large", departures().into_iter().skip(2).take(4))
                            .subtitle("Avganger")
                            .clock("11:55")
                            .size(DepartureBoardSize::Lg),
                    )
                    .child(
                        col().h(px(260.0)).child(
                            DepartureBoard::new("fitted", departures())
                                .clock("11:55")
                                .fit()
                                .more(12),
                        ),
                    )
            })
        }),
        Story::new("AlertTicker", "Strips", (720.0, 480.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .w_full()
                    .gap(px(24.0))
                    .child(wide("critical", ticker("critical"), window, cx))
                    .child(wide("warning", ticker("warning").index(1), window, cx))
                    .child(wide("info", ticker("info").index(2), window, cx))
                    .child(wide("good", ticker("good").index(3), window, cx))
                    .child(wide("quiet", ticker("quiet").index(4), window, cx))
                    .child(wide(
                        "one, a button",
                        AlertTicker::new("one", "Latest alert", alerts().into_iter().take(1)).on_select(|_, _, _| {}),
                        window,
                        cx,
                    ))
                    .child(wide("none", AlertTicker::new("none", "Latest alerts", []), window, cx))
            })
        })
        .act("focus", |s| s.keys("tab")),
        Story::new("AlertTicker", "Moving", (560.0, 72.0), |_, cx| {
            still(cx, |_, _| AlertTicker::new("moving", "Latest alerts", alerts()))
        })
        .light_only()
        .act("next", |s| {
            s.advance(Duration::from_millis(5100));
            s.advance(Duration::from_millis(400));
        })
        .act("held", |s| {
            s.move_to(gpui::point(px(200.0), px(36.0)));
            s.advance(Duration::from_secs(12));
        }),
        Story::new("Countdown", "Bars and rings", (560.0, 400.0), |_, cx| {
            still(cx, |window, cx| {
                let start = NOW - 60_000;
                let at = |id: &'static str, left: i64| {
                    Countdown::new(id, start, start + 300_000).now(start + 300_000 - left)
                };
                col()
                    .w_full()
                    .gap(px(24.0))
                    .child(wide("bar", at("bar", 212_400).label("Code expires in"), window, cx))
                    .child(wide("critical", at("late", 8_200).label("Code expires in"), window, cx))
                    .child(wide("ended", at("over", 0).label("Code expires in"), window, cx))
                    .child(wide("no label", at("bare", 90_000), window, cx))
                    .child(wide(
                        "rings",
                        row().gap(px(24.0)).children([
                            at("ring", 212_400).label("Hold").shape(CountdownShape::Ring),
                            at("ring-late", 8_200).label("Hold").shape(CountdownShape::Ring),
                            at("ring-over", 0).shape(CountdownShape::Ring),
                        ]),
                        window,
                        cx,
                    ))
                    .child(wide(
                        "hours",
                        Countdown::new("long", NOW, NOW + 7_200_000)
                            .now(NOW + 900_000)
                            .label("Maintenance starts in"),
                        window,
                        cx,
                    ))
            })
        }),
    ]
}

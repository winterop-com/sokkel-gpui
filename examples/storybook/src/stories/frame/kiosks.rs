use gpui::{AnyView, App, Context, IntoElement, Render, RenderOnce, Window, div, prelude::*};
use sokkel_gpui::{
    Alert, AlertTicker, AlertTone, Badge, Button, Callout, Chip, ControlSize, Countdown, Empty, Freshness, Icon,
    IconButton, Kiosk, KioskAsideWidth, KioskScale, LineBadge, MetaLine, Meter, PersonAvatar, Presence, ProgressBar,
    Stat, StatusTile, StatusWall, TextExt, TextRole, WallStatus, col, icons, row, tokens, zoomed,
};

use crate::{Story, still};

/// 2026-12-03 14:30 UTC.
const NOW: i64 = 1_796_308_200_000;

type Reading = (
    &'static str,
    Option<Icon>,
    WallStatus,
    &'static str,
    &'static [f64],
    Option<i64>,
);

const SOURCES: [Reading; 8] = [
    (
        "Earthquakes",
        Some(icons::ACTIVITY),
        WallStatus::Up,
        "182",
        &[
            190.0, 176.0, 204.0, 181.0, 172.0, 188.0, 195.0, 179.0, 184.0, 170.0, 191.0, 182.0,
        ],
        Some(2),
    ),
    (
        "Vessels",
        Some(icons::SHIP),
        WallStatus::Up,
        "96",
        &[88.0, 92.0, 101.0, 97.0, 90.0, 94.0, 99.0, 103.0, 95.0, 91.0, 98.0, 96.0],
        Some(1),
    ),
    (
        "Flights",
        Some(icons::PLANE),
        WallStatus::Degraded,
        "1,240",
        &[
            210.0, 224.0, 218.0, 240.0, 390.0, 620.0, 810.0, 990.0, 1180.0, 1090.0, 1310.0, 1240.0,
        ],
        Some(48),
    ),
    (
        "Satellites",
        Some(icons::SATELLITE),
        WallStatus::Up,
        "340",
        &[
            320.0, 335.0, 362.0, 348.0, 330.0, 341.0, 356.0, 338.0, 329.0, 344.0, 351.0, 340.0,
        ],
        Some(4),
    ),
    (
        "Weather warnings",
        Some(icons::CLOUD_LIGHTNING),
        WallStatus::Down,
        "",
        &[
            410.0, 432.0, 398.0, 455.0, 470.0, 620.0, 900.0, 1400.0, 2800.0, 5000.0, 5000.0, 5000.0,
        ],
        Some(540),
    ),
    ("Tide gauges", Some(icons::WAVES), WallStatus::Unknown, "", &[], None),
    (
        "api",
        None,
        WallStatus::Up,
        "41",
        &[38.0, 44.0, 40.0, 39.0, 47.0, 42.0, 36.0, 41.0, 45.0, 40.0, 43.0, 41.0],
        Some(1),
    ),
    (
        "worker",
        None,
        WallStatus::Up,
        "67",
        &[70.0, 64.0, 72.0, 69.0, 61.0, 66.0, 74.0, 68.0, 63.0, 71.0, 65.0, 67.0],
        Some(3),
    ),
];

fn sources() -> impl Iterator<Item = StatusTile> {
    SOURCES.into_iter().map(|(name, icon, status, value, series, lag)| {
        let tile = StatusTile::new(name, name, status)
            .caption(if icon.is_some() { "Feed" } else { "Service" })
            .icon(icon)
            .series(series.iter().copied())
            .updated_at(lag.map(|lag| NOW - lag * 1000))
            .now(NOW);
        let tile = match value {
            "" => tile,
            value => tile.value(value).unit("ms"),
        };
        match name {
            "Vessels" | "Satellites" => tile.flag("Simulated"),
            _ => tile,
        }
    })
}

fn alerts() -> [Alert; 3] {
    [
        Alert::new("weather", "Weather warnings stopped answering at feeds.example.org")
            .tone(AlertTone::Critical)
            .when("14:21"),
        Alert::new("flights", "Flights answers in 1.2 s, six times its usual")
            .tone(AlertTone::Warning)
            .when("14:12"),
        Alert::new("vessels", "Vessels is back after 4 minutes")
            .tone(AlertTone::Good)
            .when("13:48"),
    ]
}

/// What stands on the stage here, where an app puts its map. A part of its own, so it is drawn at
/// the size the kiosk's scale gives it.
#[derive(IntoElement)]
struct Map;

impl RenderOnce for Map {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .size_full()
            .items_center()
            .justify_center()
            .bg(t.color("panel-ground"))
            .border_1()
            .border_color(t.color("border"))
            .rounded(t.radius("surface"))
            .text_role(&t, TextRole::Body)
            .text_color(t.color("muted-foreground"))
            .child("The stage: a map fills it")
    }
}

#[derive(IntoElement)]
struct Mark;

impl RenderOnce for Mark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        icons::SAILBOAT.size(tokens(window, cx).px(24.0))
    }
}

fn operations(window: &Window, cx: &App) -> Kiosk {
    let t = tokens(window, cx);
    let count = |status| SOURCES.iter().filter(|source| source.2 == status).count().to_string();
    Kiosk::new("wall", "Tidevann operations")
        .label("Operations wall")
        .mark(Mark)
        .clock("14:30:00")
        .action(IconButton::new("full", icons::MAXIMIZE_2, "Full screen"))
        .action(IconButton::new("leave", icons::X, "Leave the wall"))
        .figures([
            Stat::new("up", "Sources up", count(WallStatus::Up)).dot(t.color("good")),
            Stat::new("degraded", "Degraded", count(WallStatus::Degraded)).dot(t.color("warning")),
            Stat::new("down", "Down", count(WallStatus::Down))
                .dot(t.color("critical"))
                .emphasis(),
            Stat::new("vessels", "Vessels", "312").note("in view"),
            Stat::new("flights", "Flights", "1,204").note("in the air"),
            Stat::new("alerts", "Alerts", "5").note("last hour"),
        ])
        .aside(StatusWall::new("sources", "Sources", sources()).size(ControlSize::Sm))
        .aside_width(KioskAsideWidth::Lg)
        .foot(AlertTicker::new("alerts", "Alerts", alerts()).paused(true))
        .child(Map)
}

/// Small parts an app puts in a kiosk, as large as the kiosk draws them.
#[derive(IntoElement)]
struct Small(&'static str);

impl RenderOnce for Small {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = |name: &str| format!("{} {name}", self.0);
        let line = || row().gap(t.px(12.0));
        col()
            .w(t.px(280.0))
            .flex_none()
            .gap(t.px(12.0))
            .child(
                line()
                    .child(Button::new(id("save"), "Save").icon(icons::CHECK))
                    .child(Button::new(id("back"), "Back").outline().size(ControlSize::Sm))
                    .child(IconButton::new(id("leave"), icons::X, "Leave")),
            )
            .child(
                line()
                    .child(Chip::new(id("harbor"), "Harbor"))
                    .child(Badge::new(id("feed"), "Feed").icon(icons::ACTIVITY))
                    .child(LineBadge::new(id("line"), "H1").name("Harbor line")),
            )
            .child(
                line()
                    .child(PersonAvatar::new("Ada Byron").presence(Presence::Active))
                    .child(MetaLine::new().item("juniper").item("3 jobs"))
                    .child(Freshness::new(id("fresh"), NOW - 48_000).now(NOW)),
            )
            .child(Callout::new(id("late"), "The feed is late"))
            .child(Meter::new(id("disk"), 64.0).label("Disk"))
            .child(ProgressBar::new(id("sync"), 0.4).label("Sync"))
            .child(Countdown::new(id("left"), NOW - 60_000, NOW + 60_000).now(NOW))
            .child(Empty::new(id("none"), "No alerts").icon(icons::BELL))
    }
}

/// A view that is the whole window, as a wall is.
struct Whole(fn(&Window, &App) -> Kiosk);

impl Render for Whole {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child((self.0)(window, cx))
    }
}

fn whole(cx: &mut App, draw: fn(&Window, &App) -> Kiosk) -> AnyView {
    cx.new(|_| Whole(draw)).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Kiosk", "Frame", (980.0, 480.0), |_, cx| {
            whole(cx, |_, _| {
                Kiosk::new("wall", "Tidevann")
                    .label("Wall")
                    .mark(Mark)
                    .clock("14:30")
                    .child(Map)
            })
        })
        .light_only(),
        Story::new("Kiosk", "Wall", (1280.0, 800.0), |_, cx| whole(cx, operations)),
        Story::new("Kiosk", "Narrow", (390.0, 844.0), |_, cx| whole(cx, operations))
            .phone()
            .light_only()
            .act("end", |stage| {
                stage.activate();
                stage.keys("end");
            }),
        Story::new("Kiosk", "Its own row", (1280.0, 640.0), |_, cx| {
            whole(cx, |window, cx| {
                let t = tokens(window, cx);
                let row = row()
                    .items_stretch()
                    .gap(t.px(12.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            StatusWall::new("row", "Sources", sources().take(4))
                                .size(ControlSize::Sm)
                                .fill(),
                        ),
                    )
                    .child(
                        // a tile fills its cell
                        div()
                            .flex()
                            .flex_none()
                            .w(t.px(200.0))
                            .child(Stat::new("vessels", "Vessels", "312").note("in view").tile()),
                    );
                Kiosk::new("wall", "Tidevann operations")
                    .mark(Mark)
                    .clock("14:30:00")
                    .figures_row(row)
                    .child(Map)
            })
        }),
        Story::new("Kiosk", "Short room", (1280.0, 420.0), |_, cx| whole(cx, operations))
            .light_only()
            .act("end", |stage| {
                stage.activate();
                stage.keys("end");
            }),
        Story::new("Kiosk", "Room", (1920.0, 1080.0), |_, cx| {
            whole(cx, |window, cx| operations(window, cx).scale(KioskScale::Room))
        }),
        Story::new("Kiosk", "Small parts and twice as large", (940.0, 860.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .items_start()
                    .gap(gpui::px(32.0))
                    .child(Small("page"))
                    .child(zoomed(2.0, Small("room")))
            })
        })
        .light_only(),
    ]
}

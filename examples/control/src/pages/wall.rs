//! The wall: the map large, every source's status as a tile beside it, the counts over it and the
//! alerts along the foot, with no rail and no top bar, for a screen nobody sits at. Its camera goes
//! from one region of interest to the next by itself.

use std::collections::BTreeSet;

use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Alert, AlertTicker, Button, Chip, ControlSize, Kiosk, KioskAsideWidth, Stat, StatusTile, StatusWall, WallStatus,
    icons, now, numbers, tokens,
};
use sokkel_gpui_maps::{MapBounds, MapControls, MapCorner, MapOverlay, MapState};
use sokkel_gpui_tracking::{CheckStatus, IncidentKind, SourceMode};
use tidevann_shared::MARK;

use crate::app::{Control, Hand};
use crate::map;
use crate::picture::{Picture, box_round};
use crate::site::{Site, alert_key};
use crate::sources::about;
use crate::words::{alert_text, alert_tones, latencies, source_note};

/// How many of the last alerts run along the foot while none is open.
const LAST_ALERTS: usize = 5;

/// One place the wall's camera stops at.
#[derive(Clone, Debug, PartialEq)]
struct Region {
    name: SharedString,
    bounds: MapBounds,
}

impl Region {
    fn new(name: impl Into<SharedString>, bounds: MapBounds) -> Self {
        Self {
            name: name.into(),
            bounds,
        }
    }
}

/// The places the camera goes round: the world, the coast the tracks are on, and wherever the
/// gravest things are now.
fn regions(picture: &Picture) -> Vec<Region> {
    let incidents = || picture.incidents.iter();
    let quakes = incidents().filter(|held| held.incident.kind == IncidentKind::Earthquake);
    let magnitude = |held: &&_| {
        let held: &crate::picture::Held = held;
        held.incident.magnitude.unwrap_or(0.0)
    };
    // of two as strong, the first
    let strongest = quakes.rev().max_by(|a, b| magnitude(a).total_cmp(&magnitude(b)));
    let station = picture
        .satellites
        .iter()
        .find(|track| track.affiliation == sokkel_gpui::TrackAffiliation::Friend);
    let disaster = incidents().find(|held| held.key.starts_with("disasters:"));
    let round = |held: &crate::picture::Held, reach| {
        Region::new(held.incident.label.clone(), box_round(held.incident.position, reach))
    };
    [
        Some(Region::new("The world", [-140.0, -50.0, 160.0, 72.0])),
        Some(Region::new("The coast", [-3.0, 55.5, 15.0, 65.5])),
        strongest.map(|held| round(held, 14.0)),
        station.map(|track| Region::new("Under the station", box_round(track.position, 22.0))),
        disaster.map(|held| round(held, 12.0)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The wall's map on its round.
pub struct Round {
    map: Entity<MapState>,
    stop: usize,
    /// Worked out as the camera moves on, not as the picture moves under it.
    region: Region,
    /// When it came to its stop.
    since: i64,
}

fn moves(site: &Site) -> bool {
    site.options.cycle && site.playhead().is_none()
}

impl Round {
    fn begin(site: &Entity<Site>, cx: &mut Context<Control>) -> Self {
        let now = now(cx);
        let site = site.read(cx);
        let region = regions(site.picture()).swap_remove(0);
        let state = match moves(site) {
            true => MapState::new(),
            false => MapState::at((50.0, 8.0), 1.6),
        };
        let state = if site.options.globe { state.as_globe() } else { state };
        Self {
            map: map::open(state, cx),
            stop: 0,
            region,
            since: now,
        }
    }

    /// Moves on to the next region once the camera has stood its time on this one.
    pub fn go_on(&mut self, site: &Site, now: i64) {
        if !moves(site) {
            self.since = now;
        } else if now - self.since >= i64::from(site.options.dwell) * 1000 {
            self.stop += 1;
            self.since = now;
            let mut regions = regions(site.picture());
            self.region = regions.swap_remove(self.stop % regions.len());
        }
    }
}

impl Control {
    /// The region the wall's camera stands on, while it goes round by itself.
    pub fn region(&self, cx: &App) -> Option<&SharedString> {
        let round = self.wall.as_ref().filter(|_| moves(self.site.read(cx)))?;
        Some(&round.region.name)
    }
}

/// Opens the wall's map as its page comes, and has it follow the site.
pub fn open(app: &mut Control, cx: &mut Context<Control>) {
    if app.wall.is_none() {
        app.wall = Some(Round::begin(&app.site, cx));
    }
    let Some(round) = &app.wall else { return };
    app.follow_selection(&round.map, cx);
    let site = app.site.read(cx);
    let (globe, bounds) = (site.options.globe, moves(site).then_some(round.region.bounds));
    round.map.update(cx, |map, cx| {
        map.set_globe(globe, cx);
        // one that stands still stays where it is
        if bounds.is_some() {
            map.set_bounds(bounds, cx);
        }
    });
}

fn tiles(site: &Site, hand: &Hand, cx: &App) -> StatusWall {
    let tiles = site.sources(cx).into_iter().map(|source| {
        let status = match source.status() {
            CheckStatus::Up => WallStatus::Up,
            CheckStatus::Degraded => WallStatus::Degraded,
            CheckStatus::Down => WallStatus::Down,
            CheckStatus::Unknown => WallStatus::Unknown,
        };
        let key = SharedString::from(format!("{}:", source.id));
        let selected = site.selected.as_ref() == Some(&key);
        let latencies = latencies(source);
        let mut tile = StatusTile::new(source.id.clone(), source.label.clone(), status)
            .icon(about(&source.id).map(|about| about.icon))
            .selected(selected)
            .on_select(hand.press(move |app, _, cx| app.select(Some(key.clone()), cx)));
        if let Some(last) = latencies.last() {
            tile = tile.value(numbers::number(last.round(), cx)).unit("ms");
        }
        if let Some(note) = source_note(source, cx) {
            tile = tile.detail(note);
        }
        if source.mode == SourceMode::Simulated {
            tile = tile.flag("Simulated");
        }
        tile.series(latencies)
            .series_label(format!("{}, latency over the last reads", source.label))
    });
    StatusWall::new("sources", "Sources", tiles).size(ControlSize::Sm)
}

pub fn draw(app: &Control, hand: &Hand, window: &mut Window, cx: &App) -> Kiosk {
    let t = tokens(window, cx);
    let site = app.site.read(cx);
    let (counts, open) = (site.picture().counts, site.open_alerts(cx));
    let sources = site.sources(cx);
    let up = sources.iter().filter(|source| source.status() == CheckStatus::Up);
    let on = sources.iter().filter(|source| source.enabled).count();
    let figure = |id: &'static str, label: &'static str, count: usize, color: &str| {
        Stat::new(id, label, numbers::number(count as f64, cx))
            .large()
            .dot(t.color(color))
    };
    let figures = [
        figure("vessels", "Vessels", counts.vessels, "track-neutral"),
        figure("aircraft", "Aircraft", counts.aircraft, "chart-4"),
        figure("satellites", "Satellites", counts.satellites, "track-friend"),
        figure("incidents", "Incidents", counts.incidents, "warning"),
        figure("alerts", "Open alerts", open.len(), "critical"),
        figure("up", "Sources up", up.count(), "good").unit(format!("of {on}")),
    ];
    let told = if open.is_empty() {
        site.alerts(cx).into_iter().take(LAST_ALERTS).collect()
    } else {
        open
    };
    let alerts = told.into_iter().map(|alert| {
        Alert::new(alert_key(alert), alert_text(alert, cx))
            .tone(alert_tones(alert.change.to).0)
            .when(site.clock(alert.change.at, cx))
    });
    let console = Button::new("console", "Console")
        .ghost()
        .size(ControlSize::Sm)
        .icon(icons::LAYOUT_DASHBOARD)
        .on_click(hand.press(|app, _, _| app.frame.go("operator")));
    let wall = Kiosk::new("wall", "Control site")
        .label("Control wall")
        .awake()
        .mark(MARK.size(px(16.0)))
        .clock(site.clock(site.at(), cx))
        .action(console)
        .figures(figures)
        .aside_width(KioskAsideWidth::Lg)
        .aside(tiles(site, hand, cx))
        .foot(AlertTicker::new("alerts", "Alerts", alerts));
    let Some(round) = &app.wall else { return wall };
    let map =
        map::draw(&round.map, site.picture(), &site.options, false, &BTreeSet::new()).controls(MapControls::none());
    wall.child(match app.region(cx) {
        Some(region) => map.with(MapOverlay::new(MapCorner::TopLeft, Chip::new("region", region.clone()))),
        None => map,
    })
}

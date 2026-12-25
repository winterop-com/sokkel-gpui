//! The operator's map: every layer, the map's tools and the last hour to play back along its foot,
//! and beside it the pick, the roster, the incidents, the alerts to acknowledge and the layers.

use gpui::{AnyElement, App, Context, Div, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    ActivityItem, ActivityList, Button, Cell, Chip, Column, ControlSize, DescriptionList, Empty, Fact, PaneTab,
    PanelSection, SidePanel, StackPlace, Switch, Table, TextLink, TrackCard, TrackKind, TrackRoster, col, icons, now,
    numbers,
};
use sokkel_gpui_maps::{
    CoordinateFormat, Hemispheres, LegendEntry, LegendShape, MapCompass, MapControls, MapCoordinates, MapCorner,
    MapLegend, MapState, format_coordinates,
};
use sokkel_gpui_media::PlaybackTimeline;
use sokkel_gpui_tracking::{AltitudeBand, Incident, IncidentSeverity, Position, SourceState, Track};

use crate::app::{Control, Hand};
use crate::map::{self, LAYERS, Layer, band_color};
use crate::picture::{Held, Mover, Picked, band_key, facts_of, motion_of, name_of};
use crate::site::{SPAN, Site, alert_key};
use crate::words::{alert_text, alert_tones, mode_word, source_note, status_key};

/// How many bars the timeline's strip of alerts has.
const BINS: usize = 60;

/// The most rows the roster lists.
const MOST_TRACKS: usize = 400;

/// Opens the operator's map as its page comes, and has it show what is selected.
pub fn open(app: &mut Control, cx: &mut Context<Control>) {
    if app.map.is_none() {
        app.map = Some(map::open(MapState::at((59.0, 6.0), 3.4), cx));
    }
    if let Some(map) = &app.map {
        app.follow_selection(map, cx);
    }
}

fn band_name(band: AltitudeBand) -> &'static str {
    match band {
        AltitudeBand::Ground => "On the ground",
        AltitudeBand::Low => "Below 10,000 ft",
        AltitudeBand::Medium => "10,000 to 25,000 ft",
        AltitudeBand::High => "Above 25,000 ft",
    }
}

pub fn draw(app: &Control, hand: &Hand, cx: &App) -> Div {
    let page = col().size_full().min_h_0();
    let Some(state) = &app.map else { return page };
    let site = app.site.read(cx);
    let (picture, options) = (site.picture(), &site.options);
    let flying = |band| {
        let of = |track: &&sokkel_gpui_maps::Track| track.band.as_deref() == Some(band_key(band));
        picture.flights.iter().filter(of).count()
    };
    let legend = MapLegend::new()
        .title("Altitude")
        .entries(AltitudeBand::ALL.map(|band| LegendEntry::new(band_name(band), band_color(band))))
        .counts(AltitudeBand::ALL.map(flying))
        .shape(LegendShape::Point)
        .width(px(192.0))
        .corner(MapCorner::BottomRight);
    let map = map::draw(state, picture, options, options.labels, &app.hidden)
        .controls(MapControls {
            fit: false,
            globe: true,
            ..MapControls::default()
        })
        .with(MapCompass::new())
        .with(MapCoordinates::new().scale(true))
        .with(legend);
    page.child(div().flex_1().min_h_0().child(map))
        .child(div().flex_none().child(timeline(site, hand, cx)))
}

/// The last hour, a bar for each minute with an alert in it.
fn timeline(site: &Site, hand: &Hand, cx: &App) -> PlaybackTimeline {
    let now = now(cx);
    let from = now - SPAN;
    let mut bars = [0.0; BINS];
    for alert in site.alerts(cx) {
        let bar = (alert.change.at - from) * BINS as i64 / SPAN;
        if let Some(bar) = usize::try_from(bar).ok().and_then(|bar| bars.get_mut(bar)) {
            *bar += 1.0;
        }
    }
    PlaybackTimeline::new("timeline", from, now)
        .label("Control site")
        .value(site.playhead())
        .rate(60.0)
        .activity(bars)
        .zone(site.zone(cx))
        .on_change(hand.hear(|app, at: &Option<i64>, _, cx| {
            app.site.update(cx, |site, cx| site.play(*at, cx));
        }))
}

/// A fact, or the mark of one that is not known.
fn told(term: &'static str, value: Option<impl Into<SharedString>>) -> Fact {
    match value {
        Some(value) => Fact::new(term, value),
        None => Fact::missing(term),
    }
}

fn severity(severity: IncidentSeverity, cx: &App) -> Chip {
    let key = match severity {
        IncidentSeverity::Extreme => "extreme",
        IncidentSeverity::Severe => "severe",
        IncidentSeverity::Moderate => "moderate",
        IncidentSeverity::Minor => "minor",
        IncidentSeverity::Unknown => "unknown",
    };
    Chip::status("severity", key, cx).label(severity.name(cx)).no_dot()
}

fn coordinates(at: Position, cx: &App) -> String {
    format_coordinates(at, CoordinateFormat::default(), &Hemispheres::said(cx))
}

/// How a source stands, picked by its tile on a wall.
fn source_detail(site: &Site, source: &SourceState, hand: &Hand, cx: &App) -> PanelSection {
    let address = format!("sources/{}", source.id);
    let open = Button::new("open", "Open")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, _| app.frame.go(&address)));
    let facts = DescriptionList::new([
        Fact::element("Status", Chip::status("status", status_key(source.status()), cx)),
        Fact::new("Read", mode_word(source.mode)),
        told("Note", source_note(source, cx)),
        told("Last read", source.read_at.map(|at| site.clock(at, cx))),
    ]);
    PanelSection::new(source.label.clone())
        .action(open)
        .last(true)
        .child(facts.small())
}

fn incident_detail(site: &Site, incident: &Incident, cx: &App) -> PanelSection {
    let report = match &incident.url {
        Some(url) => Fact::element("Report", TextLink::new("report", "Open").external(url.clone())),
        None => Fact::missing("Report"),
    };
    let facts = DescriptionList::new([
        Fact::new("Kind", incident.kind.name(cx)),
        Fact::element("Severity", severity(incident.severity, cx)),
        told("Magnitude", incident.magnitude.map(|size| numbers::to_fixed(size, 1))).numeric(),
        Fact::new("Since", site.clock(incident.at, cx)),
        told("Until", incident.until.map(|until| site.clock(until, cx))),
        Fact::new("Position", coordinates(incident.position, cx)).code(),
        told("Source", incident.source.clone()).code(),
        report,
    ]);
    PanelSection::new(incident.label.clone())
        .last(true)
        .child(facts.small())
}

fn track_detail(track: &Track, mover: Mover, key: &str, site: &Site, cx: &App) -> PanelSection {
    // a radar and a host stand in no roster
    let state = match mover {
        Mover::Aircraft => Some("Aircraft"),
        Mover::Satellite => Some("Satellite"),
        Mover::Vessel if track.kind != TrackKind::Sensor => Some("Vessel"),
        Mover::Vessel | Mover::Host => None,
    };
    let (name, kind) = match state {
        Some(_) => (name_of(track), track.kind),
        None => (track.label.clone().unwrap_or(track.id.clone()), TrackKind::Other),
    };
    let motion = motion_of(track, mover, cx);
    let card = TrackCard::new(
        SharedString::from(key.to_owned()),
        name.clone(),
        kind,
        track.affiliation,
    )
    .code(track.id.clone())
    .heading(track.heading.map(|heading| heading as f32))
    .states(state)
    .detail((!motion.is_empty()).then(|| motion.into()))
    .updated_at(track.updated_at)
    .now(site.at());
    let facts = [
        Fact::new("Position", coordinates(track.position, cx)).code(),
        told("Read from", track.source.clone()).code(),
    ];
    let more = facts_of(track)
        .into_iter()
        .map(|(term, value)| Fact::new(term, value).code());
    PanelSection::new(name)
        .last(true)
        .child(card)
        .child(DescriptionList::new(facts.into_iter().chain(more)).small())
}

/// What is selected, in full: a track's card and values, an incident's facts, or a source's standing.
fn detail(site: &Site, hand: &Hand, cx: &App) -> AnyElement {
    let nothing = || {
        Empty::new("nothing", "Nothing picked")
            .description("Pick a track on the map or in the roster, or an incident. Every window shows the same pick.")
            .into_any_element()
    };
    let Some(key) = &site.selected else { return nothing() };
    if let Some(source) = key.strip_suffix(':').and_then(|id| site.source(id, cx)) {
        return source_detail(site, source, hand, cx).into_any_element();
    }
    match site.picture().pick(key) {
        Some(Picked::Incident(incident)) => incident_detail(site, incident, cx).into_any_element(),
        Some(Picked::Track { track, mover }) => track_detail(track, mover, key, site, cx).into_any_element(),
        None => nothing(),
    }
}

/// A list that fills the panel, whose rows scroll under its heads.
fn filling(list: impl IntoElement) -> Div {
    col().size_full().min_h_0().child(list)
}

fn incidents(site: &Site, hand: &Hand, cx: &App) -> Div {
    let holding = site.picture().incidents.iter();
    let rows: Vec<_> = holding
        .map(|held| (held.clone(), site.clock(held.incident.at, cx)))
        .collect();
    let columns = [
        Column::new("what", "Incident", |(held, _): &(Held, String)| {
            held.incident.label.clone()
        })
        .share(px(160.0), 1.0),
        Column::drawn("severity", "Severity", |(held, _): &(Held, String), _, cx| {
            Cell::element(severity(held.incident.severity, cx))
        })
        .width(px(112.0))
        .stack(StackPlace::End),
        Column::new("at", "Since", |(_, since): &(Held, String)| since.clone())
            .width(px(112.0))
            .stack(StackPlace::Secondary),
    ];
    let pick = hand.hear(|app, (held, _): &(Held, String), _, cx| app.pick(held.key.clone(), cx));
    filling(
        Table::new("incidents", "Incidents", rows, |(held, _)| held.key.clone(), columns)
            .unframed()
            .fill()
            .bar(false)
            .opened(site.selected.clone())
            .on_open(pick)
            .empty("No incident holds."),
    )
}

fn alerts(site: &Site, hand: &Hand, cx: &App) -> ActivityList {
    let items = site.alerts(cx).into_iter().map(|alert| {
        let open = !site.is_acknowledged(alert);
        let item = ActivityItem::new(alert_key(alert), alert_text(alert, cx), site.clock(alert.change.at, cx))
            .tone(alert_tones(alert.change.to).1)
            .unread(open);
        match open {
            // the list says it is read as the button is pressed, which acknowledges it
            true => item.action("Acknowledge", |_, _, _| {}),
            false => item,
        }
    });
    ActivityList::new("alerts", items)
        .title("Alerts")
        .read_all_label("Acknowledge all")
        .empty("No alerts. One is raised when a source changes status.")
        .on_read(hand.hear(|app, key: &SharedString, _, cx| {
            app.site.update(cx, |site, cx| site.acknowledge([key.clone()], cx));
        }))
        .on_read_all(hand.act(|app, _, cx| app.site.update(cx, |site, cx| site.acknowledge_all(cx))))
}

fn layers(app: &Control, hand: &Hand) -> Div {
    let rows = LAYERS.map(|layer| (layer, !app.hidden.contains(layer.id))).to_vec();
    let hand = hand.clone();
    let columns = [
        Column::new("layer", "Layer", |(layer, _): &(Layer, bool)| layer.name).share(px(128.0), 1.0),
        Column::new("holds", "Holds", |(layer, _): &(Layer, bool)| layer.holds)
            .share(px(160.0), 1.4)
            .stack(StackPlace::Secondary),
        Column::drawn("shown", "Shown", move |(layer, shown): &(Layer, bool), _, _| {
            let id = layer.id;
            let show = hand.hear(move |app, shown: &bool, _, _| {
                if *shown {
                    app.hidden.remove(id);
                } else {
                    app.hidden.insert(id);
                }
            });
            let switch = Switch::new("shown", format!("Show {}", layer.name));
            Cell::element(switch.checked(*shown).on_change(show))
        })
        .width(px(80.0))
        .stack(StackPlace::End),
    ];
    filling(
        Table::new("layers", "Layers", rows, |(layer, _)| layer.id.into(), columns)
            .unframed()
            .fill()
            .bar(false),
    )
}

pub fn panel(app: &Control, hand: &Hand, cx: &App) -> SidePanel {
    let site = app.site.read(cx);
    let open = site.open_alerts(cx).len();
    let tab = |id: &'static str, label: SharedString, icon, content: &dyn Fn() -> AnyElement| {
        let tab = PaneTab::new(id, label).icon(icon);
        // the others are built once they are looked at
        if app.tab == id { tab.content(content()) } else { tab }
    };
    let roster = || {
        let tracks = site.picture().roster.iter().take(MOST_TRACKS).cloned();
        TrackRoster::new("roster", "Tracks", tracks)
            .unframed()
            .now(now(cx))
            .selected(site.selected.clone())
            .on_select(hand.hear(|app, id: &SharedString, _, cx| app.pick(id.clone(), cx)))
    };
    let tabs = [
        tab("pick", "Pick".into(), icons::CROSSHAIR, &|| detail(site, hand, cx)),
        tab("roster", "Tracks".into(), icons::LIST, &|| roster().into_any_element()),
        tab("incidents", "Incidents".into(), icons::TRIANGLE_ALERT, &|| {
            incidents(site, hand, cx).into_any_element()
        }),
        tab("alerts", format!("Alerts ({open})").into(), icons::BELL, &|| {
            alerts(site, hand, cx).into_any_element()
        }),
        tab("layers", "Layers".into(), icons::LAYERS, &|| {
            layers(app, hand).into_any_element()
        }),
    ];
    SidePanel::new("operator", tabs)
        .value(app.tab.clone())
        .on_change(hand.hear(|app, tab: &SharedString, _, _| app.tab = tab.clone()))
}

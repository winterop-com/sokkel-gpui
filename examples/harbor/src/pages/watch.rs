//! The console: the roster beside the map, sharing the track picked, at the moment shown, and the
//! picked track's panel: its card, its facts and its tasks, and every open task.

use std::collections::HashSet;

use gpui::{AnyElement, App, Div, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    AffiliationChange, Button, ChipTone, ControlSize, DescriptionList, Empty, Fact, PaneTab, PanelSection, RosterTrack,
    ShellPanel, SidePanel, SplitNarrow, SplitPane, SplitSide, TrackCard, TrackKind, TrackRoster, TrackState, col,
    icons, row,
};
use sokkel_gpui_maps::format_bearing;
use sokkel_gpui_tracking::Track;

use crate::app::{Hand, Harbor, name_of};
use crate::data::{Task, zones_at};
use crate::dialogs::Asked;
use crate::map::HARBOR;
use crate::{format, map, tasks};

/// What an AIS ship type is, for those that sail here.
fn ship_type(number: f64) -> SharedString {
    match number as u32 {
        30 => "Fishing".into(),
        37 => "Pleasure craft".into(),
        50 => "Pilot".into(),
        52 => "Tug".into(),
        55 => "Law enforcement".into(),
        60 => "Passenger".into(),
        70 => "Cargo".into(),
        80 => "Tanker".into(),
        other => other.to_string().into(),
    }
}

fn source(source: &SharedString) -> SharedString {
    match source.as_ref() {
        "ais" => "AIS".into(),
        "adsb" => "ADS-B".into(),
        "radar" => "Radar".into(),
        _ => source.clone(),
    }
}

/// A property of a track as it is written, a number or a text.
fn property(track: &Track, name: &str) -> Option<String> {
    let text = track.text(name).map(str::to_owned);
    text.or_else(|| track.number(name).map(|number| number.to_string()))
}

/// The id of a track that goes by a name; a radar has none worth showing.
fn code(track: &Track) -> Option<SharedString> {
    let named = name_of(track) != track.id && track.kind != TrackKind::Sensor;
    named.then(|| track.id.clone())
}

fn states(track: &Track, tasked: &HashSet<&SharedString>) -> Option<TrackState> {
    let is = tasked.contains(&track.id);
    is.then(|| TrackState::new("Tasked", ChipTone::Info))
}

fn tasked(app: &Harbor) -> HashSet<&SharedString> {
    app.open_tasks()
        .flat_map(|task| [&task.from.track, &task.to.track])
        .collect()
}

fn roster(app: &Harbor, hand: &Hand) -> TrackRoster {
    let picture = app.shown();
    let tasked = tasked(app);
    let tracks = picture.tracks.iter().map(|track| {
        let mut item = RosterTrack::new(track.id.clone(), name_of(track), track.kind, track.affiliation)
            .heading(track.heading.map(|heading| heading as f32))
            .states(states(track, &tasked))
            .updated_at(track.updated_at);
        if let Some(code) = code(track) {
            item = item.code(code);
        }
        if let Some(motion) = format::motion(track) {
            item = item.detail(motion);
        }
        item
    });
    TrackRoster::new("roster", "Tracks", tracks.collect::<Vec<_>>())
        .unframed()
        .now(picture.at)
        .selected(app.picked().cloned())
        .on_select(hand.hear(|app, id: &SharedString, _, _| app.pick(Some(id.clone()))))
        .on_affiliation_change(hand.hear(|app, change: &AffiliationChange, window, cx| {
            app.judge(&change.track, change.affiliation, window, cx);
        }))
}

pub fn draw(app: &Harbor, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let map = div().size_full().children(map::draw(app, true, hand, cx));
    let console = SplitPane::new("console", roster(app, hand), map)
        .default_share(0.3)
        .limits(0.2, 0.5)
        .narrow(SplitNarrow::Only(SplitSide::Second));
    let panel = ShellPanel::new(panel(app, hand))
        .open(app.desk.panel)
        .on_open_change(hand.hear(|app, open: &bool, _, _| app.desk.panel = Some(*open)))
        .words("Show the track", "Hide the track");
    div().size_full().child(console).child(panel)
}

/// Where a track is, how it goes, what it says of itself and where it stands from harbor.
fn facts(app: &Harbor, track: &Track) -> DescriptionList {
    let settings = app.settings();
    let zones: Vec<_> = zones_at(track.position, app.zones.rows())
        .map(|zone| zone.label.as_ref())
        .collect();
    let said = |term: &'static str, name| property(track, name).map(|value| Fact::new(term, value));
    let facts = [
        Some(Fact::new("Position", format::position(track.position, settings)).code()),
        format::speed(track).map(|speed| Fact::new("Speed", speed).numeric()),
        track
            .heading
            .map(|heading| Fact::new("Heading", format_bearing(heading)).numeric()),
        format::flight_level(track).map(|level| Fact::new("Altitude", level).numeric()),
        Some(
            Fact::new(
                "From harbor",
                format::bearing_from(HARBOR, track.position, settings.unit),
            )
            .numeric(),
        ),
        (!zones.is_empty()).then(|| Fact::new("In zone", zones.join(", "))),
        said("MMSI", "mmsi").map(Fact::code),
        said("ICAO address", "icao24").map(Fact::code),
        said("Callsign", "callsign").map(Fact::code),
        track
            .number("shipType")
            .map(|number| Fact::new("Type", ship_type(number))),
        said("Bound for", "destination"),
        track
            .number("length")
            .map(|length| Fact::new("Length", format!("{length} m")).numeric()),
        said("Squawk", "squawk").map(Fact::code),
        track.source.as_ref().map(|from| Fact::new("Source", source(from))),
    ];
    DescriptionList::new(facts.into_iter().flatten()).small()
}

/// Asks for a new task, aimed at the picked track unless that is one of the watch's own.
fn new_task(id: &'static str, label: &'static str, hand: &Hand) -> Button {
    let ask = hand.press(|app, window, cx| {
        let picked = app
            .picked()
            .and_then(|id| app.shown().tracks.iter().find(|track| track.id == *id));
        let target = picked.filter(|track| track.affiliation != sokkel_gpui::TrackAffiliation::Friend);
        let target = target.map(|track| track.id.clone());
        app.asked = Some(Asked::task(None, target, window, cx));
    });
    Button::new(id, label)
        .icon(icons::PLUS)
        .size(ControlSize::Sm)
        .on_click(ask)
}

fn cards<'a>(app: &Harbor, tasks: impl Iterator<Item = &'a Task>, hand: &Hand) -> Div {
    let tracks = &app.shown().tracks;
    let cards = tasks.map(|task| tasks::card(app, task, tracks, app.picked(), hand));
    col().gap(px(8.0)).children(cards.collect::<Vec<_>>())
}

fn about(app: &Harbor, track: &Track, hand: &Hand) -> AnyElement {
    let id = track.id.clone();
    let judge = hand.hear(move |app, to: &sokkel_gpui::TrackAffiliation, window, cx| app.judge(&id, *to, window, cx));
    let card = TrackCard::new("track", name_of(track), track.kind, track.affiliation)
        .code(code(track))
        .heading(track.heading.map(|heading| heading as f32))
        .states(states(track, &tasked(app)))
        .detail(format::motion(track).map(SharedString::from))
        .updated_at(track.updated_at)
        .now(app.shown().at)
        .on_affiliation_change(judge);
    let follows = app.followed.as_ref() == Some(&track.id);
    let (words, icon, to) = match follows {
        true => ("Stop following", icons::LOCATE_OFF, None),
        false => ("Follow", icons::LOCATE_FIXED, Some(track.id.clone())),
    };
    let follow = Button::new("follow", words)
        .icon(icon)
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, _| app.followed = to.clone()));
    let buttons = row()
        .flex_wrap()
        .gap(px(6.0))
        .child(follow)
        .child(new_task("new-task", "New task", hand).outline());
    let mut tasks = app.open_tasks().filter(|task| task.is_about(&track.id)).peekable();
    let has_tasks = tasks.peek().is_some();
    let section = PanelSection::new("Track").last(!has_tasks);
    let section = section.child(col().gap(px(12.0)).child(card).child(buttons).child(facts(app, track)));
    let tasks = has_tasks.then(|| PanelSection::new("Tasks").last(true).child(cards(app, tasks, hand)));
    col().child(section).children(tasks).into_any_element()
}

fn panel(app: &Harbor, hand: &Hand) -> SidePanel {
    let picked = app
        .picked()
        .and_then(|id| app.shown().tracks.iter().find(|track| track.id == *id));
    let track = match picked {
        Some(track) => about(app, track, hand),
        None => Empty::new("none", "No track picked")
            .description("Pick one in the list or on the map.")
            .into_any_element(),
    };
    let open = app.open_tasks().count();
    let tasks = PanelSection::new(format!("Open ({open})"))
        .last(true)
        .action(new_task("new", "New", hand).ghost());
    let tasks = match open {
        0 => tasks.child(Empty::new("no-tasks", "No open tasks").description("Set one from a track's card.")),
        _ => tasks.child(cards(app, app.open_tasks(), hand)),
    };
    SidePanel::new(
        "watch-panel",
        [
            PaneTab::new("track", "Track").icon(icons::RADAR).content(track),
            PaneTab::new("tasks", "Tasks").icon(icons::LIST_CHECKS).content(tasks),
        ],
    )
}

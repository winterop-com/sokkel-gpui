//! Every aircraft the feed names, searched by callsign or address and filtered by band, phase, side
//! and type. A row opens it on the map.

use std::rc::Rc;

use gpui::{App, Context, Entity, Window, div, prelude::*, px};
use sokkel_gpui::{
    Cell, Column, Filter, FilterBar, FilterField, FilterType, FilterValue, Freshness, InputState, PageHeader,
    SearchField, SelectOption, ShellPage, Sort, StackPlace, Table, TrackAffiliation, TrackGlyph, filter_rows, row,
    tokens,
};
use sokkel_gpui_tracking::AltitudeBand;
use tidevann_shared::Frame;

use crate::app::{Flights, Hand};
use crate::flights::{Flight, Phase, altitude, band_key, band_name, heading, matches, name_of, on_ground, rate, speed};
use crate::prefs::Units;

/// What the page keeps while it is shown.
pub struct List {
    pub search: Entity<InputState>,
    pub filters: Vec<Filter>,
}

impl List {
    pub fn new(window: &mut Window, cx: &mut Context<Flights>) -> Self {
        Self {
            search: Frame::input(window, cx),
            filters: Vec::new(),
        }
    }
}

fn side_key(side: TrackAffiliation) -> &'static str {
    match side {
        TrackAffiliation::Friend => "friend",
        TrackAffiliation::Neutral => "neutral",
        _ => "unknown",
    }
}

fn aircraft(count: usize) -> String {
    format!("{count} aircraft")
}

pub fn fields(flights: &[Flight], units: Units) -> Vec<FilterField<Flight>> {
    let set = |id: &'static str, label: &'static str, options: Vec<SelectOption>, of: fn(&Flight) -> Option<&str>| {
        FilterField::new(id, label, FilterType::Set, move |flight: &Flight| {
            FilterValue::Set(of(flight).into_iter().map(|value| value.to_owned().into()).collect())
        })
        .options(options)
    };
    let mut types: Vec<&str> = flights
        .iter()
        .filter_map(|flight| flight.text("aircraftType"))
        .collect();
    types.sort_unstable();
    types.dedup();
    vec![
        set(
            "band",
            "Altitude",
            AltitudeBand::ALL
                .map(|band| SelectOption::new(band_key(band), band_name(band, units)))
                .into(),
            |flight| AltitudeBand::of(flight).map(band_key),
        ),
        set(
            "ground",
            "On the ground",
            vec![
                SelectOption::new("ground", "On the ground"),
                SelectOption::new("airborne", "Airborne"),
            ],
            |flight| Some(if on_ground(flight) { "ground" } else { "airborne" }),
        ),
        set(
            "phase",
            "Phase",
            Phase::ALL
                .map(|phase| SelectOption::new(phase.key(), phase.name()))
                .into(),
            |flight| Phase::of(flight).map(Phase::key),
        ),
        set(
            "side",
            "Affiliation",
            vec![
                SelectOption::new("friend", "Tidevann"),
                SelectOption::new("neutral", "Other"),
                SelectOption::new("unknown", "No callsign"),
            ],
            |flight| Some(side_key(flight.affiliation)),
        ),
        set(
            "type",
            "Type",
            types
                .into_iter()
                .map(|kind| SelectOption::new(kind.to_owned(), kind.to_owned()))
                .collect(),
            |flight| flight.text("aircraftType"),
        ),
    ]
}

/// The aircraft that pass the filters and hold what is searched for.
pub fn shown<'f>(
    flights: &'f [Flight],
    filters: &[Filter],
    fields: &[FilterField<Flight>],
    query: &str,
) -> Vec<&'f Flight> {
    let mut shown = filter_rows(flights, filters, fields);
    shown.retain(|flight| matches(flight, query));
    shown
}

fn columns(now: i64, units: Units) -> [Column<Flight>; 10] {
    let text = |flight: &Flight, property: &str| flight.text(property).unwrap_or_default().to_owned();
    let figure = |id: &'static str, header: &'static str, width: f32, of: fn(&Flight, Units) -> String| {
        Column::new(id, header, move |flight: &Flight| of(flight, units))
            .width(px(width))
            .end()
    };
    [
        Column::drawn("flight", "Flight", |flight: &Flight, window, cx| {
            let t = tokens(window, cx);
            let callsign = flight.text("callsign").map(str::to_owned);
            let name = match callsign {
                Some(callsign) => div().child(callsign),
                None => div().text_color(t.color("muted-foreground")).child("No callsign"),
            };
            let glyph = TrackGlyph::new(flight.kind)
                .affiliation(flight.affiliation)
                .heading(flight.heading.map(|heading| heading as f32));
            Cell::element(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(glyph)
                    .child(name.min_w_0().truncate()),
            )
        })
        .share(px(144.0), 1.0)
        .sort(name_of),
        Column::new("hex", "Address", |flight: &Flight| Cell::code(flight.id.clone()))
            .width(px(104.0))
            .sort(|flight| flight.id.clone())
            .stack(StackPlace::Secondary),
        Column::new("type", "Type", move |flight: &Flight| {
            Cell::code(text(flight, "aircraftType"))
        })
        .width(px(80.0))
        .sort(move |flight| text(flight, "aircraftType"))
        .stack(StackPlace::Secondary),
        figure("altitude", "Altitude", 128.0, altitude).sort(|flight| flight.altitude.unwrap_or(-1.0)),
        Column::new("phase", "Phase", |flight: &Flight| {
            Phase::of(flight).map_or("", Phase::name)
        })
        .width(px(128.0))
        .sort(|flight| Phase::of(flight).unwrap_or(Phase::Level) as usize),
        figure("rate", "Vertical rate", 136.0, rate)
            .sort(|flight| flight.number("verticalRate").unwrap_or(0.0))
            .stack(StackPlace::None),
        figure("speed", "Speed", 112.0, speed).sort(|flight| flight.speed.unwrap_or(-1.0)),
        figure("track", "Track", 80.0, |flight, _| heading(flight))
            .sort(|flight| flight.heading.unwrap_or(-1.0))
            .stack(StackPlace::None),
        Column::new("squawk", "Squawk", move |flight: &Flight| {
            Cell::code(text(flight, "squawk"))
        })
        .width(px(88.0))
        .sort(move |flight| text(flight, "squawk"))
        .stack(StackPlace::None),
        Column::new("seen", "Seen", move |flight: &Flight| {
            Cell::element(Freshness::new("seen", flight.updated_at).now(now))
        })
        .width(px(112.0))
        .sort(|flight| flight.updated_at.map_or(0, |at| -at))
        .stack(StackPlace::Secondary),
    ]
}

pub fn draw(app: &Flights, hand: &Hand, cx: &App) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(list) = &app.list else { return page };
    let (flights, units) = (&app.feed.flights, app.prefs.units);
    let fields = Rc::new(fields(flights, units));
    let query = list.search.read(cx).value();
    let rows: Vec<Flight> = shown(flights, &list.filters, &fields, &query)
        .into_iter()
        .cloned()
        .collect();
    let filters = FilterBar::new("filters", fields)
        .filters(list.filters.clone())
        .on_change(hand.hear(|app, filters: &[Filter], _, _| {
            if let Some(list) = &mut app.list {
                list.filters = filters.to_vec();
            }
        }));
    let key = |flight: &Flight| flight.id.clone();
    let table = Table::new("flights", "Flights", rows, key, columns(app.feed.at, units))
        .named(name_of)
        .fill()
        .search(SearchField::new(&list.search).label("Search by callsign or address"))
        .toolbar(filters)
        .default_sort(Sort::up("flight"))
        .on_open(hand.hear(|app, flight: &Flight, _, _| app.pick(Some(&flight.id))))
        .row_words(aircraft)
        .min_width(px(896.0))
        .empty(match flights.is_empty() {
            true => "No aircraft yet.",
            false => "No aircraft match.",
        });
    page.child(PageHeader::new("header", "Flights").count(aircraft(flights.len())))
        .child(div().flex_1().min_h_0().child(table))
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::FilterOperator;
    use tidevann_shared::shots::NOW;

    use super::*;
    use crate::feed::simulated_at;

    /// How many aircraft each filter leaves, as counted in the web's own flights at the same clock.
    #[test]
    fn filters_and_the_search_leave_what_the_web_does() {
        let flights = simulated_at(NOW);
        let fields = fields(&flights, Units::Aviation);
        let left = |field: &'static str, values: &[&'static str], query: &str| {
            let filter = Filter::new(field, FilterOperator::OneOf, values.iter().copied());
            shown(&flights, &[filter], &fields, query).len()
        };
        assert_eq!(left("band", &["ground"], ""), 9);
        assert_eq!(left("band", &["low", "medium"], ""), 20);
        assert_eq!(left("ground", &["airborne"], ""), 32);
        assert_eq!(left("phase", &["descending"], ""), 9);
        assert_eq!(left("side", &["unknown"], ""), 3);
        assert_eq!(left("type", &["B738", "PA28"], ""), 11);
        assert_eq!(left("side", &["friend"], " tdv1007 "), 1);
        assert_eq!(shown(&flights, &[], &fields, "F2E2F5").len(), 1, "by its address");
    }
}

use std::rc::Rc;

use gpui::{AnyView, App, Entity, Window, point, prelude::*, px};
use sokkel_gpui::{TrackAffiliation, col};
use sokkel_gpui_maps::{
    AreaEmphasis, Basemap, BoundaryLayer, Camera, ColorScale, LegendEntry, LegendShape, MapControls, MapCorner,
    MapFeature, MapLegend, MapPopup, MapState, MapTone, MapValue, MapView, PointLayer, PointSize, ShapeLayer,
    TrackCluster, TrackMark, ZoneFill, world_countries,
};

use super::scene::{HARBOR, JUNIPER, LARKSPUR, coast, on_map};
use crate::{Story, still};

const ROOM: (f32, f32) = (820.0, 560.0);

/// Parcels to each country in thousands, made up.
const PARCELS: [(&str, f64); 18] = [
    ("NOR", 412.0),
    ("SWE", 318.0),
    ("DNK", 204.0),
    ("FIN", 96.0),
    ("DEU", 266.0),
    ("POL", 58.0),
    ("FRA", 141.0),
    ("GBR", 233.0),
    ("ESP", 74.0),
    ("ITA", 88.0),
    ("NLD", 176.0),
    ("BEL", 92.0),
    ("ISL", 45.0),
    ("IRL", 37.0),
    ("AUT", 61.0),
    ("CHE", 118.0),
    ("CZE", 22.0),
    ("PRT", 19.0),
];

fn parcels() -> ColorScale {
    ColorScale::sequential([50.0, 100.0, 200.0, 300.0], "chart-2")
}

fn selected(state: &Entity<MapState>, features: &[MapFeature], cx: &App) -> Option<MapFeature> {
    let id = state.read(cx).selected()?;
    features.iter().find(|one| one.id == *id).cloned()
}

fn deselect(state: &Entity<MapState>) -> impl Fn(&mut Window, &mut App) + 'static {
    let state = state.clone();
    move |_, cx| state.update(cx, |state, cx| state.select(None, cx))
}

fn countries(cx: &mut App) -> AnyView {
    let world = world_countries();
    let state = MapState::looking(Camera::new((56.0, 10.0), 3.1));
    on_map(cx, state, move |map, _, cx| {
        let state = map.state().clone();
        let scale = parcels();
        let map = map
            .basemap(Basemap::blank())
            .controls(MapControls {
                export: true,
                ..MapControls::default()
            })
            .with(BoundaryLayer::new(world.clone()).values(PARCELS).scale(scale.clone()))
            .with(
                MapLegend::new()
                    .title("Parcels")
                    .description("Thousands, last twelve months")
                    .scale(scale.clone())
                    .captions("Fewer", "More")
                    .no_data(),
            );
        let Some(one) = selected(&state, &world, cx) else {
            return map;
        };
        let count = PARCELS.iter().find(|(id, _)| one.id == *id).map(|(_, count)| *count);
        let popup = MapPopup::of(one.label.clone().unwrap_or_default(), &one).on_close(deselect(&state));
        map.with(match count {
            Some(count) => popup
                .description("Served from Harbor")
                .keyed_row(
                    "Parcels",
                    format!("{count} thousand"),
                    scale.color_of(&count.into()).expect("a class for every number"),
                )
                .row("Share of all", format!("{:.0}%", count / 24.6)),
            None => popup.description("Not served"),
        })
    })
}

/// A chosen country, those next to it, and what they are called.
fn neighbors(map: MapView) -> MapView {
    map.basemap(Basemap::blank())
        .controls(MapControls::none())
        .with(
            BoundaryLayer::countries()
                .labels(true)
                .highlighted(["NOR", "FIN", "DNK"]),
        )
        .with(MapLegend::new().corner(MapCorner::TopLeft).width(px(128.0)).entries([
            LegendEntry::emphasis("Sweden", AreaEmphasis::Selected),
            LegendEntry::emphasis("Next to it", AreaEmphasis::Highlighted),
            LegendEntry::emphasis("The rest", AreaEmphasis::Plain),
        ]))
}

struct Depot(&'static str, &'static str, (f64, f64), Option<&'static str>, f64);

const DEPOTS: [Depot; 9] = [
    Depot("harbor", "Harbor", HARBOR, Some("open"), 940.0),
    Depot("juniper", "Juniper", JUNIPER, Some("open"), 420.0),
    Depot("larkspur", "Larkspur", LARKSPUR, Some("late"), 260.0),
    Depot("birch", "Birch", (59.9, 10.75), Some("open"), 1_280.0),
    Depot("alder", "Alder", (57.05, 9.92), Some("closed"), 310.0),
    Depot("rowan", "Rowan", (57.15, -2.1), Some("late"), 520.0),
    Depot("aspen", "Aspen", (60.15, -1.15), None, 60.0),
    Depot("cedar", "Cedar", (58.15, 8.0), Some("open"), 180.0),
    Depot("maple", "Maple", (58.97, 9.9), Some("closed"), 90.0),
];

fn depots() -> Rc<[MapFeature]> {
    let depot = |Depot(id, name, at, standing, parcels): &Depot| {
        MapFeature::point(*id, *at).label(*name).value(*standing).size(*parcels)
    };
    DEPOTS.iter().map(depot).collect()
}

fn standing() -> ColorScale {
    ColorScale::categories([
        ("open", "Open", "good"),
        ("late", "Running late", "warning"),
        ("closed", "Closed", "destructive"),
    ])
}

fn sites(cx: &mut App, state: MapState) -> AnyView {
    let depots = depots();
    on_map(cx, state, move |map, _, cx| {
        let state = map.state().clone();
        let (counts, none) = standing().counts(depots.iter().map(|one| &one.value));
        let map = map
            .basemap(coast())
            .with(
                PointLayer::new(depots.clone())
                    .scale(standing())
                    .radius(7.0)
                    .labels(true),
            )
            .with(
                MapLegend::new()
                    .title("Depots")
                    .description("9 places")
                    .scale(standing())
                    .shape(LegendShape::Point)
                    .counts(counts)
                    .no_data_label("Not heard from")
                    .no_data_count(none),
            );
        let Some(one) = selected(&state, &depots, cx) else {
            return map;
        };
        map.with(
            MapPopup::of(one.label.clone().unwrap_or_default(), &one)
                .description("Depot")
                .row("Parcels today", format!("{}", one.size.unwrap_or_default()))
                .action("Open the depot", |_, _| {})
                .on_close(deselect(&state)),
        )
    })
}

/// Stops round the towns, as a busy day leaves them; the same every time.
fn stops() -> Rc<[MapFeature]> {
    let mut seed = 20_261_224_u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 8) / f64::from(1 << 24)
    };
    let mut stops = Vec::new();
    let towns = [
        ((60.9, 6.6), 160),
        ((59.7, 7.6), 34),
        ((61.9, 7.2), 12),
        ((60.2, 9.1), 5),
    ];
    for (town, ((lat, lon), count)) in towns.into_iter().enumerate() {
        for nth in 0..count {
            let (away, turn) = (next().powi(2) * 0.55, next() * std::f64::consts::TAU);
            let at = (lat + away * turn.sin(), lon + away * 1.9 * turn.cos());
            stops.push(MapFeature::point(format!("{town}-{nth}"), at));
        }
    }
    stops.into()
}

fn round() -> Rc<[MapFeature]> {
    let area = [(59.7, 3.6), (61.4, 3.9), (61.6, 7.4), (60.5, 8.2), (59.6, 7.0)];
    let way = [
        JUNIPER,
        (59.4, 5.0),
        (59.9, 5.3),
        HARBOR,
        (61.0, 4.8),
        (61.8, 5.0),
        LARKSPUR,
    ];
    [
        MapFeature::area("service", area).label("Service area"),
        MapFeature::line("round", way).label("Morning round"),
        MapFeature::point("first", JUNIPER).label("Juniper"),
        MapFeature::point("last", LARKSPUR).label("Larkspur"),
    ]
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("BoundaryLayer", "values by country", ROOM, |_, cx| countries(cx)).act("chosen", |s| {
            s.press_at(point(px(418.0), px(130.0)), 1);
            s.settle();
        }),
        Story::new("BoundaryLayer", "plain areas", (640.0, 480.0), |_, cx| {
            let state = MapState::looking(Camera::new((62.0, 17.0), 3.3)).selecting("SWE");
            on_map(cx, state, |map, _, _| neighbors(map))
        }),
        Story::new("PointLayer", "depots", ROOM, |_, cx| {
            sites(cx, MapState::at((59.2, 3.9), 5.0).selecting("harbor"))
        }),
        Story::new("PointLayer", "on a phone", (360.0, 480.0), |_, cx| {
            sites(cx, MapState::at((59.6, 6.6), 4.6))
        })
        .act("legend", |s| {
            s.click("Depots");
            s.settle();
        })
        .light_only(),
        Story::new("PointLayer", "sizes and counts", (820.0, 480.0), |_, cx| {
            let (depots, stops) = (depots(), stops());
            on_map(cx, MapState::at((60.2, 6.9), 5.6), move |map, _, _| {
                map.basemap(coast())
                    .with(
                        PointLayer::new(stops.clone())
                            .color("chart-4")
                            .shape(TrackMark::Diamond)
                            .cluster(TrackCluster::default()),
                    )
                    .with(
                        PointLayer::new(depots.clone())
                            .size(PointSize::new(60.0, 1_280.0))
                            .highlighted(["juniper"])
                            .labels(true),
                    )
                    .with(MapLegend::new().title("Today").entries([
                        LegendEntry::new("Depot, by its parcels", "chart-2").shape(LegendShape::Point),
                        LegendEntry::new("Stop", "chart-4").shape(LegendShape::Diamond),
                    ]))
            })
        })
        .light_only(),
        Story::new("PointLayer", "moved by hand", (560.0, 380.0), |_, cx| {
            let depots = depots();
            on_map(cx, MapState::at((60.4, 6.4), 6.0), move |map, _, _| {
                map.basemap(coast())
                    .controls(MapControls::none())
                    .with(PointLayer::new(depots.clone()).radius(8.0).labels(true).draggable(true))
            })
        })
        .light_only()
        .act("held", |s| {
            let harbor = point(px(177.0), px(190.0));
            s.drag_and_hold(harbor, harbor + point(px(120.0), px(-60.0)));
        })
        .act("let go", |s| {
            let harbor = point(px(177.0), px(190.0));
            s.drag(harbor, harbor + point(px(120.0), px(-60.0)));
        }),
        Story::new("ShapeLayer", "round", (640.0, 480.0), |_, cx| {
            let round = round();
            on_map(
                cx,
                MapState::at((60.6, 7.2), 5.4).selecting("round"),
                move |map, _, cx| {
                    map.basemap(coast())
                        .controls(MapControls::none())
                        .with(ShapeLayer::new(round.clone()))
                        .with(MapLegend::new().corner(MapCorner::BottomRight).title("Kinds").entries([
                            LegendEntry::new("Round", "chart-1").shape(LegendShape::Line),
                            LegendEntry::zone("Closed waters", MapTone::Hostile, ZoneFill::Hatched),
                            LegendEntry::zone("Watch", MapTone::Primary, ZoneFill::Solid),
                            LegendEntry::zone("Way through", MapTone::Plain, ZoneFill::None),
                        ]))
                        .with(
                            MapLegend::new()
                                .title("Affiliation")
                                .width(px(160.0))
                                .corner(MapCorner::TopRight)
                                .entries(LegendEntry::affiliations(cx))
                                .counts(TrackAffiliation::ALL.map(|one| one as usize * 3)),
                        )
                },
            )
        }),
        Story::new("MapLegend", "in a panel", (300.0, 420.0), |_, cx| {
            let values = [-14.0, -6.0, 0.5, 1.0, 7.0, 22.0].map(MapValue::from);
            let scale = ColorScale::diverging([-10.0, -3.0, 3.0, 10.0], 0.0, "chart-2", "chart-5")
                .format(|change| format!("{change:+}%"));
            let (counts, _) = scale.counts(&values);
            let bare = || MapLegend::new().framed(false);
            still(cx, move |_, _| {
                let change = bare()
                    .title("Change since last year")
                    .scale(scale.clone())
                    .captions("Fell", "Rose");
                let listed = bare().scale(scale.clone()).listed().counts(counts.clone()).no_data();
                let kinds = bare()
                    .shape(LegendShape::Square)
                    .scale(ColorScale::plain_categories([("a", "Letters"), ("b", "Parcels")]))
                    .entries([LegendEntry::new("Returned", "card").edge("chart-3")]);
                col()
                    .w_full()
                    .gap(px(24.0))
                    .children([change, listed, kinds].map(|one| gpui::div().w_full().child(one)))
            })
        }),
    ]
}

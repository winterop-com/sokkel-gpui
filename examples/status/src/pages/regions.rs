//! Every site on a map and in a table, both live: a region frames its sites, and a site chosen in
//! either is chosen in both.

use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Cell, ChipBar, Column, PageHeader, RowAction, SplitNarrow, SplitPane, StackPlace, Table, icons, now,
};
use sokkel_gpui_maps::{
    ColorScale, LegendShape, MapBounds, MapCorner, MapEvent, MapFeature, MapLegend, MapPopup, MapState, MapView,
    PointLayer,
};

use crate::board::{Board, Hand};
use crate::data::{SITES, Site, site_at};
use crate::live::{Health, ScenarioKind};
use crate::parts::{Cx, state, trend};
use crate::words::ms;

const ALL: &str = "All";

/// A map of the sites: where it looks, and the site chosen on it.
pub struct Map {
    state: Entity<MapState>,
    region: SharedString,
}

impl Map {
    pub fn new(cx: &mut Context<Board>) -> Self {
        let state = cx.new(|_| MapState::new());
        cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, MapEvent::Selected(_)) {
                cx.notify();
            }
        })
        .detach();
        Self {
            state,
            region: ALL.into(),
        }
    }

    pub fn choose(&self, id: Option<&str>, cx: &mut gpui::App) {
        let id = id.map(|id| SharedString::from(id.to_owned()));
        self.state.update(cx, |map, cx| map.select(id, cx));
    }

    fn chosen(&self, cx: &gpui::App) -> Option<usize> {
        self.state.read(cx).selected().and_then(|id| site_at(id))
    }

    /// Frames a region's sites, or every site.
    fn look_at(&mut self, region: &SharedString, cx: &mut Context<Board>) {
        self.region = region.clone();
        let bounds = (region != ALL).then(|| around(listed(region)));
        self.state.update(cx, |map, cx| {
            map.select(None, cx);
            map.set_bounds(bounds, cx);
        });
    }
}

fn listed(region: &str) -> impl Iterator<Item = &'static Site> {
    SITES.iter().filter(move |site| region == ALL || site.region == region)
}

/// The box around some sites, with a margin.
fn around(sites: impl Iterator<Item = &'static Site>) -> MapBounds {
    let none = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let [west, south, east, north] = sites.fold(none, |[west, south, east, north], site| {
        let [lng, lat] = site.at;
        [west.min(lng), south.min(lat), east.max(lng), north.max(lat)]
    });
    [west - 6.0, south - 6.0, east + 6.0, north + 6.0]
}

/// The sites on a map, each a point in its state's color. Choosing one opens its card: where it
/// is, its state, its round trip now, and the incident that covers it.
pub fn sites_map(board: &Board, map: &Map, hand: &Hand, cx: &mut Cx) -> MapView {
    let scale = ColorScale::categories(
        [Health::Operational, Health::Degraded, Health::Outage]
            .map(|health| (health.word(), health.words(), health.color())),
    );
    let points: Rc<[MapFeature]> = SITES
        .iter()
        .zip(&board.live.site_health)
        .map(|(site, health)| {
            MapFeature::point(site.id, (site.at[1], site.at[0]))
                .label(site.city)
                .value(health.word())
        })
        .collect();
    let (counts, _) = scale.counts(points.iter().map(|point| &point.value));
    let legend = MapLegend::new()
        .title("Sites")
        .description(format!("{} cities", SITES.len()))
        .scale(scale.clone())
        .shape(LegendShape::Point)
        .counts(counts)
        .corner(MapCorner::BottomLeft);
    let view = MapView::new(&map.state, "Sites by state")
        .framed(false)
        .with(PointLayer::new(points).scale(scale).radius(7.0))
        .with(legend);
    let Some(at) = map.chosen(cx) else { return view };
    let (site, health) = (&SITES[at], board.live.site_health[at]);
    let trip = board.live.sites[at].last().map_or("-".into(), |trip| ms(*trip));
    let close = map.state.clone();
    let popup = MapPopup::new(site.city, (site.at[1], site.at[0]))
        .description(format!("{}, {}", site.country, site.region))
        .keyed_row("State", health.words(), health.color())
        .row("Round trip", trip)
        .row("Usually", ms(site.latency))
        .on_close(move |_, cx| close.update(cx, |map, cx| map.select(None, cx)));
    let covering = board.open().find(|row| row.sites.iter().any(|id| id == site.id));
    view.with(match covering {
        Some(row) => popup
            .row("Incident", row.code.clone())
            .action(format!("Open {}", row.code), hand.go(format!("incidents/{}", row.id))),
        None => popup,
    })
}

/// A site as the table lists it now.
struct Listed {
    site: &'static Site,
    health: Health,
    trips: Vec<f64>,
}

impl Listed {
    fn trip(&self) -> f64 {
        self.trips.last().copied().unwrap_or(0.0)
    }
}

fn columns() -> [Column<Listed>; 5] {
    [
        Column::new("city", "City", |row: &Listed| row.site.city)
            .share(px(128.0), 1.0)
            .sort(|row| row.site.city),
        Column::drawn("state", "State", |row: &Listed, _, cx| {
            Cell::element(state(row.site.id, row.health.word(), cx))
        })
        .width(px(136.0))
        .sort(|row| row.health.word())
        .stack(StackPlace::Secondary),
        Column::new("country", "Country", |row: &Listed| row.site.country)
            .width(px(128.0))
            .sort(|row| row.site.country)
            .stack(StackPlace::Secondary),
        Column::drawn("trend", "Round trip", |row: &Listed, window, cx| {
            let label = format!("{} round trip, the last minutes", row.site.city);
            trend(row.trips.clone(), (96.0, 20.0), row.health, label, window, cx)
        })
        .width(px(120.0))
        .fixed()
        .stack(StackPlace::None),
        Column::new("now", "Now", |row: &Listed| ms(row.trip()))
            .width(px(88.0))
            .end()
            .sort(Listed::trip)
            .stack(StackPlace::Secondary),
    ]
}

pub fn draw(board: &Board, hand: &Hand, _: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let map = &board.regions;
    let header = PageHeader::new("header", "Regions").count(format!(
        "{} of {} sites operational",
        board.sites_working(),
        SITES.len()
    ));
    let mut regions = vec![ALL];
    for site in &SITES {
        if !regions.contains(&site.region) {
            regions.push(site.region);
        }
    }
    let chips = ChipBar::new(
        "region",
        "Region",
        regions.into_iter().map(|region| (region, region)),
        map.region.clone(),
    )
    .on_change(hand.hear(|board, region: &SharedString, _, cx| board.regions.look_at(region, cx)));

    let rows = listed(&map.region).filter_map(|site| {
        let at = site_at(site.id)?;
        Some(Listed {
            site,
            health: board.live.site_health[at],
            trips: board.live.sites[at].clone(),
        })
    });
    let (opens, acts) = (hand.clone(), hand.clone());
    let table = Table::new(
        "sites",
        "Sites",
        rows.collect::<Vec<_>>(),
        |row| row.site.id.into(),
        columns(),
    )
    .named(|row| row.site.city)
    .fill()
    .min_width(None)
    .stack_below(px(420.0))
    .on_open(move |row, window, cx| {
        let id = row.site.id;
        opens.act(move |board, _, cx| board.regions.choose(Some(id), cx))(window, cx);
    })
    .opened(map.chosen(cx).map(|at| SITES[at].id.into()))
    .actions(move |row| {
        let id = row.site.id;
        let show = acts.act(move |board, _, cx| board.regions.choose(Some(id), cx));
        let trouble = acts.act(move |board, _, cx| {
            board.live.trigger(ScenarioKind::Region, site_at(id), now(cx));
            board.regions.choose(Some(id), cx);
        });
        vec![
            RowAction::new("Show on the map", show),
            RowAction::new("Simulate trouble here", trouble).icon(icons::ACTIVITY),
        ]
    });
    let split = SplitPane::new(
        "status-regions",
        gpui::div()
            .size_full()
            .min_h(px(320.0))
            .child(sites_map(board, map, hand, cx)),
        table,
    )
    .share(board.arranged.map_share)
    .default_share(0.6)
    .limits(0.35, 0.75)
    .narrow(SplitNarrow::Stack)
    .on_share_change(hand.hear(|board, share: &f32, _, _| board.arranged.map_share = Some(*share)));
    vec![
        header.into_any_element(),
        chips.into_any_element(),
        split.into_any_element(),
    ]
}

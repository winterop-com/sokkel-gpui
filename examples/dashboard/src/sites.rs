//! Tidevann's sites on a map, each in the color of its state; choosing one opens its card.

use std::rc::Rc;

use gpui::{App, SharedString, Window, px};
use sokkel_gpui_maps::{
    Basemap, ColorScale, LegendShape, MapFeature, MapLegend, MapPopup, MapState, MapView, PointLayer,
};

use crate::live::{Health, Site};

fn scale() -> ColorScale {
    ColorScale::categories(Health::ALL.map(|state| {
        let color = match state {
            Health::Operational => "good",
            Health::Degraded => "warning",
            Health::Outage => "critical",
        };
        (state.key(), state.word(), color)
    }))
}

pub fn draw(id: SharedString, sites: &[Site], window: &mut Window, cx: &mut App) -> MapView {
    let map = window.use_keyed_state(id, cx, |_, _| MapState::new());
    let points: Rc<[MapFeature]> = sites
        .iter()
        .map(|site| {
            MapFeature::point(site.place.id, site.place.at)
                .label(site.place.city)
                .value(site.state.key())
        })
        .collect();
    let (counts, _) = scale().counts(points.iter().map(|point| &point.value));
    let legend = MapLegend::new()
        .title("Sites")
        .description(format!("{} cities", sites.len()))
        .scale(scale())
        .shape(LegendShape::Point)
        .counts(counts);
    let chosen = map.read(cx).selected().and_then(|id| {
        let (site, point) = sites.iter().zip(points.iter()).find(|(_, point)| point.id == *id)?;
        let state = site.state;
        let color = scale().color_of(&state.key().into())?;
        let map = map.clone();
        Some(
            MapPopup::of(site.place.city, point)
                .description(site.place.country)
                .keyed_row("State", state.word(), color)
                .row("Round trip", format!("{} ms", site.latency))
                .on_close(move |_, cx| map.update(cx, |map, cx| map.select(None, cx))),
        )
    });
    let view = MapView::new(&map, "Sites by state")
        .basemap(Basemap::world())
        .framed(false)
        .with(PointLayer::new(points).scale(scale()).radius(7.0))
        .with(legend);
    match chosen {
        Some(popup) => view.with(popup),
        None => view,
    }
}

/// The least room the map takes in its panel, which is 384 tall with its head.
pub const LEAST: gpui::Pixels = px(343.0);

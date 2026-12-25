use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{col, row};
use sokkel_gpui_maps::{
    BasemapItem, Camera, ColorScale, GridLayer, LegendShape, MapControls, MapFeature, MapGrid, MapLayerItem,
    MapLayerList, MapLegend, MapPopup, MapState, MapView, Period, PeriodSlider, PointLayer, Position,
};

use super::scene::{DrawnTiles, HARBOR, JUNIPER, LARKSPUR, coast, on_map};
use crate::{Story, page};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// How wet each month is, as a share of the wettest.
const SEASON: [f64; 12] = [0.9, 0.7, 0.6, 0.4, 0.35, 0.4, 0.5, 0.65, 0.95, 1.0, 0.98, 0.94];

fn months() -> Vec<Period> {
    let month = |(nth, name): (usize, &&str)| Period::new(format!("2026-{:02}", nth + 1), format!("{name} 2026"));
    MONTHS.iter().enumerate().map(month).collect()
}

/// Rainfall in millimeters, made up: wettest where the hills meet the sea, none told far inland.
fn rainfall(share: f64) -> Rc<MapGrid> {
    let (columns, rows) = (48, 60);
    let value = move |(row, column): (usize, usize)| {
        let (x, y) = (column as f64 / columns as f64, row as f64 / rows as f64);
        let ridge = (-((x - 0.3 - 0.12 * (y * 7.0).sin()) * 4.2).powi(2)).exp();
        let hills = 0.5 + 0.3 * (x * 17.0 + y * 5.0).sin() * (y * 23.0).cos();
        (x + 0.1 * (y * 9.0).sin() < 0.86).then_some((720.0 * share * ridge * (0.55 + hills)).round())
    };
    let cells = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
    Rc::new(MapGrid::new([3.6, 58.6, 8.4, 61.9], columns, rows, cells.map(value)))
}

fn wet() -> ColorScale {
    ColorScale::sequential([100.0, 200.0, 300.0, 400.0, 500.0, 600.0], "chart-2")
}

fn standing() -> ColorScale {
    ColorScale::categories([
        ("open", "Open", "good"),
        ("late", "Running late", "warning"),
        ("closed", "Closed", "destructive"),
    ])
}

fn gauges() -> Rc<[MapFeature]> {
    let places = [
        ("harbor", "Harbor", HARBOR, "open"),
        ("juniper", "Juniper", JUNIPER, "late"),
        ("larkspur", "Larkspur", LARKSPUR, "open"),
        ("alder", "Alder", (60.9, 7.1), "closed"),
        ("rowan", "Rowan", (59.6, 6.9), "open"),
    ];
    let gauge = |(id, name, at, standing)| MapFeature::point(id, at).label(name).value(standing);
    places.map(gauge).into()
}

/// The layers in a panel beside the map, each shown or hidden and faded on its own, and the month
/// chosen under it. A press reads the rainfall where it lands.
struct Rainfall {
    map: Entity<MapState>,
    grid: Rc<MapGrid>,
    gauges: Rc<[MapFeature]>,
    month: SharedString,
    /// Whether each is shown, and how much of it.
    layers: [(&'static str, bool, f32); 2],
    ground: (SharedString, bool, f32),
    reading: Option<Position>,
}

impl Rainfall {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            map: cx.new(|_| MapState::at((60.3, 6.1), 6.6)),
            grid: rainfall(SEASON[9]),
            gauges: gauges(),
            month: "2026-10".into(),
            layers: [("gauges", true, 1.0), ("rainfall", true, 0.85)],
            ground: ("coast".into(), true, 1.0),
            reading: Some((60.85, 5.6)),
        }
    }

    fn choose(&mut self, month: &SharedString) {
        let nth = months().iter().position(|one| one.id == *month).unwrap_or_default();
        self.month = month.clone();
        self.grid = rainfall(SEASON[nth]);
    }

    fn panel(&self, cx: &mut Context<Self>) -> MapLayerList {
        let period = months().into_iter().find(|one| one.id == self.month);
        let period = period.map(|one| one.label).unwrap_or_default();
        let [(gauges, gauges_shown, gauges_opacity), (rain, rain_shown, rain_opacity)] = self.layers;
        let (ground, ground_shown, ground_opacity) = self.ground.clone();
        let basemaps = [coast(), DrawnTiles::light_basemap(), DrawnTiles::dark_basemap()];
        MapLayerList::new(
            "layers",
            [
                MapLayerItem::new(gauges, "Gauges")
                    .description("By standing")
                    .visible(gauges_shown)
                    .opacity(gauges_opacity)
                    .legend(
                        MapLegend::new()
                            .scale(standing())
                            .shape(LegendShape::Point)
                            .framed(false),
                    ),
                MapLayerItem::new(rain, "Rainfall")
                    .description(format!("Millimeters, {period}"))
                    .visible(rain_shown)
                    .opacity(rain_opacity)
                    .legend(MapLegend::new().scale(wet()).framed(false)),
            ],
        )
        .on_visible_change(cx.listener(|this, shown: &sokkel_gpui_maps::LayerShown, _, cx| {
            for layer in this.layers.iter_mut().filter(|layer| layer.0 == shown.id.as_ref()) {
                layer.1 = shown.visible;
            }
            cx.notify();
        }))
        .on_opacity_change(cx.listener(|this, faded: &sokkel_gpui_maps::LayerOpacity, _, cx| {
            for layer in this.layers.iter_mut().filter(|layer| layer.0 == faded.id.as_ref()) {
                layer.2 = faded.opacity;
            }
            cx.notify();
        }))
        .basemap(
            BasemapItem::new(basemaps, ground)
                .visible(ground_shown)
                .opacity(ground_opacity)
                .on_change(cx.listener(|this, id: &SharedString, _, cx| {
                    this.ground.0 = id.clone();
                    cx.notify();
                }))
                .on_visible_change(cx.listener(|this, visible: &bool, _, cx| {
                    this.ground.1 = *visible;
                    cx.notify();
                }))
                .on_opacity_change(cx.listener(|this, opacity: &f32, _, cx| {
                    this.ground.2 = *opacity;
                    cx.notify();
                })),
        )
    }
}

impl Render for Rainfall {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let [(_, gauges_shown, gauges_opacity), (_, rain_shown, rain_opacity)] = self.layers;
        let (ground, ground_shown, ground_opacity) = &self.ground;
        let basemap = match ground.as_ref() {
            "light" => DrawnTiles::light_basemap(),
            "dark" => DrawnTiles::dark_basemap(),
            _ => coast(),
        };
        let popup = self.reading.filter(|_| rain_shown).map(|at| {
            let value = self.grid.value_at(at);
            let title = value.map_or("No reading".into(), |value| format!("{value} mm"));
            let popup = MapPopup::new(title, at).description("Rainfall");
            popup.on_close({
                let this = cx.entity();
                move |_, cx| {
                    this.update(cx, |this, cx| {
                        this.reading = None;
                        cx.notify();
                    });
                }
            })
        });
        let map = MapView::new(&self.map, "Monthly rainfall")
            .basemap(basemap)
            .basemap_opacity(if *ground_shown { *ground_opacity } else { 0.0 })
            .on_press(cx.listener(|this, at: &Position, _, cx| {
                this.reading = Some(*at);
                cx.notify();
            }))
            .with(
                GridLayer::new(self.grid.clone(), wet())
                    .visible(rain_shown)
                    .opacity(rain_opacity),
            )
            .with(
                PointLayer::new(self.gauges.clone())
                    .scale(standing())
                    .visible(gauges_shown)
                    .opacity(gauges_opacity),
            );
        let map = match popup {
            Some(popup) => map.with(popup),
            None => map,
        };
        let periods = PeriodSlider::new("month", "Rainfall month", months())
            .value(self.month.clone())
            .on_change(cx.listener(|this, month: &SharedString, _, cx| {
                this.choose(month);
                cx.notify();
            }));
        let narrow = window.viewport_size().width < px(700.0);
        let panel = div()
            .id("panel")
            .flex_none()
            .when(!narrow, |panel| {
                panel.w(px(288.0)).h_full().overflow_y_scroll().p(px(1.0))
            })
            .child(self.panel(cx));
        let map = col()
            .gap(px(12.0))
            .min_w_0()
            .when(narrow, |map| map.h(px(420.0)).flex_none())
            .when(!narrow, |map| map.flex_1().h_full())
            .child(div().flex_1().min_h_0().child(map))
            .child(periods);
        let page = page().id("page");
        if narrow {
            page.overflow_y_scroll()
                .child(col().w_full().min_w_0().gap(px(16.0)).child(map).child(panel))
        } else {
            page.child(row().size_full().items_start().gap(px(16.0)).child(panel).child(map))
        }
    }
}

struct Months(SharedString);

impl Render for Months {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let none = PeriodSlider::new("one", "Survey year", [Period::new("2026", "2026")]).value("2026");
        let months = PeriodSlider::new("month", "Rainfall month", months())
            .value(self.0.clone())
            .on_change(cx.listener(|this, month: &SharedString, _, cx| {
                this.0 = month.clone();
                cx.notify();
            }));
        page().child(col().w_full().gap(px(24.0)).child(months).child(none))
    }
}

fn cells(cx: &mut gpui::App, state: MapState, smooth: bool) -> gpui::AnyView {
    let grid = rainfall(1.0);
    on_map(cx, state, move |map, _, _| {
        map.basemap(coast())
            .controls(MapControls::none())
            .with(GridLayer::new(grid.clone(), wet()).smooth(smooth))
            .with(
                MapLegend::new()
                    .title("Rainfall")
                    .description("Millimeters")
                    .scale(wet()),
            )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Map panel", "layers", (1000.0, 780.0), |_, cx| {
            cx.new(Rainfall::new).into()
        })
        .act("hidden", |s| s.click("Hide layer: Rainfall"))
        .act("ground", |s| s.click("Dark")),
        Story::new("Map panel", "on a phone", (375.0, 760.0), |_, cx| {
            cx.new(Rainfall::new).into()
        })
        .light_only()
        .phone(),
        Story::new("Map panel", "periods", (560.0, 190.0), |_, cx| {
            cx.new(|_| Months("2026-04".into())).into()
        })
        .act("playing", |s| {
            s.click("Play");
            s.advance(Duration::from_millis(1300));
        }),
        Story::new("Map grid", "cells", (620.0, 460.0), |_, cx| {
            cells(cx, MapState::at((60.3, 6.0), 6.0), false)
        })
        .light_only(),
        Story::new("Map grid", "smooth", (620.0, 460.0), |_, cx| {
            cells(cx, MapState::at((60.3, 6.0), 6.0), true)
        })
        .light_only(),
        Story::new("Map grid", "turned", (620.0, 460.0), |_, cx| {
            cells(
                cx,
                MapState::looking(Camera::new((60.3, 6.0), 6.0).bearing(30.0)),
                false,
            )
        })
        .light_only(),
    ]
}

//! What a drag of the world costs a window of 1280 x 800 at two pixels a point, by zoom, under a
//! grid and as the map leans: `cargo test -p sokkel-gpui-maps --release --test pan_time`. It measures
//! and checks nothing. Without a test harness, as gpui wants the main thread.

use std::time::Instant;

use gpui::{Context, Entity, IntoElement, Render, Window, prelude::*};
use sokkel_gpui::Appearance;
use sokkel_gpui_maps::{Camera, ColorScale, GridLayer, MapGrid, MapState, MapView, Position, ZoomPitch};
use sokkel_gpui_testkit::Stage;

const FRAMES: usize = 60;
const NORWAY: Position = (66.0, 13.0);

type Dress = fn(MapView) -> MapView;

struct Page(Entity<MapState>, Dress);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        (self.1)(MapView::new(&self.0, "The world"))
    }
}

/// 4,800 cells over Norway, no two beside each other in one class.
fn grid(map: MapView) -> MapView {
    let values = (0..60).flat_map(|row| (0..80).map(move |column| f64::from((row + column) % 5)));
    let grid = MapGrid::new([0.0, 60.0, 26.0, 71.0], 80, 60, values);
    map.with(GridLayer::new(
        grid,
        ColorScale::sequential([1.0, 2.0, 3.0, 4.0], "chart-1"),
    ))
}

fn measure(name: &str, camera: Camera, dress: Dress) {
    let mut map = None;
    let mut stage = Stage::new((1280.0, 800.0), false, Appearance::default(), |_, cx| {
        let state = cx.new(|_| MapState::looking(camera));
        map = Some(state.clone());
        cx.new(|_| Page(state, dress)).into()
    });
    let map = map.expect("a map");
    let mut each = |moves: bool| {
        let mut spent = 0.0;
        for step in 1..=FRAMES {
            let (lat, lon) = camera.center;
            let center = (lat, lon + step as f64 / camera.zoom.exp2());
            stage.update(|window, cx| {
                map.update(cx, |map, cx| {
                    if moves {
                        *map = MapState::looking(Camera { center, ..camera });
                    }
                    cx.notify();
                });
                let began = Instant::now();
                window.draw(cx).clear(cx);
                spent += began.elapsed().as_secs_f64() * 1000.0;
            });
        }
        spent / FRAMES as f64
    };
    let (still, moved) = (each(false), each(true));
    println!("{name}: {still:.2} ms at rest, {moved:.2} ms moving");
}

fn main() {
    // the coasts with the most bays and islands
    for (name, center) in [("Norway", NORWAY), ("Canada", (71.0, -95.0)), ("Greece", (38.5, 24.0))] {
        for zoom in [1.0, 3.4, 3.6, 5.0, 8.0] {
            measure(&format!("{name} at zoom {zoom}"), Camera::new(center, zoom), |map| map);
        }
    }
    let near = Camera::new(NORWAY, 5.0);
    measure("a grid of 4,800 cells", near, grid);
    measure("the same turned", near.bearing(30.0), grid);
    let quay = Camera::new((60.4, 5.27), 13.0);
    measure("close in", quay, |map| map);
    measure("close in, leaning", quay, |map| {
        map.pitch_with_zoom(ZoomPitch::default())
    });
}

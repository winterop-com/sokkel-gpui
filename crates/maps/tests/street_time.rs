//! What a street map costs a window of 1280 x 800 at two pixels a point under 500 tracks that move
//! and 100 zones, by zoom, upright and turned: `cargo test -p sokkel-gpui-maps --release --test
//! street_time`. It measures and checks nothing. `STREET_TILES` names a folder of real vector tiles
//! to read in place of the invented town's, as `14-8681-4765.pbf`, round `STREET_AT=59.91,10.75`;
//! `STREET_PLAN=1` draws a made-up city of some 51,000 pieces of street the app holds itself;
//! `STREET_PICTURES` names a folder to leave pictures in. Without a test harness, as gpui wants the main thread.

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, IntoElement, Render, Task, Window, prelude::*};
use sokkel_gpui::{Appearance, Scheme, TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{
    Basemap, Camera, Credit, MapState, MapView, Position, RoadClass, Street, StreetPlan, TileId, Track, TrackLayer,
    VectorSource, Zone, ZoneLayer, arc, destination,
};
use sokkel_gpui_testkit::{Stage, town_tile};

const FRAMES: usize = 60;

fn center() -> Position {
    let given = std::env::var("STREET_AT").ok();
    let given = given.and_then(|at| at.split_once(',').map(|(a, b)| (a.parse().ok(), b.parse().ok())));
    match given {
        Some((Some(lat), Some(lon))) => (lat, lon),
        _ => (60.4, 5.27),
    }
}

struct Town(Option<PathBuf>);

impl VectorSource for Town {
    fn vector_tile(&self, id: TileId, _: &mut App) -> Task<anyhow::Result<Vec<u8>>> {
        let TileId { z, x, y } = id;
        Task::ready(match &self.0 {
            Some(folder) => std::fs::read(folder.join(format!("{z}-{x}-{y}.pbf"))).map_err(Into::into),
            None => Ok(town_tile(center(), z, x, y)),
        })
    }

    fn credits(&self) -> Vec<Credit> {
        match self.0 {
            Some(_) => vec![Credit::new("\u{a9} OpenMapTiles \u{a9} OpenStreetMap contributors")],
            None => vec![Credit::new("Tidevann Charts")],
        }
    }
}

struct Page {
    state: Entity<MapState>,
    ground: fn() -> Basemap,
    busy: bool,
    step: usize,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let map = MapView::new(&self.state, "Harbor watch").basemap((self.ground)());
        if !self.busy {
            return map;
        }
        // as wide as the view, whatever its zoom
        let reach = 40_000_000.0 / self.zoom().exp2();
        let spot = |nth: usize, turn: f64| {
            let share = ((nth as f64) * 0.618).fract();
            destination(center(), (nth as f64 * 137.5 + turn) % 360.0, reach * share.sqrt())
        };
        let zones =
            (0..100).map(|nth| Zone::new(format!("zone-{nth}"), arc(spot(nth, 60.0), reach / 24.0, 0.0, 360.0, 6)));
        let tracks = (0..500).map(|nth| {
            let id = format!("T-{nth:03}");
            let at = spot(nth, self.step as f64 * 0.05);
            Track::new(id.clone(), at, TrackAffiliation::Friend, TrackKind::Vessel)
                .heading((nth * 31 % 360) as f32)
                .label(id)
        });
        map.with(ZoneLayer::new(zones)).with(TrackLayer::new(tracks))
    }
}

impl Page {
    fn zoom(&self) -> f64 {
        ZOOM.with(std::cell::Cell::get)
    }
}

thread_local! {
    static ZOOM: std::cell::Cell<f64> = const { std::cell::Cell::new(14.0) };
}

/// A made-up city of some 51,000 pieces of street, each named, 80 meters from corner to corner.
fn city() -> &'static StreetPlan {
    static CITY: LazyLock<StreetPlan> = LazyLock::new(|| {
        let corner = |east: i32, north: i32| {
            let bent = (f64::from(north) / 9.0).sin() * 40.0;
            let up = destination(center(), 0.0, f64::from(north) * 80.0);
            destination(up, 90.0, f64::from(east) * 80.0 + bent)
        };
        let class = |nth: i32| {
            if nth % 8 == 0 {
                RoadClass::Main
            } else {
                RoadClass::Street
            }
        };
        let mut pieces = Vec::new();
        for (a, b) in (-80..80).flat_map(|a| (-80..80).map(move |b| (a, b))) {
            let along = Street::new(class(b), [corner(a, b), corner(a + 1, b)]);
            pieces.push(along.name(format!("Harbor Street {}", b + 81)));
            let across = Street::new(class(a), [corner(a, b), corner(a, b + 1)]);
            pieces.push(across.name(format!("Juniper Lane {}", a + 81)));
        }
        let (many, began) = (pieces.len(), Instant::now());
        let plan = StreetPlan::new(pieces, Credit::new("Tidevann Charts"));
        println!(
            "a plan of {many} pieces made in {:.1} ms",
            began.elapsed().as_secs_f64() * 1000.0
        );
        plan
    });
    &CITY
}

fn streets() -> Basemap {
    if std::env::var_os("STREET_PLAN").is_some() {
        return Basemap::street_plan("city", "City", city());
    }
    Basemap::streets(
        "streets",
        "Streets",
        Town(std::env::var_os("STREET_TILES").map(Into::into)),
    )
}

fn measure(name: &str, camera: Camera, ground: fn() -> Basemap, dark: bool) {
    ZOOM.with(|zoom| zoom.set(camera.zoom));
    let mut page = None;
    let look = Appearance {
        scheme: if dark { Scheme::Dark } else { Scheme::Light },
        ..Appearance::default()
    };
    let mut stage = Stage::new((1280.0, 800.0), false, look, |_, cx| {
        let state = cx.new(|_| MapState::looking(camera));
        let made = cx.new(|_| Page {
            state,
            ground,
            busy: false,
            step: 0,
        });
        page = Some(made.clone());
        made.into()
    });
    let page = page.expect("a page");
    if let Some(folder) = std::env::var_os("STREET_PICTURES").map(PathBuf::from) {
        stage.advance(Duration::from_millis(100));
        let plain = folder.join(format!("{name}{}.png", if dark { " dark" } else { "" }));
        stage.image().save(plain).expect("a picture");
        if dark {
            return;
        }
    }
    let mut each = |busy: bool, moves: bool| {
        let mut spent = Vec::new();
        for step in 1..=FRAMES {
            let (lat, lon) = camera.center;
            // four points a frame
            let center = (lat, lon + 4.0 * step as f64 * 360.0 / 512.0 / camera.zoom.exp2());
            stage.update(|window, cx| {
                page.update(cx, |page, cx| {
                    page.busy = busy;
                    page.step = step;
                    if moves {
                        page.state.update(cx, |map, cx| {
                            map.fly_to(center, None, cx);
                        });
                    }
                    cx.notify();
                });
                let began = Instant::now();
                window.draw(cx).clear(cx);
                spent.push(began.elapsed().as_secs_f64() * 1000.0);
            });
            // what comes meanwhile is taken in by the next frame, which is timed too
            stage.run_waiting();
        }
        spent.sort_by(f64::total_cmp);
        (spent[FRAMES / 2], spent[FRAMES * 95 / 100])
    };
    let said = |(half, most): (f64, f64)| format!("{half:.2} ({most:.2})");
    println!(
        "{name}: alone {} at rest, {} moving; busy {} at rest, {} moving, ms at the middle (95 of 100)",
        said(each(false, false)),
        said(each(false, true)),
        said(each(true, false)),
        said(each(true, true)),
    );
}

fn main() {
    let only: Option<f64> = std::env::var("STREET_ZOOM").ok().and_then(|zoom| zoom.parse().ok());
    for zoom in [10.0, 12.0, 14.0, 15.4, 17.0] {
        if only.is_some_and(|only| only != zoom) {
            continue;
        }
        for (turn, bearing) in [("", 0.0), (" turned", 30.0)] {
            let camera = Camera::new(center(), zoom).bearing(bearing);
            measure(&format!("streets at zoom {zoom}{turn}"), camera, streets, false);
            if std::env::var_os("STREET_PICTURES").is_some() {
                measure(&format!("streets at zoom {zoom}{turn}"), camera, streets, true);
            }
        }
        measure(
            &format!("no ground at zoom {zoom}"),
            Camera::new(center(), zoom),
            Basemap::blank,
            false,
        );
    }
}

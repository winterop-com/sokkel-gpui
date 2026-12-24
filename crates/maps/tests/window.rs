//! What a map does in a window with positions that are none, tiles that are slow or gone, and the
//! focus. `cargo test -p sokkel-gpui-maps --test window -- tiles` runs those whose name holds
//! "tiles".

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Pixels, SharedString, Task, div, point, prelude::*, px};
use image::RgbaImage;
use sokkel_gpui::{Button, TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{
    Basemap, BoundaryLayer, Camera, ColorScale, CoverageLayer, CoverageSweep, Credit, DrawnArea, LinkLayer, MapArea,
    MapControls, MapEvent, MapFeature, MapFollow, MapLegend, MapLink, MapPopup, MapState, MapView, PointLayer,
    Position, RangeRings, SensorCone, TileError, TileId, TileSource, Track, TrackCluster, TrackLayer, Zone, ZoneLayer,
};
use sokkel_gpui_testkit::{Held, Stage, Test, run, stage};

const TESTS: &[Test] = &[
    (
        "a_position_that_is_none_moves_nothing",
        a_position_that_is_none_moves_nothing,
    ),
    (
        "a_layer_leaves_out_what_has_no_place",
        a_layer_leaves_out_what_has_no_place,
    ),
    (
        "a_frame_asked_for_before_the_first_draw",
        a_frame_asked_for_before_the_first_draw,
    ),
    ("quick_turns_add_up", quick_turns_add_up),
    ("a_low_map_is_as_low_as_asked", a_low_map_is_as_low_as_asked),
    ("following_is_let_go_of_once", following_is_let_go_of_once),
    (
        "a_map_over_the_window_keeps_the_focus",
        a_map_over_the_window_keeps_the_focus,
    ),
    (
        "tiles_are_asked_for_a_few_at_a_time",
        tiles_are_asked_for_a_few_at_a_time,
    ),
    ("tiles_on_the_way_are_not_asked_for", tiles_on_the_way_are_not_asked_for),
    ("tiles_come_back_after_a_tunnel", tiles_come_back_after_a_tunnel),
    ("tiles_of_a_busy_source_wait", tiles_of_a_busy_source_wait),
    ("tiles_of_another_source_are_new", tiles_of_another_source_are_new),
    ("tiles_lie_under_a_turned_map", tiles_lie_under_a_turned_map),
    ("the_keyboard_chooses_a_track", the_keyboard_chooses_a_track),
    ("a_press_chooses_an_area", a_press_chooses_an_area),
    ("a_press_on_a_count_comes_in", a_press_on_a_count_comes_in),
    ("a_popup_closes_on_escape", a_popup_closes_on_escape),
    ("a_narrow_map_folds_its_legend", a_narrow_map_folds_its_legend),
    ("a_legend_leaves_out_long_breaks", a_legend_leaves_out_long_breaks),
    ("a_map_becomes_a_globe_and_back", a_map_becomes_a_globe_and_back),
    ("a_place_out_of_view_is_brought_in", a_place_out_of_view_is_brought_in),
    (
        "a_picture_holds_the_ground_and_its_layers",
        a_picture_holds_the_ground_and_its_layers,
    ),
    (
        "tiles_that_fail_leave_the_other_ground",
        tiles_that_fail_leave_the_other_ground,
    ),
];

fn main() {
    run(TESTS);
}

const HARBOR: Position = (60.4, 5.27);
const BAD: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

fn the_keyboard_chooses_a_track() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 9.0), |map, _| {
        let tracks = [("ada", 5.27), ("grace", 5.5), ("linus", 5.0)];
        let track = |(id, lon)| Track::new(id, (HARBOR.0, lon), TrackAffiliation::Friend, TrackKind::Vessel);
        map.controls(MapControls::none())
            .with(TrackLayer::new(tracks.map(track)))
    });
    let chosen = |stage: &mut Stage| stage.update(|_, cx| state.read(cx).selected().cloned());
    stage.keys("tab tab tab enter");
    assert_eq!(chosen(&mut stage).as_deref(), Some("ada"), "the one in the middle");
    stage.keys("right enter");
    assert_eq!(chosen(&mut stage).as_deref(), Some("grace"));
    stage.keys("left left enter");
    assert_eq!(chosen(&mut stage).as_deref(), Some("linus"));
}

fn chosen(stage: &mut Stage, map: &Entity<MapState>) -> Option<SharedString> {
    stage.update(|_, cx| map.read(cx).selected().cloned())
}

fn middle(stage: &mut Stage, map: &Entity<MapState>) -> gpui::Point<Pixels> {
    stage.update(|_, cx| map.read(cx).projection().expect("a size").bounds.center())
}

/// Squares two degrees wide side by side, the first round the harbor.
fn squares() -> Vec<MapFeature> {
    let square = |(id, west): (&'static str, f64)| {
        let corners = [(59.4, west), (59.4, west + 2.0), (61.4, west + 2.0), (61.4, west)];
        MapFeature::area(id, corners).label(id)
    };
    [("near", 4.27), ("far", 6.27)].map(square).into()
}

fn a_press_chooses_an_area() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), |map, _| {
        let broken = MapFeature::area("broken", [(f64::NAN, 1.0), (2.0, 2.0)]);
        map.controls(MapControls::none())
            .with(BoundaryLayer::new([squares(), vec![broken]].concat()))
    });
    let at = middle(&mut stage, &state);
    stage.press_at(at, 1);
    assert_eq!(chosen(&mut stage, &state).as_deref(), Some("near"));
    stage.press_at(at + point(px(230.0), px(0.0)), 1);
    assert_eq!(chosen(&mut stage, &state).as_deref(), Some("far"));
}

fn a_press_on_a_count_comes_in() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), |map, _| {
        let stop = |nth: i32| MapFeature::point(format!("stop-{nth}"), (HARBOR.0, HARBOR.1 + f64::from(nth) * 0.02));
        map.controls(MapControls::none())
            .with(PointLayer::new((-3..=3).map(stop).collect::<Vec<_>>()).cluster(TrackCluster::default()))
    });
    let at = middle(&mut stage, &state);
    stage.press_at(at, 1);
    settled(&mut stage);
    assert!(camera(&mut stage, &state).zoom > 9.0);
    assert_eq!(chosen(&mut stage, &state), None);
}

fn a_popup_closes_on_escape() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), |map, cx| {
        let state = map.state().clone();
        let map = map.with(BoundaryLayer::new(squares()));
        if state.read(cx).selected().is_none() {
            return map;
        }
        let close = move |_: &mut gpui::Window, cx: &mut App| state.update(cx, |state, cx| state.select(None, cx));
        map.with(
            MapPopup::new("Near waters", HARBOR)
                .row("Depth", "40 m")
                .on_close(close),
        )
    });
    let at = middle(&mut stage, &state);
    stage.press_at(at + point(px(0.0), px(40.0)), 1);
    assert!(stage.has("Near waters"));
    // it is not looked through
    let card = stage.find("Near waters").center();
    stage.press_at(card, 1);
    assert!(stage.has("Near waters"));
    stage.keys("escape");
    assert!(!stage.has("Near waters"));
    stage.press_at(at + point(px(0.0), px(40.0)), 1);
    stage.click("Close");
    assert!(!stage.has("Near waters"));
}

fn a_narrow_map_folds_its_legend() {
    let legend = || {
        MapLegend::new()
            .title("Depots")
            .scale(ColorScale::plain_categories([("open", "Open")]))
    };
    let (mut stage, _, _) = map(MapState::at(HARBOR, 7.0), move |map, _| map.with(legend()));
    assert!(stage.has("Open"));
    let (mut stage, _) = stage_of_width(300.0, move |map| map.with(legend()));
    assert!(!stage.has("Open"));
    stage.click("Depots");
    assert!(stage.has("Open"));
    stage.click("Hide the legend");
    assert!(!stage.has("Open"));
}

fn a_legend_leaves_out_long_breaks() {
    let legend = |unit: &'static str| {
        let scale = ColorScale::sequential([1.0, 2.0, 3.0, 4.0], "chart-1");
        MapLegend::new().scale(scale.format(move |mark| format!("{mark}{unit}")))
    };
    let (mut stage, _) = stage_of_width(600.0, move |map| map.with(legend("")));
    assert!(["1", "2", "3", "4"].iter().all(|mark| stage.has(mark)));
    let (mut stage, _) = stage_of_width(600.0, move |map| map.with(legend(" parcels")));
    assert!(stage.has("1 parcels") && !stage.has("2 parcels"));
}

/// A map so wide.
fn stage_of_width(width: f32, build: impl Fn(MapView) -> MapView + 'static) -> (Stage, Entity<MapState>) {
    let made: Rc<RefCell<Option<Entity<MapState>>>> = Rc::default();
    let held = made.clone();
    let (stage, _) = stage((), move |_, _, cx: &mut Context<Held<()>>| {
        let map = held
            .borrow_mut()
            .get_or_insert_with(|| cx.new(|_| MapState::at(HARBOR, 7.0)))
            .clone();
        div()
            .w(px(width))
            .h(px(400.0))
            .child(build(MapView::new(&map, "Harbor watch")))
    });
    let map = made.borrow().clone().expect("a map");
    (stage, map)
}

fn a_map_becomes_a_globe_and_back() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 6.0), |map, _| {
        map.controls(MapControls {
            globe: true,
            ..MapControls::default()
        })
    });
    let globe = |stage: &mut Stage| stage.update(|_, cx| state.read(cx).is_globe());
    assert!(!globe(&mut stage));
    stage.click("View as a globe");
    settled(&mut stage);
    assert!(globe(&mut stage));
    assert!(camera(&mut stage, &state).zoom < 3.0, "the whole of it");
    stage.click("View as a flat map");
    settled(&mut stage);
    assert!(!globe(&mut stage));
    assert!((camera(&mut stage, &state).zoom - 6.0).abs() < 1e-6);
}

fn a_place_out_of_view_is_brought_in() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), |map, _| map);
    let reveal = |stage: &mut Stage, at: Position, least: f64| {
        stage.update(|_, cx| state.update(cx, |state, cx| state.reveal(at, least, cx)));
        settled(stage);
        camera(stage, &state)
    };
    assert_eq!(reveal(&mut stage, (60.5, 5.4), 5.0).center, HARBOR, "in view already");
    assert_eq!(reveal(&mut stage, (57.0, 9.9), 5.0).zoom, 7.0);
    let near = reveal(&mut stage, (57.0, 9.9), 9.0);
    assert!((near.center.0 - 57.0).abs() < 1e-6 && near.zoom == 9.0);
}

fn a_picture_holds_the_ground_and_its_layers() {
    let service = Rc::new(Service::default());
    let source = service.clone();
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        let red = gpui::rgb(0xff_00_00).into();
        let own = |color: gpui::Hsla| ColorScale::categories([("a", "A", color)]);
        let near = squares().remove(0).value("a");
        map.basemap(chart(&source, "one", usize::MAX))
            .with(BoundaryLayer::new(vec![near]).scale(own(red)))
    });
    stage.settle();
    let mut asked = stage.update(|_, cx| state.update(cx, |state, cx| state.picture(cx)));
    stage.settle();
    let made = smol::block_on(smol::future::poll_once(&mut asked))
        .expect("drawn")
        .expect("a picture");
    let png = stage.update(|_, cx| made.png(cx)).expect("a PNG");
    if let Ok(path) = std::env::var("MAP_PICTURE") {
        std::fs::write(path, &png).unwrap();
    }
    let image = image::load_from_memory(&png).expect("a PNG").to_rgba8();
    let at = |x: f32, y: f32| {
        let place = |share: f32, side: u32| ((side as f32 * share) as u32).min(side - 1);
        image.get_pixel(place(x, image.width()), place(y, image.height())).0
    };
    let [r, _, b, a] = at(0.5, 0.5);
    assert!(r > 200 && b < 80 && a == 255, "the area over the ground");
    assert_eq!(at(0.05, 0.1), [90, 120, 200, 255], "the tiles");
    assert!(at(0.99, 0.985)[0] > 150, "who they come from, on the card");
}

fn tiles_that_fail_leave_the_other_ground() {
    let service = Rc::new(Service::default());
    *service.fails.borrow_mut() = Some(|| anyhow::anyhow!("no way out"));
    let source = service.clone();
    let (mut stage, _, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        map.basemap(chart(&source, "one", usize::MAX))
            .fallback(Basemap::world())
    });
    for _ in 0..10 {
        stage.advance(Duration::from_secs(61));
    }
    assert!(!stage.has("Try again") && !stage.has("Tidevann Charts"));
    *service.fails.borrow_mut() = None;
    stage.advance(Duration::from_secs(61));
    stage.settle();
    assert!(stage.has("Tidevann Charts"), "the tiles are back");
}

type Shown = (Stage, Entity<MapState>, Rc<Cell<usize>>);

/// A map in a window, with what `build` puts on it, and how many times it was drawn.
fn map(state: MapState, build: impl Fn(MapView, &mut App) -> MapView + 'static) -> Shown {
    prepared(state, |_, _| {}, build)
}

/// As [`map`], with something done to the state as soon as it is made.
fn prepared(
    state: MapState,
    first: impl FnOnce(&Entity<MapState>, &mut App) + 'static,
    build: impl Fn(MapView, &mut App) -> MapView + 'static,
) -> Shown {
    let made: Rc<RefCell<Option<Entity<MapState>>>> = Rc::default();
    let draws = Rc::new(Cell::new(0));
    let start = RefCell::new(Some((state, first)));
    let (held, drawn) = (made.clone(), draws.clone());
    let (stage, _) = stage((), move |_, _, cx: &mut Context<Held<()>>| {
        drawn.set(drawn.get() + 1);
        if let Some((state, first)) = start.borrow_mut().take() {
            let map = cx.new(|_| state);
            first(&map, cx);
            *held.borrow_mut() = Some(map);
        }
        let map = held.borrow().clone().expect("a map");
        div()
            .size_full()
            .child(Button::new("before", "Before"))
            .child(div().h(px(400.0)).child(build(MapView::new(&map, "Harbor watch"), cx)))
            .child(Button::new("after", "After"))
    });
    let map = made.borrow().clone().expect("a map");
    (stage, map, draws)
}

fn camera(stage: &mut Stage, map: &Entity<MapState>) -> Camera {
    stage.update(|_, cx| map.read(cx).camera())
}

fn settled(stage: &mut Stage) {
    for _ in 0..20 {
        stage.advance(Duration::from_millis(100));
    }
}

fn a_position_that_is_none_moves_nothing() {
    for bad in BAD {
        let place: Rc<Cell<Position>> = Rc::new(Cell::new(HARBOR));
        let followed = place.clone();
        let (mut stage, map, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
            map.with(MapFollow::new(followed.get(), "Ferry"))
        });
        settled(&mut stage);
        let told = Rc::new(Cell::new(0));
        let counts = told.clone();
        stage.update(|_, cx| {
            cx.subscribe(&map, move |_, event, _| {
                if matches!(event, MapEvent::Moved { .. }) {
                    counts.set(counts.get() + 1);
                }
            })
            .detach();
        });
        let before = camera(&mut stage, &map);
        place.set((bad, 5.0));
        stage.update(|_, cx| {
            map.update(cx, |map, cx| {
                map.fly_to((60.0, bad), Some(8.0), cx);
                map.fly_to((60.0, 5.0), Some(f64::NAN), cx);
                map.frame([4.0, bad, 6.0, 61.0], 24.0, 9.0, cx);
                map.set_bounds(Some([4.0, 59.0, bad, 61.0]), cx);
                map.turn_to(bad, cx);
                cx.notify();
            })
        });
        settled(&mut stage);
        assert_eq!(camera(&mut stage, &map), before);
        assert_eq!(told.get(), 0);
        let nowhere = MapState::looking(Camera::new((bad, 0.0), 3.0));
        assert_eq!(nowhere.camera(), MapState::new().camera());
    }
}

fn a_layer_leaves_out_what_has_no_place() {
    for bad in BAD {
        let (mut stage, map, _) = map(MapState::new(), move |map, _| {
            let cone = |id: &'static str, range, bearing| SensorCone::new(id, HARBOR, range).wedge(bearing, 60.0);
            let track = |id: &'static str, at| {
                Track::new(id, at, TrackAffiliation::Friend, TrackKind::Vessel).label("Ferry\nnumber two")
            };
            let ring = vec![(60.0, 5.0), (60.0, 6.0), (61.0, 6.0)];
            let bad_ring = vec![(60.0, 5.0), (bad, 6.0), (61.0, bad)];
            let zone = |id: &'static str, polygon| Zone::polygons(id, vec![polygon]).label("Closed\r\narea");
            map.with(
                CoverageLayer::new([cone("a", bad, 0.0), cone("b", 9000.0, bad), cone("c", 9000.0, 20.0)])
                    .rings([RangeRings::new("rings", HARBOR, [bad, 20_000.0]).label_bearing(bad)])
                    .sweep(CoverageSweep::default()),
            )
            .with(ZoneLayer::new([
                zone("open", vec![bad_ring.clone()]),
                zone("holed", vec![ring, bad_ring]),
            ]))
            .with(LinkLayer::new([MapLink::new("link", HARBOR, (60.0, bad))]).measure(true))
            .with(TrackLayer::new([
                track("a", (bad, 5.0)),
                track("b", HARBOR).heading(f32::NAN).speed(bad),
            ]))
            .with(MapArea::new().area(Some(DrawnArea::circle(HARBOR, bad))))
        });
        settled(&mut stage);
        let camera = camera(&mut stage, &map);
        assert!(camera.zoom > 5.0 && (camera.center.0 - 60.4).abs() < 1.0, "{camera:?}");
    }
}

fn a_frame_asked_for_before_the_first_draw() {
    let ask = |map: &Entity<MapState>, cx: &mut App| {
        map.update(cx, |map, cx| map.frame([5.0, 60.0, 6.0, 61.0], 24.0, 14.0, cx));
    };
    let (mut stage, map, _) = prepared(MapState::new(), ask, |map, _| map);
    settled(&mut stage);
    let camera = camera(&mut stage, &map);
    assert!(camera.zoom > 6.0 && (camera.center.1 - 5.5).abs() < 0.01, "{camera:?}");
}

fn quick_turns_add_up() {
    let (mut stage, map, _) = map(MapState::at(HARBOR, 7.0), |map, _| map.controls(MapControls::none()));
    stage.keys("tab tab");
    stage.keys("shift-left shift-left shift-left");
    settled(&mut stage);
    assert!((camera(&mut stage, &map).bearing - 45.0).abs() < 1e-6);
}

fn a_low_map_is_as_low_as_asked() {
    let (mut stage, map, _) = map(MapState::at(HARBOR, 7.0), |map, _| map.height(px(200.0)));
    let tall: Pixels = stage.update(|_, cx| map.read(cx).projection().expect("a size").bounds.size.height);
    assert!(tall <= px(200.0), "{tall:?}");
}

fn following_is_let_go_of_once() {
    let told = Rc::new(Cell::new(0));
    let counts = told.clone();
    let (mut stage, _, draws) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        let counts = counts.clone();
        map.with(MapFollow::new(HARBOR, "Ferry").on_release(move |_, _, _| counts.set(counts.get() + 1)))
    });
    settled(&mut stage);
    let (from, before) = (point(px(200.0), px(200.0)), draws.get());
    stage.drag_and_hold(from, from + point(px(60.0), px(0.0)));
    for step in 0..5 {
        stage.move_to(from + point(px(70.0 + step as f32 * 10.0), px(0.0)));
    }
    assert!(draws.get() > before + 2);
    assert_eq!(told.get(), 1);
}

fn a_map_over_the_window_keeps_the_focus() {
    let (mut stage, map, _) = map(MapState::at(HARBOR, 7.0), |map, _| map);
    let is_full = |stage: &mut Stage| stage.update(|_, cx| map.read(cx).is_full());
    stage.click("Full screen");
    assert!(is_full(&mut stage));
    // however far Tab goes it stays on the map, whose Escape leaves
    for tabs in [0, 1, 6, 9] {
        if !is_full(&mut stage) {
            stage.click("Full screen");
        }
        (0..tabs).for_each(|_| stage.keys("tab"));
        stage.keys("escape");
        assert!(!is_full(&mut stage), "after {tabs} tabs");
    }
    // the focus is back on the button that opened it
    stage.keys("enter");
    assert!(is_full(&mut stage));
}

/// What a test's source was asked, and what it answers.
#[derive(Default)]
struct Service {
    asked: RefCell<Vec<TileId>>,
    open: Cell<usize>,
    most: Cell<usize>,
    slow: Cell<bool>,
    fails: RefCell<Option<fn() -> anyhow::Error>>,
}

struct Source {
    service: Rc<Service>,
    key: &'static str,
    at_once: usize,
}

/// One less open when the call ends, however it ends.
struct Open(Rc<Service>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.set(self.0.open.get() - 1);
    }
}

impl TileSource for Source {
    fn tile(&self, id: TileId, cx: &mut App) -> Task<anyhow::Result<RgbaImage>> {
        let service = self.service.clone();
        service.asked.borrow_mut().push(id);
        service.open.set(service.open.get() + 1);
        service.most.set(service.most.get().max(service.open.get()));
        let open = Open(service.clone());
        let (fails, slow) = (*service.fails.borrow(), service.slow.get());
        cx.spawn(async move |cx| {
            let _open = open;
            if slow {
                cx.background_executor().timer(Duration::from_millis(200)).await;
            }
            match fails {
                Some(why) => Err(why()),
                None => Ok(RgbaImage::from_pixel(4, 4, image::Rgba([90, 120, 200, 255]))),
            }
        })
    }

    fn credits(&self) -> Vec<Credit> {
        vec![Credit::new("Tidevann Charts").href("https://tidevann.example")]
    }

    fn at_once(&self) -> usize {
        self.at_once
    }

    fn key(&self) -> SharedString {
        self.key.into()
    }
}

fn chart(service: &Rc<Service>, key: &'static str, at_once: usize) -> Basemap {
    let service = service.clone();
    Basemap::tiles("chart", "Chart", Source { service, key, at_once })
}

fn tiled(state: MapState, service: &Rc<Service>, at_once: usize) -> Shown {
    let service = service.clone();
    map(state, move |map, _| map.basemap(chart(&service, "one", at_once)))
}

fn tiles_are_asked_for_a_few_at_a_time() {
    let service = Rc::new(Service::default());
    service.slow.set(true);
    let (mut stage, _, _) = tiled(MapState::at(HARBOR, 7.0), &service, 3);
    assert_eq!(service.open.get(), 3);
    settled(&mut stage);
    settled(&mut stage);
    let asked = service.asked.borrow();
    assert_eq!((service.open.get(), service.most.get()), (0, 3));
    assert!(asked.len() > 6);
    assert_eq!(asked.iter().collect::<HashSet<_>>().len(), asked.len(), "each once");
}

fn tiles_on_the_way_are_not_asked_for() {
    let service = Rc::new(Service::default());
    service.slow.set(true);
    let (mut stage, map, _) = tiled(MapState::at(HARBOR, 3.0), &service, usize::MAX);
    let left = service.open.get();
    assert!(left > 0);
    stage.update(|_, cx| map.update(cx, |map, cx| map.fly_to((58.9, 5.7), Some(12.0), cx)));
    stage.advance(Duration::from_millis(16));
    settled(&mut stage);
    assert_eq!(service.open.get(), 0);
    let depths: HashSet<u8> = service.asked.borrow().iter().map(|id| id.z).collect();
    assert_eq!(depths, HashSet::from([4, 13]));
}

fn tiles_come_back_after_a_tunnel() {
    let service = Rc::new(Service::default());
    *service.fails.borrow_mut() = Some(|| anyhow::anyhow!("no way out"));
    let (mut stage, _, _) = tiled(MapState::at(HARBOR, 7.0), &service, usize::MAX);
    for _ in 0..10 {
        stage.advance(Duration::from_secs(61));
    }
    assert!(stage.has("Try again"));
    let before = service.asked.borrow().len();
    stage.advance(Duration::from_secs(30));
    assert_eq!(service.asked.borrow().len(), before);
    *service.fails.borrow_mut() = None;
    stage.advance(Duration::from_secs(31));
    stage.settle();
    assert!(service.asked.borrow().len() > before);
    assert!(!stage.has("Try again"));
    // and what there is none of is left alone
    let service = Rc::new(Service::default());
    *service.fails.borrow_mut() = Some(|| TileError::Missing.into());
    let (mut stage, _, _) = tiled(MapState::at(HARBOR, 7.0), &service, usize::MAX);
    let before = service.asked.borrow().len();
    for _ in 0..5 {
        stage.advance(Duration::from_secs(100));
    }
    assert_eq!(service.asked.borrow().len(), before);
}

fn tiles_of_a_busy_source_wait() {
    let service = Rc::new(Service::default());
    *service.fails.borrow_mut() = Some(|| TileError::Busy(Duration::from_secs(90)).into());
    let (mut stage, _, _) = tiled(MapState::at(HARBOR, 7.0), &service, 2);
    assert_eq!(service.asked.borrow().len(), 2);
    *service.fails.borrow_mut() = None;
    stage.advance(Duration::from_secs(80));
    assert_eq!(service.asked.borrow().len(), 2);
    stage.advance(Duration::from_secs(11));
    stage.settle();
    assert!(service.asked.borrow().len() > 6);
}

fn tiles_of_another_source_are_new() {
    let service = Rc::new(Service::default());
    let day: Rc<Cell<&'static str>> = Rc::new(Cell::new("monday"));
    let (given, shown) = (service.clone(), day.clone());
    let (mut stage, map, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        map.basemap(chart(&given, shown.get(), usize::MAX))
    });
    let first = service.asked.borrow().clone();
    day.set("tuesday");
    stage.update(|_, cx| map.update(cx, |_, cx| cx.notify()));
    stage.settle();
    let asked = service.asked.borrow();
    assert_eq!(asked.len(), first.len() * 2);
    assert_eq!(asked[first.len()..], first[..]);
}

fn tiles_lie_under_a_turned_map() {
    let service = Rc::new(Service::default());
    let (mut stage, map, _) = tiled(
        MapState::looking(Camera::new(HARBOR, 7.0).bearing(30.0)),
        &service,
        usize::MAX,
    );
    stage.settle();
    // the ground is there: the source's blue in the middle of the map
    let middle = |stage: &mut Stage| {
        let at = stage.update(|_, cx| map.read(cx).projection().expect("a size").bounds.center());
        let image = stage.image();
        let scale = image.width() as f32 / stage.update(|window, _| window.viewport_size().width.as_f32());
        image
            .get_pixel((at.x.as_f32() * scale) as u32, (at.y.as_f32() * scale) as u32)
            .0
    };
    let blue = |[r, _, b, _]: [u8; 4]| b > r;
    assert!(blue(middle(&mut stage)));
    stage.keys("tab tab shift-left");
    settled(&mut stage);
    assert!(blue(middle(&mut stage)));
}

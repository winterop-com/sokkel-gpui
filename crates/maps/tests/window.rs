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
    Basemap, BasemapItem, BoundaryLayer, Camera, ColorScale, CoverageLayer, CoverageSweep, Credit, DrawnArea,
    GridLayer, LayerOpacity, LayerShown, LinkLayer, MapArea, MapControls, MapCorner, MapEvent, MapFeature, MapFollow,
    MapGrid, MapLayerItem, MapLayerList, MapLegend, MapLink, MapMiddle, MapPopup, MapState, MapView, Period,
    PeriodSlider, PointLayer, PointMoved, Position, RangeRings, RoadClass, SensorCone, Street, StreetPlan, TileError,
    TileId, TileSource, Track, TrackCluster, TrackLayer, VectorSource, Zone, ZoneLayer, ZoomPitch, destination,
};
use sokkel_gpui_testkit::{Held, Stage, Test, run, stage, town_tile};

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
        "the_middle_is_taken_without_a_pointer",
        the_middle_is_taken_without_a_pointer,
    ),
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
    ("streets_ask_for_a_tile_once", streets_ask_for_a_tile_once),
    ("streets_say_which_tiles_failed", streets_say_which_tiles_failed),
    ("own_streets_are_named_and_credited", own_streets_are_named_and_credited),
    (
        "streets_wear_the_scheme_of_the_page",
        streets_wear_the_scheme_of_the_page,
    ),
    ("a_map_leans_close_in", a_map_leans_close_in),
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
    ("a_hidden_ground_asks_for_no_tiles", a_hidden_ground_asks_for_no_tiles),
    ("a_grid_lies_where_its_cells_are", a_grid_lies_where_its_cells_are),
    ("a_press_tells_where_it_was", a_press_tells_where_it_was),
    ("a_point_is_moved_by_hand", a_point_is_moved_by_hand),
    ("a_fit_keeps_clear_of_the_corners", a_fit_keeps_clear_of_the_corners),
    ("periods_play_to_the_last", periods_play_to_the_last),
    ("a_list_shows_and_fades_layers", a_list_shows_and_fades_layers),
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

fn a_map_leans_close_in() {
    let (mut stage, state, _) = map(MapState::at(HARBOR, 9.0), |map, _| {
        map.pitch_with_zoom(ZoomPitch::default())
    });
    // how much wider the ground is at the head of the map than at its foot
    let lean = |stage: &mut Stage| {
        stage.update(|_, cx| {
            let map = state.read(cx).projection().expect("a size");
            let across = |from, to| {
                let (from, to): (Position, Position) = (map.position(from), map.position(to));
                to.1 - from.1
            };
            let b = map.bounds;
            across(b.origin, b.top_right()) / across(b.bottom_left(), b.bottom_right())
        })
    };
    assert!((lean(&mut stage) - 1.0).abs() < 1e-6, "from straight above");
    stage.update(|_, cx| state.update(cx, |state, cx| state.fly_to(HARBOR, Some(14.0), cx)));
    settled(&mut stage);
    assert!(lean(&mut stage) > 1.8);
    // the place under the hand stays there
    let (from, to) = (point(px(200.0), px(250.0)), point(px(320.0), px(140.0)));
    let place = |stage: &mut Stage, at| stage.update(|_, cx| state.read(cx).projection().expect("a size").position(at));
    let held = place(&mut stage, from);
    stage.drag_and_hold(from, to);
    let now = place(&mut stage, to);
    assert!(
        (held.0 - now.0).abs() < 1e-6 && (held.1 - now.1).abs() < 1e-6,
        "{held:?} {now:?}"
    );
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

fn a_hidden_ground_asks_for_no_tiles() {
    let service = Rc::new(Service::default());
    let (source, opacity) = (service.clone(), Rc::new(Cell::new(0.0)));
    let shown = opacity.clone();
    let (mut stage, _, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        map.basemap(chart(&source, "one", usize::MAX))
            .basemap_opacity(shown.get())
    });
    stage.settle();
    assert!(service.asked.borrow().is_empty() && !stage.has("Tidevann Charts"));
    opacity.set(0.4);
    stage.update(|window, _| window.refresh());
    stage.settle();
    assert!(!service.asked.borrow().is_empty() && stage.has("Tidevann Charts"));
}

fn a_grid_lies_where_its_cells_are() {
    let red = gpui::rgb(0xff_00_00).into();
    let blue: gpui::Hsla = gpui::rgb(0x00_00_ff).into();
    for (bearing, smooth) in [(0.0, false), (0.0, true), (90.0, false)] {
        let state = MapState::looking(Camera::new(HARBOR, 6.0).bearing(bearing));
        let (mut stage, state, _) = map(state, move |map, _| {
            // west of the harbor red, and nothing told east of it
            let bounds = [HARBOR.1 - 6.0, HARBOR.0 - 3.0, HARBOR.1 + 6.0, HARBOR.0 + 3.0];
            let grid = MapGrid::new(bounds, 2, 1, [Some(1.0), None]);
            let scale = ColorScale::sequential([5.0], "chart-2").colors([red, blue]);
            map.basemap(Basemap::blank())
                .with(GridLayer::new(grid, scale).smooth(smooth).opacity(1.0))
        });
        let mut asked = stage.update(|_, cx| state.update(cx, |state, cx| state.picture(cx)));
        stage.settle();
        let made = smol::block_on(smol::future::poll_once(&mut asked))
            .expect("drawn")
            .expect("a picture");
        let png = stage.update(|_, cx| made.png(cx)).expect("a PNG");
        let image = image::load_from_memory(&png).expect("a PNG").to_rgba8();
        let red_at = |x: f32, y: f32| {
            let [r, g, _, _] = image
                .get_pixel((image.width() as f32 * x) as u32, (image.height() as f32 * y) as u32)
                .0;
            r > 240 && g < 20
        };
        // with east up, west is down
        let (west, east) = if bearing == 0.0 {
            ((0.04, 0.5), (0.96, 0.5))
        } else {
            ((0.5, 0.65), (0.5, 0.35))
        };
        assert!(red_at(west.0, west.1), "{bearing} {smooth}");
        assert!(!red_at(east.0, east.1), "{bearing} {smooth}");
    }
}

fn a_press_tells_where_it_was() {
    let heard: Rc<Cell<Option<Position>>> = Rc::default();
    let tell = heard.clone();
    let (mut stage, state, _) = map(MapState::at(HARBOR, 7.0), move |map, _| {
        let tell = tell.clone();
        map.with(BoundaryLayer::new(squares()))
            .on_press(move |at, _, _| tell.set(Some(*at)))
    });
    let at = middle(&mut stage, &state);
    stage.press_at(at, 1);
    let (lat, lon) = heard.get().expect("a place");
    assert!((lat - HARBOR.0).abs() < 1e-6 && (lon - HARBOR.1).abs() < 1e-6);
    assert_eq!(
        chosen(&mut stage, &state).as_deref(),
        Some("near"),
        "the area hears it too"
    );
}

fn a_point_is_moved_by_hand() {
    let heard: Rc<RefCell<Vec<PointMoved>>> = Rc::default();
    let tell = heard.clone();
    let (mut stage, state, _) = map(MapState::at(HARBOR, 9.0), move |map, _| {
        let tell = tell.clone();
        let points =
            [("buoy", HARBOR.1), ("pier", HARBOR.1 + 0.3)].map(|(id, lon)| MapFeature::point(id, (HARBOR.0, lon)));
        let layer = PointLayer::new(points)
            .draggable_where(|one| one.id == "buoy")
            .on_position_change(move |moved, _, _| tell.borrow_mut().push(moved.clone()));
        map.controls(MapControls::none()).with(layer)
    });
    let at = middle(&mut stage, &state);
    let by = point(px(60.0), px(0.0));
    let east = |stage: &mut Stage, at| {
        let map = stage.update(|_, cx| state.read(cx).projection().expect("a size"));
        map.position(at).1
    };
    // put back, it was never moved
    stage.drag_and_hold(at, at + by);
    stage.keys("escape");
    stage.let_go();
    assert!(heard.borrow().is_empty());
    stage.drag(at, at + by);
    let moved = heard.borrow().last().cloned().expect("it was moved");
    assert_eq!(moved.id, "buoy");
    assert!((moved.at.1 - east(&mut stage, at + by)).abs() < 1e-6, "{moved:?}");
    assert_eq!(camera(&mut stage, &state).center, HARBOR, "the map stays");
    // it is where it was put, and a press on it selects it
    stage.press_at(at, 1);
    assert_eq!(chosen(&mut stage, &state), None);
    stage.press_at(at + by, 1);
    assert_eq!(chosen(&mut stage, &state).as_deref(), Some("buoy"));
    stage.keys("right");
    let nudged = heard.borrow().last().cloned().expect("nudged").at.1;
    assert!(nudged > moved.at.1 && heard.borrow().len() == 2);
    // the other stays, and the map goes in its place
    let pier = stage.update(|_, cx| state.read(cx).projection().unwrap().at((HARBOR.0, HARBOR.1 + 0.3)));
    stage.drag(pier, pier + point(px(0.0), px(50.0)));
    assert_eq!(heard.borrow().len(), 2);
    assert_ne!(camera(&mut stage, &state).center, HARBOR);
}

fn a_fit_keeps_clear_of_the_corners() {
    let (mut stage, state, _) = map(MapState::new(), |map, _| {
        let card = div().w(px(200.0)).h(px(380.0));
        map.controls(MapControls::none())
            .with(BoundaryLayer::new(squares()))
            .with(sokkel_gpui_maps::MapOverlay::new(MapCorner::TopLeft, card))
    });
    settled(&mut stage);
    let (left, shows) = stage.update(|_, cx| {
        let map = state.read(cx).projection().expect("a size");
        (
            map.at((60.4, 4.27)).x - map.bounds.left(),
            map.at((60.4, 8.27)).x < map.bounds.right(),
        )
    });
    assert!(left >= px(219.0) && shows, "{left:?}");
    // a place under the card is brought out from under it
    let under = stage.update(|_, cx| {
        let map = state.read(cx).projection().expect("a size");
        map.position(map.bounds.origin + point(px(150.0), px(200.0)))
    });
    let before = camera(&mut stage, &state).center;
    stage.update(|_, cx| state.update(cx, |state, cx| state.reveal(under, 0.0, cx)));
    settled(&mut stage);
    assert_ne!(camera(&mut stage, &state).center, before);
}

fn periods_play_to_the_last() {
    let (mut stage, held) = stage(SharedString::from("b"), |shown, _, cx| {
        let periods = ["a", "b", "c"].map(|id| Period::new(id, format!("Month {id}")));
        PeriodSlider::new("month", "Month", periods)
            .value(shown.clone())
            .on_change(cx.listener(|shown: &mut Held<SharedString>, id: &SharedString, _, cx| {
                shown.state = id.clone();
                cx.notify();
            }))
    });
    let shown = |stage: &mut Stage| stage.update(|_, cx| held.read(cx).state.clone());
    let wait = |stage: &mut Stage, ms| stage.advance(Duration::from_millis(ms));
    stage.click("Play");
    wait(&mut stage, 700);
    // drawn again, it still waits from when it began
    stage.update(|_, cx| held.update(cx, |_, cx| cx.notify()));
    wait(&mut stage, 600);
    assert_eq!(shown(&mut stage), "c");
    assert!(stage.has("Play"), "it stops at the last");
    wait(&mut stage, 5000);
    assert_eq!(shown(&mut stage), "c");
    stage.click("Play");
    assert_eq!(shown(&mut stage), "a", "from the first again");
    stage.click("Pause");
    wait(&mut stage, 5000);
    assert_eq!(shown(&mut stage), "a");
    stage.click("Next period");
    assert_eq!(shown(&mut stage), "b");
    stage.click("Previous period");
    assert_eq!(shown(&mut stage), "a");
}

/// Whether the layer is shown, its opacity, and the ground.
type Listed = (bool, f32, SharedString);

fn a_list_shows_and_fades_layers() {
    let (mut stage, held) = stage((true, 0.5_f32, SharedString::from("one")), |held, _, cx| {
        let (visible, opacity, ground) = held.clone();
        let item = MapLayerItem::new("rain", "Rainfall")
            .visible(visible)
            .opacity(opacity)
            .legend(Button::new("legend", "The legend"));
        let service = Rc::new(Service::default());
        let grounds = [chart(&service, "one", 1), Basemap::blank()];
        MapLayerList::new("layers", [item])
            .on_visible_change(
                cx.listener(|held: &mut Held<Listed>, shown: &LayerShown, _, _| held.state.0 = shown.visible),
            )
            .on_opacity_change(
                cx.listener(|held: &mut Held<Listed>, faded: &LayerOpacity, _, _| held.state.1 = faded.opacity),
            )
            .basemap(BasemapItem::new(grounds, ground).on_change(cx.listener(
                |held: &mut Held<Listed>, id: &SharedString, _, cx| {
                    held.state.2 = id.clone();
                    cx.notify();
                },
            )))
    });
    let now = |stage: &mut Stage| {
        stage.update(|window, cx| {
            window.refresh();
            held.read(cx).state.clone()
        })
    };
    assert!(stage.has("The legend"));
    stage.click("Opacity: Rainfall");
    stage.keys("right");
    assert!((now(&mut stage).1 - 0.55).abs() < 0.011, "{:?}", now(&mut stage));
    stage.click("Hide layer: Rainfall");
    assert!(!now(&mut stage).0);
    stage.settle();
    assert!(!stage.has("The legend") && stage.has("Show layer: Rainfall"));
    let blank = Basemap::blank().name.clone();
    stage.click(&blank);
    assert_eq!(now(&mut stage).2, "blank");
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

fn the_middle_is_taken_without_a_pointer() {
    let taken: Rc<RefCell<Vec<Position>>> = Rc::default();
    let heard = taken.clone();
    let (mut stage, state, _) = map(MapState::at(HARBOR, 9.0), move |map, _| {
        let heard = heard.clone();
        map.controls(MapControls::none()).with(
            MapMiddle::new("Moor here")
                .on_take(move |at, _, _| heard.borrow_mut().push(*at))
                .taken_message("The mooring is set"),
        )
    });
    let near = |a: Position, b: Position| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    // past the button before the map, to the map, moved under the cross, and on to its button
    stage.keys("tab tab right right down");
    settled(&mut stage);
    let at = camera(&mut stage, &state).center;
    assert!(at.1 > HARBOR.1 && at.0 < HARBOR.0, "the map was moved");
    assert!(!stage.heard().iter().any(|said| said == "The mooring is set"));
    stage.keys("tab enter");
    assert_eq!(taken.borrow().len(), 1);
    assert_eq!(stage.heard(), ["The mooring is set"]);
    assert!(near(taken.borrow()[0], at));
    // a press on the cross itself is one on the map
    let middle = middle(&mut stage, &state);
    stage.press_at(middle, 1);
    assert_eq!(taken.borrow().len(), 1);
    // turned, and past the date line
    stage.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.turn_to(70.0, cx);
            state.fly_to((10.0, 190.0), None, cx);
        })
    });
    settled(&mut stage);
    stage.click("Moor here");
    assert_eq!(stage.heard(), ["The mooring is set"], "said again");
    let last = taken.borrow()[1];
    assert!(near(last, (10.0, -170.0)), "{last:?}");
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

impl VectorSource for Source {
    fn vector_tile(&self, id: TileId, cx: &mut App) -> Task<anyhow::Result<Vec<u8>>> {
        let picture = self.tile(id, cx);
        cx.spawn(async move |_| {
            picture.await?;
            Ok(town_tile(HARBOR, id.z, id.x, id.y))
        })
    }

    fn credits(&self) -> Vec<Credit> {
        TileSource::credits(self)
    }

    fn at_once(&self) -> usize {
        self.at_once
    }
}

fn streets(service: &Rc<Service>) -> Basemap {
    let service = service.clone();
    let source = Source {
        service,
        key: "one",
        at_once: 6,
    };
    Basemap::streets("streets", "Streets", source)
}

fn streets_ask_for_a_tile_once() {
    let service = Rc::new(Service::default());
    service.slow.set(true);
    let given = service.clone();
    // deeper than the source goes, so many pictures are drawn from one tile
    let (mut stage, map, _) = map(MapState::at(HARBOR, 16.0), move |map, _| map.basemap(streets(&given)));
    for _ in 0..12 {
        settled(&mut stage);
    }
    let asked = service.asked.borrow().clone();
    assert!(!asked.is_empty() && asked.len() <= 4, "{asked:?}");
    assert!(asked.iter().all(|id| id.z == 14));
    assert_eq!(asked.iter().collect::<HashSet<_>>().len(), asked.len());
    assert!(stage.has("Tidevann Charts"));
    // further in there is nothing more to ask for
    stage.update(|_, cx| map.update(cx, |map, cx| map.zoom_by(1.0, cx)));
    settled(&mut stage);
    settled(&mut stage);
    assert_eq!(service.asked.borrow().len(), asked.len());
}

fn own_streets_are_named_and_credited() {
    let drawn = |name: &'static str, class: RoadClass| {
        let line = [-2_000.0, 2_000.0].map(|away: f64| destination(HARBOR, 80.0, away));
        // those with a page are links, which are told apart by their names
        let credit = |label: &'static str| Credit::new(label).href("https://tidevann.example/charts");
        let street = Street::new(class, line).name(name);
        let plan = StreetPlan::new([street], credit("Tidevann Charts")).credit(credit("Larkspur Survey"));
        let (mut stage, _, _) = map(MapState::at(HARBOR, 14.0), move |map, _| {
            map.basemap(Basemap::street_plan("own", "Own streets", &plan))
        });
        settled(&mut stage);
        assert!(stage.has("Tidevann Charts") && stage.has("Larkspur Survey"));
        stage.image()
    };
    let plain = drawn("", RoadClass::Main);
    assert!(drawn("Quay Street", RoadClass::Main) != plain, "its name is written");
    // a minor street is drawn at this zoom and not yet named
    assert!(drawn("Quay Street", RoadClass::Street) == drawn("", RoadClass::Street));
}

fn streets_say_which_tiles_failed() {
    let service = Rc::new(Service::default());
    *service.fails.borrow_mut() = Some(|| TileError::Missing.into());
    let given = service.clone();
    let (mut stage, _, _) = map(MapState::at(HARBOR, 14.0), move |map, _| map.basemap(streets(&given)));
    settled(&mut stage);
    let asked = service.asked.borrow().len();
    stage.advance(Duration::from_secs(120));
    assert_eq!(
        service.asked.borrow().len(),
        asked,
        "one that is not there is not asked for again"
    );
}

fn streets_wear_the_scheme_of_the_page() {
    let service = Rc::new(Service::default());
    let dark: Rc<Cell<bool>> = Rc::default();
    let (given, is_dark) = (service.clone(), dark.clone());
    let (mut stage, map, _) = map(MapState::at(HARBOR, 14.0), move |map, _| {
        let ground = streets(&given);
        map.basemap(if is_dark.get() { ground.dark() } else { ground })
    });
    settled(&mut stage);
    let bright = |stage: &mut Stage| {
        let image = stage.image();
        let pixels = image.pixels().map(|pixel| u64::from(pixel.0[0])).sum::<u64>();
        pixels / u64::from(image.width() * image.height())
    };
    assert!(bright(&mut stage) > 180);
    let asked = service.asked.borrow().len();
    dark.set(true);
    stage.update(|_, cx| map.update(cx, |_, cx| cx.notify()));
    settled(&mut stage);
    assert!(bright(&mut stage) < 70);
    assert_eq!(service.asked.borrow().len(), asked, "drawn anew from the tiles it has");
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

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Task, point, px};
use sokkel_gpui::icons;
use sokkel_gpui_maps::{
    Camera, CoordinateFormat, CoverageLayer, DistanceUnit, DrawnArea, MapArea, MapAreaShape, MapCompass, MapControls,
    MapCoordinates, MapCorner, MapFeature, MapFollow, MapGoTo, MapLayerToggle, MapMiddle, MapNote, MapPlace, MapRuler,
    MapSearch, MapState, MapView, PointLayer, Position, RangeRings, TrackLayer, bounds_of,
};

use super::fleet::{routes, watch_at};
use super::scene::{DrawnTiles, HARBOR, JUNIPER, LARKSPUR, coast, on_map};
use crate::{Stage, Story};

const ROOM: (f32, f32) = (760.0, 480.0);

fn plain(map: MapView) -> MapView {
    map.basemap(coast()).controls(MapControls::none())
}

/// The harbor district's sites by the words in their names; nothing answers "storm".
fn places(query: &str) -> anyhow::Result<Vec<MapPlace>> {
    anyhow::ensure!(query != "storm", "no answer");
    let all = [
        MapPlace::new("district", "Harbor district")
            .detail("Three sites and a radar")
            .icon(icons::MAP)
            .bounds(bounds_of([HARBOR, JUNIPER, LARKSPUR]).unwrap_or_default()),
        MapPlace::new("harbor", "Harbor site")
            .detail("Site in the harbor district")
            .meta("4 berths")
            .icon(icons::BUILDING_2)
            .at(HARBOR),
        MapPlace::new("juniper", "Juniper site")
            .detail("Site in the harbor district")
            .meta("2 berths")
            .icon(icons::BUILDING_2)
            .at(JUNIPER),
        MapPlace::new("larkspur", "Larkspur site")
            .detail("Site in the harbor district")
            .icon(icons::BUILDING_2)
            .at(LARKSPUR),
    ];
    let query = query.to_lowercase();
    let holds = |place: &MapPlace| place.title.to_lowercase().contains(&query);
    Ok(all.into_iter().filter(holds).collect())
}

fn search() -> MapSearch {
    MapSearch::new(|query, _| Task::ready(places(&query)))
}

fn waits(s: &mut Stage) {
    s.advance(Duration::from_millis(400));
}

fn area(shape: MapAreaShape) -> MapArea {
    let area = match shape {
        MapAreaShape::Box => DrawnArea::boxed((59.8, 4.2), (61.0, 6.4)),
        MapAreaShape::Circle => DrawnArea::circle(HARBOR, 80_000.0),
    };
    MapArea::new().shape(shape).default_area(area)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Map tools", "readout", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new(HARBOR, 6.0).bearing(40.0)),
                |map, _, _| {
                    map.basemap(coast())
                        .with(MapCompass::new())
                        .with(MapNote::new("Coastlines only: not for navigation.").icon(icons::INFO))
                        .with(MapNote::new("The harbor closes at 22:00.").corner(MapCorner::BottomRight))
                        .with(MapCoordinates::new())
                        .with(
                            MapCoordinates::new()
                                .format(CoordinateFormat::Dms)
                                .unit(DistanceUnit::Nmi),
                        )
                        .with(MapCoordinates::new().scale(false).format_position(|(lat, lon)| {
                            format!("Square {}{}", (b'A' + (lat as u8 % 26)) as char, lon as i32).into()
                        }))
                },
            )
        })
        .act("over", |s| s.move_to(point(px(420.0), px(200.0))))
        .act("compass", |s| s.hover("Reset to north (bearing 040°)"))
        .act("north", |s| {
            s.click("Reset to north (bearing 040°)");
            s.move_to(point(px(300.0), px(200.0)));
        }),
        Story::new("Map tools", "layers", ROOM, |_, cx| {
            let shown = [Rc::new(Cell::new(true)), Rc::new(Cell::new(false))];
            on_map(cx, MapState::at((60.6, 4.8), 5.4), move |map, _, _| {
                let toggle = |label: &'static str, icon, shown: &Rc<Cell<bool>>| {
                    let held = shown.clone();
                    MapLayerToggle::new(label, icon)
                        .visible(shown.get())
                        .on_visible_change(move |on, window, _| {
                            held.set(*on);
                            window.refresh();
                        })
                };
                let rings = RangeRings::new("rings", HARBOR, [60_000.0, 120_000.0]);
                plain(map)
                    .with(CoverageLayer::new([]).rings([rings]).visible(shown[1].get()))
                    .with(TrackLayer::new(watch_at(0.0, false, &routes())).visible(shown[0].get()))
                    .with(toggle("Tracks", icons::SHIP, &shown[0]))
                    .with(toggle("Range rings", icons::RADAR, &shown[1]))
            })
        })
        .act("turned", |s| {
            s.click("Range rings");
            s.click("Tracks");
        }),
        Story::new("Map tools", "ruler", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 5.0), 6.0), |map, _, _| {
                plain(map)
                    .with(MapRuler::new().default_active(true).default_points(HARBOR, (61.2, 3.6)))
                    .with(MapCoordinates::new())
            })
        })
        .act("drawn", |s| {
            s.press_at(point(px(260.0), px(330.0)), 1);
            s.move_to(point(px(520.0), px(200.0)));
        })
        .act("off", |s| {
            s.press_at(point(px(260.0), px(330.0)), 1);
            s.keys("escape");
            s.keys("escape");
        }),
        Story::new("Map tools", "area", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.4, 5.2), 6.4), |map, _, _| {
                plain(map).with(area(MapAreaShape::Box))
            })
        })
        .act("corner", |s| {
            let corner = s.find("Northwest corner").center();
            s.drag(corner, corner + point(px(90.0), px(60.0)));
        })
        .act("moved", |s| {
            let middle = s.find("Move the area").center();
            s.drag_and_hold(middle, middle + point(px(-120.0), px(40.0)));
        })
        .act("drawing", |s| {
            s.click("Draw an area");
            s.drag_and_hold(point(px(120.0), px(120.0)), point(px(330.0), px(300.0)));
        })
        .act("keys", |s| {
            s.click("Southeast corner");
            s.keys("shift-right");
            s.keys("shift-right");
            s.keys("up");
        }),
        Story::new("Map tools", "circle", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.4, 5.2), 6.4), |map, _, _| {
                plain(map).with(area(MapAreaShape::Circle))
            })
        })
        .light_only()
        .act("wider", |s| {
            let edge = s.find("Radius").center();
            s.drag(edge, edge + point(px(60.0), px(0.0)));
        })
        .act("entered", |s| {
            s.click("Radius");
            s.keys("delete");
            s.click("Draw an area");
            s.press_at(point(px(300.0), px(300.0)), 1);
            s.keys("enter");
        }),
        Story::new("Map tools", "follow", ROOM, |_, cx| {
            let followed = Rc::new(Cell::new(true));
            on_map(
                cx,
                MapState::at((60.6, 6.0), 5.0).selecting("patrol-7"),
                move |map, _, _| {
                    let tracks = watch_at(0.0, true, &routes());
                    let at = tracks
                        .iter()
                        .find(|track| track.id == "patrol-7")
                        .map(|track| track.position);
                    let map = plain(map).with(TrackLayer::new(tracks));
                    let free = followed.clone();
                    match at.filter(|_| followed.get()) {
                        Some(at) => map.with(MapFollow::new(at, "Patrol 7").zoom(7.0).on_release(
                            move |_, window, _| {
                                free.set(false);
                                window.refresh();
                            },
                        )),
                        None => map,
                    }
                },
            )
        })
        .act("let go", |s| s.click("Stop following"))
        .act("dragged", |s| {
            s.drag(point(px(400.0), px(300.0)), point(px(480.0), px(330.0)))
        }),
        Story::new("Map tools", "middle", ROOM, |_, cx| {
            let taken: Rc<Cell<Option<Position>>> = Rc::default();
            on_map(cx, MapState::at((60.6, 5.0), 6.0), move |map, _, _| {
                let berth = taken.get().map(|at| MapFeature::point("berth", at).label("Your berth"));
                let take = taken.clone();
                plain(map)
                    .with(PointLayer::new(berth.into_iter().collect::<Vec<_>>()).labels(true))
                    .with(
                        MapMiddle::new("Moor here")
                            .on_take(move |at, window, _| {
                                take.set(Some(*at));
                                window.refresh();
                            })
                            .taken_message("The mooring is set"),
                    )
                    .with(MapCoordinates::new())
            })
        })
        .act("over", |s| s.hover("Moor here"))
        .act("taken", |s| {
            s.click("Moor here");
            // moved on, so the mark is seen where it was left
            s.press_at(point(px(300.0), px(300.0)), 1);
            s.keys("right right up");
        })
        .act("by keyboard", |s| {
            s.activate();
            s.keys("tab");
            s.keys("tab");
        }),
        Story::new("Map tools", "go to", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 6.0), 5.0), |map, _, _| {
                plain(map)
                    .with(MapGoTo::new().zoom(7.0))
                    .with(search())
                    .with(MapCoordinates::new())
            })
        })
        .act("gone", |s| {
            s.click("Go to coordinates");
            s.type_text("62.48 N, 6.05 E");
            s.keys("enter");
        })
        .act("invalid", |s| {
            s.click("Go to coordinates");
            s.type_text("larkspur");
            s.click("Go");
        }),
        Story::new("Map tools", "go to by its own words", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 6.0), 5.0), |map, _, _| {
                let harbors = |name: &str| (name.trim() == "juniper").then_some(JUNIPER);
                let go = MapGoTo::new()
                    .parse(harbors)
                    .placeholder("A harbor")
                    .invalid("Write the name of a harbor.");
                plain(map).with(go)
            })
        })
        .act("open", |s| s.click("Go to coordinates"))
        .act("invalid", |s| {
            s.click("Go to coordinates");
            s.type_text("larkspur");
            s.click("Go");
        }),
        Story::new("Map tools", "search", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 6.0), 5.0), |map, _, _| {
                plain(map).with(search()).with(MapGoTo::new())
            })
        })
        .act("listed", |s| {
            s.click("Search places");
            s.type_text("site");
            waits(s);
            s.keys("down");
        })
        .act("listed dark", |s| {
            s.update(|_, cx| {
                sokkel_gpui::set_appearance(
                    sokkel_gpui::Appearance {
                        scheme: sokkel_gpui::Scheme::Dark,
                        ..sokkel_gpui::appearance(cx).clone()
                    },
                    cx,
                )
            });
            s.click("Search places");
            s.type_text("site");
            waits(s);
        })
        .act("chosen", |s| {
            s.click("Search places");
            s.type_text("harbor d");
            waits(s);
            s.keys("enter");
        })
        .act("failed", |s| {
            s.click("Search places");
            s.type_text("storm");
            waits(s);
        })
        .act("short", |s| {
            s.click("Search places");
            s.type_text("h");
            waits(s);
        }),
        Story::new("Map tools", "on dark tiles", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 6.0), |map, _, _| {
                map.basemap(DrawnTiles::dark_basemap())
                    .with(MapRuler::new().default_active(true).default_points(HARBOR, JUNIPER))
                    .with(MapCompass::new())
                    .with(MapGoTo::new())
                    .with(MapMiddle::new("Moor here"))
                    .with(MapNote::new("Night watch").icon(icons::MOON))
                    .with(MapCoordinates::new())
            })
        })
        .light_only(),
        Story::new("Map tools", "middle on a phone", (390.0, 560.0), |_, cx| {
            on_map(cx, MapState::at((60.4, 5.2), 5.6), |map, _, _| {
                map.basemap(coast())
                    .with(MapMiddle::new("Moor here").corner(MapCorner::BottomLeft))
            })
        })
        .phone()
        .light_only(),
        Story::new("Map tools", "phone", (390.0, 560.0), |_, cx| {
            on_map(cx, MapState::at((60.4, 5.2), 5.6), |map, _, _| {
                map.basemap(coast())
                    .with(search())
                    .with(area(MapAreaShape::Box))
                    .with(MapRuler::new())
                    .with(MapCoordinates::new())
            })
        })
        .phone()
        .light_only(),
    ]
}

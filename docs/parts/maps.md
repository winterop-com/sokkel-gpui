# Map parts

`crates/maps` (`sokkel-gpui-maps`) contains the map and the items on it. The track glyph, card and roster are in core,
because lists and task lines show them without a map.

There is no map engine for gpui, so this engine is small. It has a Web Mercator camera with pan, zoom, momentum and a
bearing. It has raster tiles through a `TileSource` that the app gives, and land drawn from outlines. The base of a map is
one of these:

- raster tiles
- streets drawn from vector tiles (`Basemap::streets`)
- the countries of Natural Earth (at 1:110m, from zoom 3.5 at 1:50m and from 5 at 1:10m)
- the app's own outlines
- a blank background

`HttpTiles`, behind the `http` feature, fetches raster or vector tiles with the client that the app gives gpui. It uses the
address of the tiles, or the address of the TileJSON document that gives it.

- It fetches six tiles at a time, the middle of the view first, with a limit of 20 seconds for each.
- It refuses a picture of more than 2048 pixels along a side, before it decodes the picture. `HttpTiles::max_side` sets
  another limit.
- If a tile fails, it asks again after 4 seconds, then 8, up to once a minute while the tile is in view.
- If a tile does not exist (404), it does not ask again.
- If a service answers 429, it waits for the time that the service gives.
- The first error of each source goes to the `log` crate, without the address.

A source of the app can do the same with `TileError`, `at_once` and `key`.

## Streets from vector tiles

`Basemap::streets` draws Mapbox Vector Tiles in the OpenMapTiles schema, with or without gzip. It draws water, woods and
parks, streams, roads in four classes with their tunnels, borders, and the names of places and streets. A `VectorSource`
gives the bytes. `HttpTiles` is one, and the app names the sources of the tiles:

```rust
let tiles = HttpTiles::new("https://tiles.openfreemap.org/planet", Credit::new("OpenFreeMap").href("https://openfreemap.org"))
    .credit(Credit::new("© OpenMapTiles").href("https://www.openmaptiles.org/"))
    .credit(Credit::new("© OpenStreetMap contributors").href("https://www.openstreetmap.org/copyright"))
    .user_agent("harbor-watch/1.0");
MapView::new(&state, "Harbor watch").basemap(Basemap::streets("streets", "Streets", tiles))
```

The look is fixed. It uses `card` and `foreground`, and is almost the same as the web's Positron and Dark. There is no
style language. It follows the color scheme of the page, or is always dark with `.dark()`.

- The names of places are upright at any angle of the map.
- The names of streets are along the streets, never upside down. They show from zoom 12 for main roads, 15 for streets
  and 16 for paths.
- All names stay clear of the labels of the layers, and `MapView::label_scale` applies to them.
- Houses, railways and airfields are not drawn.

An app that already has its streets needs no tiles and no server. `StreetPlan` takes the streets as lines, and the name of
the source for the credit. Each line has a class, and can have a name and a tunnel:

```rust
let streets = roads.iter().map(|road| Street::new(RoadClass::Street, road.line.clone()).name(road.name.clone()));
let plan = StreetPlan::new(streets, Credit::new("Tidevann Charts"));
MapView::new(&state, "Harbor watch").basemap(Basemap::street_plan("own", "Streets", &plan))
```

Make a plan once and keep it, because the map draws each new plan again. Positions are latitude first. The streets can come
in pieces from corner to corner. Pieces that meet and share a name and a class get one name.

A plan has no water, park or place. Streets are drawn from zoom 11 and paths from 13. Main roads and motorways are always
drawn.

### How the pictures are drawn, and their speed

The map draws each 256 point square once to a picture, off the UI thread, and keeps it as it keeps a raster tile. A map
that moves then only places pictures. We also built and measured a different method, gpui paths painted in each frame,
and then removed it.

The table gives milliseconds of the UI thread for the median frame of 60, in motion, under 500 tracks that move and
100 zones. We measured in release, at 1280 x 800 and two pixels a point, with the tiles of a real capital. The laptop
was busy with other builds (a load over 100), so compare the values only with each other.

| Zoom | Pictures | Paths | No ground |
|:--|--:|--:|--:|
| 10 | 10 | 408 | 6 |
| 12 | 7 | 185 | 4 |
| 14 | 7 | 181 | 3 |
| 15.4 | 5 | 87 | 4 |
| 17 | 4 | 20 | 6 |

These values do not include the squares that come into view during the movement. If you include them, zoom 12 is 8 and
zoom 14 is 5. With a map turned by 30 degrees, the values are 5 to 14 for pictures and 16 to 216 for paths. To read a
tile takes less than 1 ms. To draw a picture of it takes 4 to 47 ms. The two occur off the UI thread.

Pictures have these costs:

- 1 MB each at two pixels a point, of the 96 MB that a map holds.
- A wait of up to one or two frames before a square fills in.
- Lines that are a little softer between whole zooms, or on a map that is turned or tilted.

Tiles end at zoom 14. At a closer zoom, the map draws the pictures again from those tiles, and they are equally sharp.

Each letter of a street name is a small picture, because gpui turns no text. There is one picture for the letter and one
for its halo, and gpui keeps and turns them. Names in scripts with joined letters are in one straight piece.

We later measured the full map with its names in the same way, on a laptop with less load (a load of 11 to 25). Compare
these values with the last column of this table, and not with the table above. The columns are real tiles, and a plan of
an invented city with 51,200 pieces of street, each with a name.

| Zoom | Real tiles | Plan | No ground |
|:--|--:|--:|--:|
| 10 | 4.2 | 1.6 | 2.6 |
| 12 | 3.4 | 2.6 | 2.6 |
| 14 | 3.1 | 1.8 | 1.6 |
| 15.4 | 2.3 | 2.3 | 1.4 |
| 17 | 1.9 | 2.0 | 1.6 |

To make that plan took 11 ms on the UI thread. Off the UI thread, a tile of the plan took 1 to 31 ms and a picture of it
2 to 100 ms. The maximum is where the full city shows. `cargo test -p sokkel-gpui-maps --release --test street_time`
measures it again.

The crate has its own tile reader. It limits the unpacked bytes, features, points and names. The two crates that it needs
were in the build already: `tiny-skia` (BSD-3-Clause) and `flate2` (MIT or Apache-2.0).

## What is written and left out

The text that the map writes itself is in the language of the app: figures, distances, coordinates, counts and the breaks
of a scale. `format_distance` and similar functions write English. `format_distance_in`, `format_coordinates_in`,
`ring_distance_in` and `scale_bar_in` take a locale.

If a position is not a number, the map does not draw the item and does not go there. An app can give bounds across the
date line as GeoJSON writes them, with their east less than their west. In the bounds that the map gives, east is past 180.

| Part | State |
|:--|:--|
| map | Built (`MapView`, `MapState`, `Basemap`, `MapPart`). See [The map part](#the-map-part). |
| street-map | Built (`Basemap::streets`, `VectorSource`, `HttpTiles`, `Basemap::street_plan`, `StreetPlan`, `Street`, `RoadClass`, `MapView::label_scale`). The names are on the screen only, not in the picture that `MapState::picture` makes. |
| map-area | Built (`MapArea`, `DrawnArea`). A box goes the shorter way around the earth, so no box is wider than half of it. Across the date line, its east is past 180. |
| map-compass | Built (`MapCompass`). |
| map-coordinates | Built (`MapCoordinates`). |
| map-follow | Built (`MapFollow`). The map calls `on_release` once, for the drag or the press that ends the follow mode. |
| map-go-to | Built (`MapGoTo`). If an app `parse`s another reference system, `placeholder` and `invalid` say which text it accepts. |
| map-layer-toggle | Built (`MapLayerToggle`). |
| map-middle | Built (`MapMiddle`). The app gives the words of the button. The app also draws the position that a person takes, as a point of its own. `taken_message` gives the words that a screen reader says after each press. |
| map-note | Built (`MapNote`). |
| map-ruler | Built (`MapRuler`). |
| map-search | Built (`MapSearch`, `MapPlace`). A newer query drops the task of the older query. This is the equivalent of the web's abort signal. |
| zone-layer | Built (`ZoneLayer`). |
| link-layer | Built (`LinkLayer`). |
| coverage-layer | Built (`CoverageLayer`). The trail of the sweep is a series of thin sectors, because gpui has no conic gradient. |
| track-layer | Built (`TrackLayer`). The color of a band is the name of a token, or a color of the app. The map reads the name in its own color scheme. Thus, a dark map in a light page uses the color of the dark theme. |
| track-glyph | Built (`TrackGlyph`, `TrackKind`). |
| track-card | Built (`TrackCard`). |
| track-roster | Built (`TrackRoster`, `track_filter_fields`). `sort` is an order that the app holds, and `default_sort` is the first order. |

## The map part

- `MapControls` has the globe and the export off by default, as the web has.
- `reveal` is the web's `flyToSelected`: the app calls it with the item that a person selected in a list.
- `fallback` is the background while no tile of the selected basemap is available.
- A fit stays clear of the items in the corners.
- `basemap_opacity` puts a layer of the card's color over the background. At 0 the map asks for no tiles.
- `label_scale` sets the size of the names on a street map. The words of raster tiles are part of their pictures.

**The globe.** A map becomes a globe in 1.1 seconds. The view is from directly above, and the light is the same in all
places. The globe becomes flat again from zoom 11 to 12.

**Tilt and turn.** `pitch_with_zoom` tilts the map at a close zoom. A globe does not tilt. gpui draws pictures upright and
flat only. If a map is turned or tilted, it draws its tiles into one picture on the CPU, off the UI thread. This picture is
a little softer than an upright one. While the map turns, the background is coarse and one or two frames behind the items
on it. When the map stops, it draws the background in full quality.

**The export.** `MapState::picture` and the export button save the map as a PNG with its credits, without labels and
controls. The map draws the same marks again as an SVG, because gpui cannot read back what it drew. The picture does not
contain what an app paints with `Drawn::paint`.

**The keyboard.** The tracks, zones and links in view are one stop in the tab order, after the map. An arrow key goes to the
next item in that direction, or moves the map if there is none. Enter presses the item, and Escape goes back to the map.

**Screen readers.** A link has its id as its name, because it has no label. To give the reader a list, put one beside the
map, such as `TrackRoster`.

## Parts without a spec

These are in sokkel-ui's `packages/maps` and have no spec in sokkel-design:

| Part | State |
|:--|:--|
| BoundaryLayer, CountryLayer | Built (`BoundaryLayer`). `BoundaryLayer::countries()` is the web's `CountryLayer`: it has values by three-letter codes, and `unvalued(false)` does not draw the areas without a value. |
| PointLayer | Built (`PointLayer`, `PointSize`, `PointMoved`). With `draggable` or `draggable_where`, a person can move points by hand. The arrow keys move the selected point by 4 pixels, or by 24 with Shift. Escape puts it back. |
| GeoJsonLayer | Built (`ShapeLayer`), from `MapFeature`s. `MapFeature::collection` reads them from GeoJSON. |
| MapLegend | Built (`MapLegend`, `LegendEntry`). `LegendEntry::zone`, `emphasis` and `affiliations` are the web's helpers. On a map narrower than 480, it starts as a button. If the breaks are too long to be side by side, its card leaves out every other break, or more. |
| MapPopup | Built (`MapPopup`). |
| Scales | Built (`ColorScale`): categories, sequential and diverging. A color is the name of a token, which each theme reads again, or a color of the app. |
| GridLayer | Built (`GridLayer`, `MapGrid`). The cells are rectangles on a map that is seen from directly above with north up. On a globe, or on a map that is turned or tilted, they are shapes. `smooth` draws them as a picture, which is possible only on a map with north up. |
| MapLayerList | Built (`MapLayerList`, `MapLayerItem`, `BasemapGallery`, `BasemapItem`). The app holds the visible layers and their opacity, and gets `LayerShown` and `LayerOpacity`. |
| PeriodSlider | Built (`PeriodSlider`, `Period`). |

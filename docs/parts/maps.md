# Map parts

`crates/maps` (`sokkel-gpui-maps`) holds the map and what stands on it. The track glyph, card and
roster are in core, since lists and task lines show them without a map.

There is no map engine for gpui, so this one is small: a Web Mercator camera with pan, zoom, momentum
and a bearing, raster tiles through a `TileSource` the app gives, and land drawn from outlines. A map
stands on raster tiles, on streets drawn from vector tiles (`Basemap::streets`), on Natural Earth's
countries (at 1:110m, from zoom 3.5 at 1:50m and from 5 at 1:10m), on outlines of the app's own or on a
blank ground. `HttpTiles`, behind the `http` feature, fetches raster or vector tiles with the client the
app gives gpui, from their own address or from that of the TileJSON document that says it: six at a time, the middle of the view first, 20 seconds for each. A tile that failed is
asked for again after 4 seconds, then 8, up to once a minute while it is in view; one that is not there
(404) is not, and a service that answers 429 is left alone for as long as it says. The first error of
each source goes to the `log` crate, without the address. A source of the app's own can do the same with
`TileError`, `at_once` and `key`.

## Streets from vector tiles

`Basemap::streets` draws Mapbox Vector Tiles in the OpenMapTiles schema, gzipped or not: water, woods and
parks, streams, roads in four classes with their tunnels, borders and the names of places and streets. A
`VectorSource` gives the bytes; `HttpTiles` is one, and the app names whom the tiles are from:

```rust
let tiles = HttpTiles::new("https://tiles.openfreemap.org/planet", Credit::new("OpenFreeMap").href("https://openfreemap.org"))
    .credit(Credit::new("© OpenMapTiles").href("https://www.openmaptiles.org/"))
    .credit(Credit::new("© OpenStreetMap contributors").href("https://www.openstreetmap.org/copyright"))
    .user_agent("harbor-watch/1.0");
MapView::new(&state, "Harbor watch").basemap(Basemap::streets("streets", "Streets", tiles))
```

The look is fixed and made of `card` and `foreground`, close to the web's Positron and Dark; there is no
style language. It follows the page's scheme, or is always dark with `.dark()`. The names of places stand
upright however the map is turned. Those of streets lie along them, never upside down, from zoom 12 for main
roads, 15 for streets and 16 for paths. All keep clear of the layers' labels and take
`MapView::label_scale`. Houses, railways and airfields are not drawn.

An app that has its streets already needs no tiles and no server. `StreetPlan` takes them as lines, each
with a class and, where it has them, a name and a tunnel, and whom to credit:

```rust
let streets = roads.iter().map(|road| Street::new(RoadClass::Street, road.line.clone()).name(road.name.clone()));
let plan = StreetPlan::new(streets, Credit::new("Tidevann Charts"));
MapView::new(&state, "Harbor watch").basemap(Basemap::street_plan("own", "Streets", &plan))
```

Make a plan once and keep it: each new one is drawn anew. Positions are latitude first. The streets may come
in pieces from corner to corner; those that meet and share a name and a class are named as one. There is no
water, park or place in a plan. Streets are drawn from zoom 11 and paths from 13, main roads and motorways
always.

Each 256 point square is drawn once to a picture off the UI thread and held as a raster tile is, so a map
that moves only lays pictures. The other way, gpui paths painted each frame, was built and measured before
it was dropped. In release, 1280 x 800 at two pixels a point over a real capital's tiles, on a laptop busy
with other builds (a load over 100, so read them against each other), milliseconds of the UI thread for the
middle frame of 60, moving, under 500 tracks that move and 100 zones:

| Zoom | Pictures | Paths | No ground |
|:--|--:|--:|--:|
| 10 | 10 | 408 | 6 |
| 12 | 7 | 185 | 4 |
| 14 | 7 | 181 | 3 |
| 15.4 | 5 | 87 | 4 |
| 17 | 4 | 20 | 6 |

The squares met on the way are not in these; with them, zoom 12 came to 8 and zoom 14 to 5. Turned by 30
degrees it is 5 to 14 for pictures and 16 to 216 for paths. A tile is read in under 1 ms and a picture
of it drawn in 4 to 47 ms, both off the UI thread. What pictures cost: 1 MB each at two pixels a point, of
the 96 MB a map holds; up to a frame or two before a square fills in; and between whole zooms, or on a map
that is turned or leans, lines a little softer. Tiles end at zoom 14, and closer in the pictures are drawn
anew from those, as sharp.

gpui turns no text, so each letter of a street's name is a small picture that gpui keeps and turns, one for
the letter and one for its halo. Names in scripts whose letters join are laid in one straight piece. The
whole map with its names was measured the same way later, on a quieter laptop (a load of 11 to 25), so read
it against its own last column and not against the table above: real tiles, and a made-up city of 51,200
pieces of street in a plan, each named.

| Zoom | Real tiles | Plan | No ground |
|:--|--:|--:|--:|
| 10 | 4.2 | 1.6 | 2.6 |
| 12 | 3.4 | 2.6 | 2.6 |
| 14 | 3.1 | 1.8 | 1.6 |
| 15.4 | 2.3 | 2.3 | 1.4 |
| 17 | 1.9 | 2.0 | 1.6 |

That plan was made in 11 ms on the UI thread. Off it, a tile of the plan took 1 to 31 ms and a picture of
it 2 to 100 ms, the most where the whole city shows. `cargo test -p sokkel-gpui-maps --release --test street_time` measures it again.

A tile is read by the crate's own reader, which holds the bytes unpacked, features, points and names to a
limit. The two crates it needs were in the build already: `tiny-skia` (BSD-3-Clause) and `flate2` (MIT or
Apache-2.0).

## What is written and left out

What the map writes itself (figures, distances, coordinates, counts and the breaks of a scale) is in the
app's language. `format_distance` and its like write English; `format_distance_in`, `format_coordinates_in`,
`ring_distance_in` and `scale_bar_in` take a locale.

Positions that are no numbers are left out: the thing is not drawn, and the map does not go there.
Bounds across the date line may be given as GeoJSON writes them, their east less than their west; the
ones the map tells have an east past 180.

| Part | State |
|:--|:--|
| map | Built (`MapView`, `MapState`, `Basemap`, `MapPart`). `MapControls` has the globe and the export off by default, as the web has. A map that becomes a globe rolls up in 1.1 seconds; it is seen straight from above, is lit alike all over, and flattens again from zoom 11 to 12. `MapState::picture` and the export button keep the map as a PNG with its credits, without labels and controls: gpui cannot read back what it drew, so the map draws the same marks again as an SVG, and what an app paints with `Drawn::paint` is not in it. `reveal` stands for the web's `flyToSelected`: the app calls it with what was picked in a list. `fallback` is the ground drawn while no tile of the chosen one can be had. A fit keeps clear of what stands in the corners. `pitch_with_zoom` leans the map close in; a globe does not lean. `basemap_opacity` lays a veil of the card's color over the ground, and at 0 asks for no tiles. `label_scale` sizes the names a street map writes; the words of raster tiles are part of their pictures. gpui draws pictures upright and flat only, so a map that is turned or leans draws its tiles into one picture on the CPU, off the UI thread and a little softer than an upright one: while it turns the ground is coarse and a frame or two behind what stands on it, and it is drawn whole once it rests. The tracks, zones and links in view are one stop in the tab order after the map: the arrows go from one to the next that way, or move the map where there is none, Enter presses it and Escape goes back to the map. A link is named by its id, as it has no label. For a list to read through, give the reader one beside it, such as `TrackRoster`. |
| street-map | Built (`Basemap::streets`, `VectorSource`, `HttpTiles`, `Basemap::street_plan`, `StreetPlan`, `Street`, `RoadClass`, `MapView::label_scale`). The names are on the screen only, not in the picture `MapState::picture` makes. |
| map-area | Built (`MapArea`, `DrawnArea`). A box is taken the shorter way round the earth, so none is wider than half of it; across the date line its east is past 180. |
| map-compass | Built (`MapCompass`). |
| map-coordinates | Built (`MapCoordinates`). |
| map-follow | Built (`MapFollow`). `on_release` is told once, by the drag or the press that let go. |
| map-go-to | Built (`MapGoTo`). `placeholder` and `invalid` say what an app that `parse`s another reference system takes. |
| map-layer-toggle | Built (`MapLayerToggle`). |
| map-middle | Built (`MapMiddle`). The button is told in the app's own words; the app draws what was taken, as a point of its own. |
| map-note | Built (`MapNote`). |
| map-ruler | Built (`MapRuler`). |
| map-search | Built (`MapSearch`, `MapPlace`). A newer query drops the older one's task, which stands for the web's abort signal. |
| zone-layer | Built (`ZoneLayer`). |
| link-layer | Built (`LinkLayer`). |
| coverage-layer | Built (`CoverageLayer`). gpui has no conic gradient: the sweep's trail is a run of thin sectors. |
| track-layer | Built (`TrackLayer`). A band's color is a token's name or one of the app's own; the name is read as the map stands, so on a dark map in a light page it is the dark theme's. |
| track-glyph | Built (`TrackGlyph`, `TrackKind`). |
| track-card | Built (`TrackCard`). |
| track-roster | Built (`TrackRoster`, `track_filter_fields`). `sort` is an order the app holds, `default_sort` the one it starts in. |

These are in sokkel-ui's `packages/maps` and have no spec in sokkel-design:

| Part | State |
|:--|:--|
| BoundaryLayer, CountryLayer | Built (`BoundaryLayer`). `BoundaryLayer::countries()` is the web's `CountryLayer`: values by three-letter codes, and `unvalued(false)` leaves out the rest. |
| PointLayer | Built (`PointLayer`, `PointSize`, `PointMoved`). `draggable` or `draggable_where` lets points be moved by hand; the arrows move the chosen one by 4 pixels, by 24 with Shift, and Escape puts it back. |
| GeoJsonLayer | Built (`ShapeLayer`), from `MapFeature`s; `MapFeature::collection` reads them from GeoJSON. |
| MapLegend | Built (`MapLegend`, `LegendEntry`). `LegendEntry::zone`, `emphasis` and `affiliations` stand for the web's helpers. On a map narrower than 480 it starts as a button, and its card leaves out every other break (or more) where they are too long to stand beside each other. |
| MapPopup | Built (`MapPopup`). |
| Scales | Built (`ColorScale`): categories, sequential and diverging. A color is a token's name, read again under each theme, or one of the app's own. |
| GridLayer | Built (`GridLayer`, `MapGrid`). On a map seen from straight above with north up the cells are rectangles; turned, leaning or on a globe they are shapes. `smooth` draws them as a picture, which only a map with north up can. |
| MapLayerList | Built (`MapLayerList`, `MapLayerItem`, `BasemapGallery`, `BasemapItem`). The app holds what is shown and how strongly, and hears `LayerShown` and `LayerOpacity`. |
| PeriodSlider | Built (`PeriodSlider`, `Period`). |

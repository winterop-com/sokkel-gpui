# Map parts

`crates/maps` (`sokkel-gpui-maps`) holds the map and what stands on it. The track glyph, card and
roster are in core, since lists and task lines show them without a map.

There is no map engine for gpui, so this one is small: a Web Mercator camera with pan, zoom, momentum
and a bearing, raster tiles through a `TileSource` the app gives, and land drawn from outlines. Vector
basemaps (the web's OpenFreeMap styles) are out of reach here: a map stands on raster tiles, on Natural
Earth's countries (at 1:110m, from zoom 3.5 at 1:50m and from 5 at 1:10m), on outlines of the app's own
or on a blank ground. `HttpTiles`, behind the `http` feature, fetches raster tiles with the client the
app gives gpui: six at a time, the middle of the view first, 20 seconds for each. A tile that failed is
asked for again after 4 seconds, then 8, up to once a minute while it is in view; one that is not there
(404) is not, and a service that answers 429 is left alone for as long as it says. The first error of
each source goes to the `log` crate, without the address. A source of the app's own can do the same with
`TileError`, `at_once` and `key`.

What the map writes itself (figures, distances, coordinates, counts and the breaks of a scale) is in the
app's language. `format_distance` and its like write English; `format_distance_in`, `format_coordinates_in`,
`ring_distance_in` and `scale_bar_in` take a locale.

Positions that are no numbers are left out: the thing is not drawn, and the map does not go there.
Bounds across the date line may be given as GeoJSON writes them, their east less than their west; the
ones the map tells have an east past 180.

| Part | State |
|:--|:--|
| map | Built (`MapView`, `MapState`, `Basemap`, `MapPart`). `MapControls` has the globe and the export off by default, as the web has. A map that becomes a globe rolls up in 1.1 seconds; it is seen straight from above, is lit alike all over, and flattens again from zoom 11 to 12. `MapState::picture` and the export button keep the map as a PNG with its credits, without labels and controls: gpui cannot read back what it drew, so the map draws the same marks again as an SVG, and what an app paints with `Drawn::paint` is not in it. `reveal` stands for the web's `flyToSelected`: the app calls it with what was picked in a list. `fallback` is the ground drawn while no tile of the chosen one can be had. A fit keeps clear of what stands in the corners. `pitch_with_zoom` leans the map close in; a globe does not lean. `basemap_opacity` lays a veil of the card's color over the ground, and at 0 asks for no tiles. Not there: `labelScale`, as the ground's words are part of its tiles. gpui draws pictures upright and flat only, so a map that is turned or leans draws its tiles into one picture on the CPU, off the UI thread and a little softer than an upright one: while it turns the ground is coarse and a frame or two behind what stands on it, and it is drawn whole once it rests. The tracks, zones and links in view are one stop in the tab order after the map: the arrows go from one to the next that way, or move the map where there is none, Enter presses it and Escape goes back to the map. A link is named by its id, as it has no label. For a list to read through, give the reader one beside it, such as `TrackRoster`. |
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

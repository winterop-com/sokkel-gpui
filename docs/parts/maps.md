# Map parts

`crates/maps` (`sokkel-gpui-maps`) holds the map and what stands on it. The track glyph, card and
roster are in core, since lists and task lines show them without a map.

There is no map engine for gpui, so this one is small: a Web Mercator camera with pan, zoom, momentum
and a bearing, raster tiles through a `TileSource` the app gives, and land drawn from outlines.
Vector basemaps (the web's OpenFreeMap styles) are out of reach here: a map stands on raster tiles, on
Natural Earth's countries, on outlines of the app's own or on a blank ground. `HttpTiles`, behind the
`http` feature, fetches raster tiles with the client the app gives gpui: six at a time, the middle of
the view first, 20 seconds for each. A tile that failed is asked for again after 4 seconds, then 8, up
to once a minute while it is in view; one that is not there (404) is not, and a service that answers 429
is left alone for as long as it says. The first error of each source goes to the `log` crate, without the
address. A source of the app's own can do the same with `TileError`, `at_once` and `key`.

Positions that are no numbers are left out: the thing is not drawn, and the map does not go there.
Bounds across the date line may be given as GeoJSON writes them, their east less than their west; the
ones the map tells have an east past 180.

| Part | State |
|:--|:--|
| map | Built (`MapView`, `MapState`, `Basemap`, `MapPart`). Not there: the globe, export as a picture, and the web's areas, routes, markers, heat and popups. gpui draws pictures upright only, so a turned map draws its tiles into one picture on the CPU, off the UI thread and a little softer than an upright one: while it turns the ground is coarse and a frame or two behind what stands on it, and it is drawn whole once it rests. The tracks, zones and links in view are one stop in the tab order after the map: the arrows go from one to the next that way, or move the map where there is none, Enter presses it and Escape goes back to the map. A link is named by its id, as it has no label. For a list to read through, give the reader one beside it, such as `TrackRoster`. |
| map-area | Built (`MapArea`, `DrawnArea`). A box is taken the shorter way round the earth, so none is wider than half of it; across the date line its east is past 180. |
| map-compass | Built (`MapCompass`). |
| map-coordinates | Built (`MapCoordinates`). |
| map-follow | Built (`MapFollow`). `on_release` is told once, by the drag or the press that let go. |
| map-go-to | Built (`MapGoTo`). |
| map-layer-toggle | Built (`MapLayerToggle`). |
| map-note | Built (`MapNote`). |
| map-ruler | Built (`MapRuler`). |
| map-search | Built (`MapSearch`, `MapPlace`). A newer query drops the older one's task, which stands for the web's abort signal. |
| zone-layer | Built (`ZoneLayer`). |
| link-layer | Built (`LinkLayer`). |
| coverage-layer | Built (`CoverageLayer`). gpui has no conic gradient: the sweep's trail is a run of thin sectors. |
| track-layer | Built (`TrackLayer`). |
| track-glyph | Built (`TrackGlyph`, `TrackKind`). |
| track-card | Built (`TrackCard`). |
| track-roster | Built (`TrackRoster`, `track_filter_fields`). An order the app holds is not there: `sort` is the one it starts in. |

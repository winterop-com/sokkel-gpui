# charts

A crate of its own, `crates/charts` (`sokkel-gpui-charts`), charts and dashboard alike.

- chart: built (`Chart` over a `ChartSpec` in 28 kinds, `ChartLegend` with `LegendState`). `ChartImage` draws a chart with its title and legend as an SVG or a PNG, and `ChartGrid` one for each label of a field. The charts of a grid share the value axes of the kinds drawn along categories; a histogram's bins, a radar's and a bullet's ends and a heatmap's scale are each chart's own unless the spec sets them. What a thousand rows or more gave is kept until they are another `Rc` or are read otherwise. Of more than 2,000 points a scatter draws the last three on a place, as those under them are not seen, and where that is more than 10,000 it counts places up to 4 px apart as one; the pointer still finds each point. The arrows step through a chart's marks and each is read out as the chart's value.
  Numbers and dates on ticks, in tooltips, readouts, legends and on marks are written as the app's language does
  (`Catalog::locale`), or as `ChartSpec::locale` says; `format_value` and its like write English, and `format_value_in`,
  `format_number_in` and `format_tick_in` take a locale. A short number keeps its K, M, B and T in every language, where
  the web's ticks have the language's own. The days of a calendar are read out as 2026-03-01, as on the web.
- time-series-panel: built (`TimeSeriesPanel`, and `ChartPanel` for a chart of any other kind in the same frame; the rows as a table, the legend as a list or a table). `on_export` offers the chart in the head as an SVG or a PNG, and `ChartExport::save` asks where to; an SVG names the faces it is written in and does not hold them.
- bar panel: built (`BarPanel`, sokkel-ui's; sokkel-design has no spec of it).
- heatmap-panel: built.
- gauge-panel: built. `.on_export` offers the dial as a picture, as the other panels do.
- bar-gauge: built (each bar a meter named by its reading).
- stat-panel: built. `none` says what stands in the value's place where there is none. A stale mark on a filled tile is in the tile's own ink, not the warning's, which does not read there.
- threshold legend: built (`ThresholdLegend`, `threshold_color`).
- kpi row: built; `scroll_on_phone` is the web's `phone="scroll"`.
- dashboard-panel: built.
- dashboard-grid: built.
- dashboard-row: built.
- dashboard-arrange: built (`DashboardArrange`, `DashboardEdit`, `DashboardEditActions`; `DashboardEdit<I>` holds any layout, an app's own list of widgets with their options as well as `DashboardItem`s; `palette_label` and `end_words` say what is offered and where it lands; `PanelTools` puts the grip, sizes and remove in a head the app draws itself).
- variables-bar: built.

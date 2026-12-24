# charts

A crate of its own, `crates/charts` (`sokkel-gpui-charts`), charts and dashboard alike.

- chart: built (`Chart` over a `ChartSpec` in 28 kinds, `ChartLegend` with `LegendState`). `ChartImage` draws a chart with its title and legend as an SVG or a PNG, and `ChartGrid` one for each label of a field. The charts of a grid share the value axes of the kinds drawn along categories; a histogram's bins, a radar's and a bullet's ends and a heatmap's scale are each chart's own unless the spec sets them. The arrows step through a chart's marks and each is read out as the chart's value.
- time-series-panel: built (`TimeSeriesPanel`, and `ChartPanel` for a chart of any other kind in the same frame; the rows as a table, the legend as a list or a table). `on_export` offers the chart in the head as an SVG or a PNG, and `ChartExport::save` asks where to; an SVG names the faces it is written in and does not hold them.
- heatmap-panel: built.
- gauge-panel: built.
- bar-gauge: built (each bar a meter named by its reading).
- stat-panel: built. A stale mark on a filled tile is in the tile's own ink, not the warning's, which does not read there.
- threshold legend: built (`ThresholdLegend`, `threshold_color`).
- dashboard-panel: built.
- dashboard-grid: built.
- dashboard-row: built.
- dashboard-arrange: built (`DashboardArrange`, `DashboardEdit`, `DashboardEditActions`; `PanelTools` puts the grip, sizes and remove in a head the app draws itself). What follows the pointer is a card of the panel's name, not of its size. A move is told by an element of the status role: gpui has no live region.
- variables-bar: built.

# charts

Charts and the dashboard are in a crate of their own, `crates/charts` (`sokkel-gpui-charts`).

- chart: built (`Chart` over a `ChartSpec` in 28 kinds, `ChartLegend` with `LegendState`).
  - `ChartImage` draws a chart with its title and legend as an SVG or a PNG.
  - `ChartGrid` draws one chart for each label of a field. The charts of a grid share the value axes of the kinds that
    are drawn along categories. Each chart has its own histogram bins, radar and bullet ends, and heatmap scale, unless
    the spec sets them.
  - For 1,000 rows or more, the chart keeps the result of a reading. It reads the rows again if they are a different
    `Rc`, or if it must read them in a different way.
  - For more than 2,000 points, a scatter draws only the last three points at one place, because the points under them
    are not visible. If that is still more than 10,000 points, it counts places up to 4 px apart as one place. The
    pointer still finds each point.
  - The arrow keys step through the marks of a chart. A screen reader says each mark as the value of the chart.
  - `Chart::on_press` gives the category that the user presses, as its index and its name. Enter and Space press the
    category that the arrow keys went to. It is for the kinds that draw along categories. A drag is not a press. The web
    does not have it. `ChartPanel`, `TimeSeriesPanel` and `BarPanel` have the same option.
  - The marks of a linked chart and of a candlestick go through each panel, with the label over the first one. The web
    draws no marks in these two kinds.
  - Numbers and dates are in the language of the app (`Catalog::locale`), or in that of `ChartSpec::locale`. This is
    true for ticks, tooltips, readouts, legends and marks. `format_value` and similar functions write English.
    `format_value_in`, `format_number_in` and `format_tick_in` take a locale.
  - A short number keeps its K, M, B and T in every language, but the web's ticks use those of the language. A screen
    reader says the days of a calendar as 2026-03-01, as on the web.
- time-series-panel: built (`TimeSeriesPanel`, and `ChartPanel` for a chart of any other kind in the same frame). It can
  show the rows as a table, and the legend as a list or a table.
  - With `label_every`, a label is centered below its point. A label that would pass an end of the chart moves in, and a
    label that it then covers does not show. On the web, the plot becomes smaller.
  - `on_export` offers the chart in the head as an SVG or a PNG, and `ChartExport::save` asks where to save it. An SVG
    contains the names of its fonts, but not the fonts.
- bar panel: built (`BarPanel`, from sokkel-ui; sokkel-design has no spec for it).
- heatmap-panel: built.
- gauge-panel: built. `.on_export` offers the dial as a picture, as in the other panels.
- bar-gauge: built (each bar is a meter, and its reading is its name).
- stat-panel: built. `none` sets the text for a value that is absent. A stale mark on a filled tile uses the ink of
  the tile. The ink of the warning is not readable there.
- threshold legend: built (`ThresholdLegend`, `threshold_color`).
- kpi row: built. `scroll_on_phone` is the web's `phone="scroll"`.
- dashboard-panel: built. A figure is 16 after a subtitle, also in the frame of a chart.
- dashboard-grid: built.
- dashboard-row: built.
- dashboard-arrange: built (`DashboardArrange`, `DashboardEdit`, `DashboardEditActions`).
  - `DashboardEdit<I>` contains any layout: `DashboardItem`s, or an app's own list of widgets with their options.
  - `palette_label` and `end_words` say what the palette offers and where a new panel goes.
  - `PanelTools` puts the grip, the sizes and the remove button in a head that the app draws itself.
- variables-bar: built.

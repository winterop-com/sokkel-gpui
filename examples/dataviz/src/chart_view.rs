//! A saved or drafted chart drawn as its view: a chart in its panel, the regions shaded on the map,
//! the figures as a table, or one figure. What each reads of its data is kept until the data, the
//! view, the filters or the settings change.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, Pixels, RenderOnce, SharedString, Window, canvas, div, prelude::*, px};
use sokkel_gpui::{Cell, Column, Filter, MenuItem, SortValue, Table};
use sokkel_gpui_charts::data::Cell as Value;
use sokkel_gpui_charts::{
    Chart, ChartExport, ChartFormat, ChartImage, ChartPanel, ChartSpec, DashboardPanel, Stack, StatPanel,
};
use sokkel_gpui_maps::{
    BoundaryLayer, ColorScale, MapControls, MapFeature, MapLegend, MapPopup, MapState, MapValue, MapView,
};

use crate::app::Visualizer;
use crate::files::save_picture;
use crate::model::{Dataset, Decimals, NumberStyle, Preferences, ViewKind, ViewSpec, palette_of};
use crate::shape::{Readings, Shaped, breaks_of, formatter, measure_name, shape};

/// How tall a chart stands on a board, and on one presented full screen.
pub const ON_BOARD: Pixels = px(256.0);
pub const PRESENTED: Pixels = px(384.0);

/// A row of figures, as the table view lists it.
struct Line {
    key: SharedString,
    cells: Vec<Value>,
}

/// The regions' figures, by the regions' ids.
struct Regions {
    figures: HashMap<SharedString, f64>,
    scale: ColorScale,
    /// Some of the regions have no figure.
    missing: bool,
}

/// What is drawn of a view.
pub struct Drawing {
    pub shaped: Shaped,
    pub chart: ChartSpec,
    view: ViewKind,
    measure: String,
    /// The color a single figure is drawn in.
    color: &'static str,
    prefs: Preferences,
    lines: Rc<Vec<Line>>,
    regions: Option<Regions>,
}

fn color_of(palette: Option<&'static [&'static str]>) -> &'static str {
    palette.map_or("chart-2", |tokens| tokens[0])
}

fn chart_spec(shaped: &Shaped, spec: &ViewSpec, measure: &str, prefs: &Preferences) -> ChartSpec {
    let mut chart = ChartSpec::new(shaped.rows.clone())
        .aggregate(shaped.aggregate.combine())
        .horizontal(spec.view == ViewKind::Bar && spec.horizontal)
        .format(formatter(prefs))
        .show_scale(spec.view == ViewKind::Heatmap)
        .fit(spec.view == ViewKind::Scatter);
    if let Some(x) = &shaped.x {
        chart = chart.x(x);
    }
    if let Some(y) = &shaped.y {
        chart = chart.y(y).field_name(y, measure);
    }
    if let Some(series) = &shaped.series {
        chart = chart.series(series);
        if spec.stack && matches!(spec.view, ViewKind::Bar | ViewKind::Area) {
            chart = chart.stack(Stack::Stacked);
        }
    }
    if let Some(value) = &shaped.value {
        chart = chart.value(value);
    }
    if let Some(order) = &shaped.order {
        chart = chart.order(order.iter().cloned());
    }
    match palette_of(&spec.palette, prefs) {
        Some(tokens) => chart.palette(tokens.iter().copied()),
        None => chart,
    }
}

thread_local! {
    /// The regions as the map draws them, read once, the first time a map is shown.
    static REGIONS: Rc<[MapFeature]> = {
        let text = include_str!("../../records/data/regions.json");
        MapFeature::collection(text, None).unwrap_or_default().into()
    };
}

fn regions_of(shaped: &Shaped, hue: &'static str) -> Regions {
    let named: HashMap<String, f64> = shaped
        .regions
        .iter()
        .filter_map(|(name, value)| Some((name.to_lowercase(), (*value)?)))
        .collect();
    let values: Vec<f64> = named.values().copied().collect();
    let (figures, all) = REGIONS.with(|regions| {
        let figure = |one: &MapFeature| {
            let name = one.label.as_ref()?.to_lowercase();
            Some((one.id.clone(), *named.get(&name)?))
        };
        let figures: HashMap<SharedString, f64> = regions.iter().filter_map(figure).collect();
        (figures, regions.len())
    });
    // the breaks are round already; the legend writes them short
    let short = formatter(&Preferences {
        numbers: NumberStyle::Compact,
        decimals: Decimals::Auto,
        ..Preferences::default()
    });
    Regions {
        missing: figures.len() < all,
        figures,
        scale: ColorScale::sequential(breaks_of(&values), hue).format(short),
    }
}

impl Drawing {
    pub fn of(read: &Readings, spec: &ViewSpec, filters: &[Filter], prefs: &Preferences) -> Self {
        let shaped = shape(read, spec, filters);
        let measure = measure_name(&read.dataset, spec);
        let color = color_of(palette_of(&spec.palette, prefs));
        let lines = shaped.table.rows.iter().enumerate();
        let lines = lines.filter(|_| spec.view == ViewKind::Table).map(|(at, cells)| Line {
            key: at.to_string().into(),
            cells: cells.clone(),
        });
        Self {
            chart: chart_spec(&shaped, spec, &measure, prefs),
            lines: Rc::new(lines.collect()),
            regions: (spec.view == ViewKind::Map).then(|| regions_of(&shaped, color)),
            view: spec.view,
            measure,
            color,
            prefs: prefs.clone(),
            shaped,
        }
    }

    /// Why nothing is drawn.
    fn empty(&self) -> Option<SharedString> {
        let shaped = &self.shaped;
        match shaped.problem {
            Some(problem) => Some(problem.into()),
            None if !shaped.empty => None,
            None if shaped.read == 0 => Some("No rows match the filters.".into()),
            None => Some("Nothing to draw from these rows.".into()),
        }
    }

    /// The figures as rows, each written as the settings say.
    fn table(&self) -> Table<Line> {
        let write = formatter(&self.prefs);
        let columns = self.shaped.table.names.iter().enumerate().map(|(at, name)| {
            let cell = move |line: &Line| match line.cells.get(at) {
                Some(Value::Number(value)) => Cell::text(write(*value)),
                Some(Value::Text(text)) => Cell::text(text.clone()),
                _ => Cell::text("-").muted(),
            };
            let column =
                Column::new(at.to_string(), name.clone(), cell).sort(move |line: &Line| sorted(&line.cells[at]));
            if at == 0 {
                column.share(px(128.0), 1.0)
            } else {
                column.content_from(px(96.0)).end()
            }
        });
        let columns: Vec<_> = columns.collect();
        Table::new(
            "figures",
            "Figures",
            self.lines.clone(),
            |line: &Line| line.key.clone(),
            columns,
        )
        .min_width(None)
        .stack_below(px(360.0))
        .fixed_columns()
        .unframed()
        .fill()
    }

    /// The chart drawn small, for a card; none for a view no chart draws or with nothing in it.
    pub fn small(&self, id: impl Into<gpui::ElementId>, label: String) -> Option<Chart> {
        let kind = self.view.chart().filter(|_| self.empty().is_none())?;
        Some(Chart::new(id, kind, self.chart.clone()).named(label).fill())
    }

    /// The chart as a picture under its title, `room` large.
    pub fn picture(
        &self,
        title: &str,
        room: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<ChartExport> {
        let kind = self.view.chart()?;
        let image = ChartImage::new(kind, &self.chart, title.to_owned(), None, room, window, cx);
        Some(ChartExport {
            image,
            format: ChartFormat::Png,
        })
    }
}

/// A value as a table sorts it: what is missing last.
pub fn sorted(value: &Value) -> SortValue {
    match value {
        Value::Number(value) => SortValue::Number(*value),
        Value::Text(text) => SortValue::Text(text.clone().into()),
        Value::Null => SortValue::Missing,
    }
}

/// What a drawing was made from.
struct Asked {
    read: Rc<Readings>,
    spec: ViewSpec,
    filters: Vec<Filter>,
    prefs: Preferences,
}

/// The drawings of the page shown, by the places they stand in.
#[derive(Default)]
pub struct Drawings(RefCell<HashMap<String, (Asked, Rc<Drawing>)>>);

impl Drawings {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

impl Visualizer {
    /// What a view draws at a place on the page, read again only once something it draws from
    /// changed.
    pub fn drawing(&self, place: &str, dataset: &Dataset, spec: &ViewSpec, filters: &[Filter]) -> Rc<Drawing> {
        let read = self.readings(dataset);
        let mut kept = self.drawings.0.borrow_mut();
        let same = |asked: &Asked| {
            let written = |prefs: &Preferences| (prefs.numbers, prefs.decimals);
            Rc::ptr_eq(&asked.read, &read)
                && asked.spec == *spec
                && asked.filters == filters
                && asked.prefs.palette == self.prefs.palette
                && written(&asked.prefs) == written(&self.prefs)
        };
        if let Some((_, drawing)) = kept.get(place).filter(|(asked, _)| same(asked)) {
            return drawing.clone();
        }
        let drawing = Rc::new(Drawing::of(&read, spec, filters, &self.prefs));
        let asked = Asked {
            read,
            spec: spec.clone(),
            filters: filters.to_vec(),
            prefs: self.prefs.clone(),
        };
        kept.insert(place.to_owned(), (asked, drawing.clone()));
        drawing
    }
}

/// Where the last chart drawn on a page of its own stood, for a picture of it as large.
pub type Paper = Rc<std::cell::Cell<gpui::Size<Pixels>>>;

/// A chart in its panel.
#[derive(IntoElement)]
pub struct ChartView {
    id: SharedString,
    title: SharedString,
    subtitle: SharedString,
    drawing: Rc<Drawing>,
    height: Pixels,
    menu: Vec<MenuItem>,
    page: Option<Paper>,
}

impl ChartView {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
        drawing: Rc<Drawing>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            drawing,
            height: ON_BOARD,
            menu: Vec::new(),
            page: None,
        }
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }

    pub fn menu(mut self, items: Vec<MenuItem>) -> Self {
        self.menu = items;
        self
    }

    /// On a page of its own, whose tools stand in the page's head: `paper` hears how large it is.
    pub fn on_page(mut self, paper: &Paper) -> Self {
        self.page = Some(paper.clone());
        self
    }
}

impl RenderOnce for ChartView {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            id,
            title,
            subtitle,
            drawing,
            height,
            menu,
            page,
        } = self;
        let empty = drawing.empty();
        if let Some(kind) = drawing.view.chart() {
            let name = title.clone();
            let panel = ChartPanel::new(id, title, kind, drawing.chart.clone())
                .subtitle(subtitle)
                .height(height)
                .menu(menu)
                .empty(empty)
                .on_export(move |export, window, cx| save_picture(&name, export, window, cx));
            let Some(paper) = page else {
                return panel.into_any_element();
            };
            let ruler = canvas(
                move |bounds, _, _| paper.set(gpui::size(bounds.size.width - px(32.0), height)),
                |_, (), _, _| {},
            );
            return div()
                .relative()
                .w_full()
                .child(panel)
                .child(ruler.absolute().inset_0())
                .into_any_element();
        }
        if drawing.view == ViewKind::Stat {
            let stat = &drawing.shaped.stat;
            let value = stat.value.as_number().filter(|_| drawing.shaped.problem.is_none());
            let mut panel = StatPanel::new(id, title, value)
                .format(formatter(&drawing.prefs))
                .color(drawing.color)
                .note(format!("{} \u{b7} {subtitle}", drawing.measure))
                .menu(menu);
            if let Some(line) = &stat.sparkline {
                panel = panel.sparkline(line.iter().copied());
            }
            if let Some(delta) = &stat.delta {
                panel = panel.change(delta.clone());
            }
            return match page {
                Some(_) => div().flex().w_full().min_h(px(224.0)).child(panel).into_any_element(),
                None => panel.into_any_element(),
            };
        }
        let content: AnyElement = if drawing.view == ViewKind::Map {
            RegionMap {
                id: id.clone(),
                drawing: drawing.clone(),
            }
            .into_any_element()
        } else {
            drawing.table().into_any_element()
        };
        // as tall as its panel asks, and the whole of the window it is opened in
        let body = div()
            .relative()
            .flex_grow_1()
            .min_h(height)
            .child(div().absolute().inset_0().flex().flex_col().child(content));
        DashboardPanel::new(id, title)
            .subtitle(subtitle)
            .menu(menu)
            .expandable(true)
            .flush()
            .empty(empty)
            .child(body)
            .into_any_element()
    }
}

/// The view's figures shaded on the regions they name, with a legend and the picked region's
/// figure.
#[derive(IntoElement)]
struct RegionMap {
    id: SharedString,
    drawing: Rc<Drawing>,
}

impl RenderOnce for RegionMap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let map = window.use_keyed_state(self.id, cx, |_, _| MapState::new());
        let measure = &self.drawing.measure;
        let areas = REGIONS.with(Rc::clone);
        let Some(regions) = &self.drawing.regions else {
            return div().into_any_element();
        };
        let mut legend = MapLegend::new()
            .title(measure.clone())
            .scale(regions.scale.clone())
            .captions("Less", "More");
        if regions.missing {
            legend = legend.no_data_label("No figure");
        }
        let picked = map.read(cx).selected();
        let picked = picked.and_then(|id| areas.iter().find(|one| one.id == *id));
        let popup = picked.map(|area| {
            let figure = regions.figures.get(&area.id);
            let write = formatter(&self.drawing.prefs);
            let figure = figure.map_or_else(|| "No figure".to_owned(), |figure| write(*figure));
            let closes = map.clone();
            MapPopup::of(area.label.clone().unwrap_or_default(), area)
                .description("Region")
                .row(measure.clone(), figure)
                .on_close(move |_, cx| closes.update(cx, |map, cx| map.select(None, cx)))
        });
        let figures = regions.figures.iter();
        let figures = figures.map(|(id, figure)| (id.clone(), MapValue::from(*figure)));
        let controls = MapControls {
            zoom: true,
            fit: false,
            full_screen: false,
            globe: false,
            export: false,
        };
        let view = MapView::new(&map, format!("{measure} by region"))
            .framed(false)
            .controls(controls)
            .with(
                BoundaryLayer::new(areas.clone())
                    .values(figures)
                    .scale(regions.scale.clone()),
            )
            .with(legend);
        match popup {
            Some(popup) => view.with(popup),
            None => view,
        }
        .into_any_element()
    }
}

/// The rows of a dataset that a figure is made of, said under a chart.
pub fn reads_line(dataset: &Dataset, drawing: &Drawing) -> String {
    use crate::model::{counted, counted_as};
    let shaped = &drawing.shaped;
    let shown = shaped.order.as_ref().map(|order| match drawing.view {
        ViewKind::Map => format!(", {} shown", counted(order.len(), "region")),
        _ => format!(", {} shown", counted_as(order.len(), "category", "categories")),
    });
    format!(
        "Reads {} of {}{}. The preview follows every change.",
        counted(shaped.read, "row"),
        dataset.name,
        shown.unwrap_or_default()
    )
}

//! A chart in the frame of a dashboard (sokkel-ui's `ChartFrame` and `ChartPanel`). It has a plain
//! head with tools that show at the pointer, the chart or its rows as a table, and its legend.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Pixels, SharedString, Size, Window, canvas, div, prelude::*, px,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Column, MenuItem, PaintExt, SortValue, Table, TextExt, TextRole, Tokens, Weight, col, focus, icons, ring, row,
    scroll_area, tokens, word,
};

use super::frame::{
    AFTER_SUBTITLE, Expanded, Frame, Hears, Place, ToolPaints, ToolSize, arranged_tools, expand_tool, failure,
    frame_options, info_tool, list_tool, menu_tool, stale_mark,
};
use super::loading::loading_over;
use crate::data::{Row, label_of, number_of};
use crate::{
    Chart, ChartExport, ChartFormat, ChartImage, ChartKind, ChartLegend, ChartPress, ChartSpec, LegendStat,
    LegendState, chart_legend,
};

/// A table legend of more series than this scrolls in a box of its own.
const SHORT_LEGEND: usize = 6;

/// The layout of the legend in a panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PanelLegend {
    #[default]
    List,
    /// A row for each series, with these figures of its values.
    Table(Vec<LegendStat>),
    None,
}

/// A button of the chart's own in a frame's head: its words, and what a press does.
pub(crate) struct HeadButton {
    pub words: SharedString,
    pub lit: bool,
    pub act: Hears<ClickEvent>,
}

/// The chart's frame around `body`, `height` tall where a state stands in its place.
pub(crate) fn chart_frame(
    id: &ElementId,
    mut frame: Frame,
    button: Option<HeadButton>,
    export: Vec<MenuItem>,
    height: Pixels,
    body: impl FnOnce(Place, &mut Window, &mut App) -> AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let t = tokens(window, cx);
    let expanded = Expanded::of(id, &frame, window, cx);
    let size = ToolSize {
        side: t.density("control-xs"),
        icon: px(14.0),
        paints: ToolPaints::Panel,
    };
    let menu = std::mem::take(&mut frame.menu);
    let actions = std::mem::take(&mut frame.actions);
    let arranged = arranged_tools(None, window, cx);
    let figure = frame.figure.take();
    // on a phone the tools are a finger wide and always shown, which can leave the title no room
    let wraps = arranged.is_some() || figure.is_some() || !actions.is_empty() || t.phone;

    let expand = frame
        .expandable
        .then(|| expand_tool(id, &expanded, size, &t, window, cx));
    let export = (!export.is_empty() && frame.failed.is_none() && frame.empty.is_none()).then(|| {
        let id = (id.clone(), "export").into();
        list_tool(id, icons::DOWNLOAD, "chartFrame.export", export, size, &t)
    });
    let menu = (!menu.is_empty()).then(|| menu_tool(id, menu, size, &t));
    let held = focus((id.clone(), "frame"), window, cx).handle;
    let shown = t.phone || held.contains_focused(window, cx);
    let group = SharedString::from(format!("{id:?}"));
    let quiet = |el: Div, shown: bool| {
        el.when(!shown, |el| {
            el.opacity(0.0).group_hover(group.clone(), |el| el.opacity(1.0))
        })
    };
    let button = button
        .filter(|_| frame.failed.is_none() && frame.empty.is_none())
        .map(|button| {
            let HeadButton { words, lit, act } = button;
            quiet(div(), shown || lit).child(words_tool(
                (id.clone(), "view").into(),
                words,
                act,
                size,
                &t,
                window,
                cx,
            ))
        });
    let info = frame
        .info
        .clone()
        .map(|info| info_tool(id, info, word(cx, "chartFrame.info"), ToolPaints::Panel, &t, window, cx));

    let title = row()
        .min_h(px(32.0))
        .min_w_0()
        .gap(px(6.0))
        .map(|el| match (&figure, actions.is_empty(), arranged.is_some()) {
            (Some(_), ..) => el.flex_shrink_1(),
            (None, false, _) => el.flex_grow_1().flex_basis(px(160.0)),
            (None, true, true) => el.flex_grow_1().flex_basis(px(96.0)),
            (None, true, false) if t.phone && frame.subtitle.is_none() => el.flex_grow_1().flex_shrink_1(),
            (None, true, false) => el.flex_1(),
        })
        .when(figure.is_some() && frame.subtitle.is_some(), |el| {
            el.mr(px(AFTER_SUBTITLE - 4.0))
        })
        // the title keeps its whole width while the subtitle gives up room
        .child(
            div()
                .flex_none()
                .max_w_full()
                .truncate()
                .weight(&t, Weight::Medium)
                .child(frame.title.clone()),
        )
        .children(stale_mark(&frame, &t, cx))
        .children(info)
        .children(frame.subtitle.clone().map(|words| {
            div()
                .min_w_0()
                .truncate()
                .text_color(t.color("muted-foreground"))
                .child(words)
        }));
    let head = row()
        .flex_none()
        .min_h(px(32.0))
        .gap(px(4.0))
        .pl(px(12.0))
        .pr(px(6.0))
        .text_role(&t, TextRole::Help)
        .when(wraps, |el| el.flex_wrap())
        .child(title)
        .children(figure.map(|figure| row().min_h(px(32.0)).min_w_0().child(figure)))
        .child(
            row()
                .ml_auto()
                .min_w_0()
                .gap(px(4.0))
                .children(actions)
                .children(button)
                .child(quiet(row(), shown).children(export).children(expand).children(menu))
                .children(arranged),
        );

    let content = if frame.failed.is_some() {
        col()
            .min_h(height)
            .justify_center()
            .child(failure(id, &frame, cx))
            .into_any_element()
    } else if let Some(words) = frame.empty.clone() {
        row()
            .min_h(height)
            .justify_center()
            .text_center()
            .text_role(&t, TextRole::Help)
            .text_color(t.color("muted-foreground"))
            .child(words.unwrap_or_else(|| word(cx, "chartFrame.empty")))
            .into_any_element()
    } else {
        expanded.body(id, &frame, &t, body, window, cx)
    };
    let content = loading_over(id.clone(), frame.loading, content, &t, window, cx)
        .flex_1()
        .px(px(8.0))
        .pb(px(8.0));
    col()
        .group(group)
        .track_focus(&held)
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(t.radius("surface"))
        .border_1()
        .border_color(t.color("border"))
        .bg(t.color("card"))
        .text_color(t.color("card-foreground"))
        .child(head)
        .child(content)
}

/// A head's tool in words.
fn words_tool(
    id: ElementId,
    words: SharedString,
    act: Hears<ClickEvent>,
    size: ToolSize,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let paint = |state: &str| t.paint(&format!("dashboard-panel.base.{state}.tool"));
    let hover = paint("hover");
    let radius = t.length("radius-md");
    let (face, focus) = pressable(id, words.clone(), window, cx);
    face.flex()
        .flex_none()
        .items_center()
        .h(t.target(size.side))
        .px(px(6.0))
        .rounded(radius)
        .paint(paint("rest"))
        .hover(move |el| el.paint(hover))
        .child(words)
        .when_some(paint("focus").outline.filter(|_| focus.visible), |el, outline| {
            el.child(ring(outline, radius, px(0.0)))
        })
        .on_click(move |event, window, cx| act(event, window, cx))
}

/// A dashboard panel with a [`Chart`] of rows.
#[derive(IntoElement)]
pub struct ChartPanel {
    pub(crate) id: ElementId,
    pub(crate) frame: Frame,
    pub(crate) kind: ChartKind,
    pub(crate) spec: ChartSpec,
    pub(crate) options: ChartOptions,
}

/// How a panel shows its chart, whichever panel it is.
pub(crate) struct ChartOptions {
    pub legend: PanelLegend,
    pub height: Pixels,
    pub data: bool,
    pub default_data: bool,
    pub view: Option<bool>,
    pub on_view: Option<Hears<bool>>,
    pub on_export: Option<Hears<ChartExport>>,
    pub on_press: Option<Hears<ChartPress>>,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            legend: PanelLegend::List,
            height: px(192.0),
            data: true,
            default_data: false,
            view: None,
            on_view: None,
            on_export: None,
            on_press: None,
        }
    }
}

/// How the chart shows as builder methods, on a panel that holds [`ChartOptions`] in `options`.
macro_rules! chart_options {
    () => {
        /// An explanation of the content of the panel, behind an info marker beside its title.
        pub fn info(mut self, words: impl Into<gpui::SharedString>) -> Self {
            self.frame.info = Some(words.into());
            self
        }

        pub fn legend(mut self, legend: $crate::PanelLegend) -> Self {
            self.options.legend = legend;
            self
        }

        /// The height of the chart. The default is 192.
        pub fn height(mut self, height: impl Into<gpui::Pixels>) -> Self {
            self.options.height = height.into();
            self
        }

        /// Whether the head has a button that shows the rows of the chart as a table in its place.
        pub fn data(mut self, data: bool) -> Self {
            self.options.data = data;
            self
        }

        /// Shows the rows at the start, and not the chart.
        pub fn default_data(mut self) -> Self {
            self.options.default_data = true;
            self
        }

        /// Whether the rows show, when the app controls it.
        pub fn data_shown(mut self, shown: bool) -> Self {
            self.options.view = Some(shown);
            self
        }

        /// Called when the user changes to the rows, or back to the chart.
        pub fn on_data_change(mut self, change: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static) -> Self {
            self.options.on_view = Some(std::rc::Rc::new(change));
            self
        }

        /// Adds an export of the chart to the head, as an SVG or a PNG with its title and legend.
        /// `export` is called with the chart, and [`ChartExport::save`]($crate::ChartExport::save)
        /// asks the user for a place.
        pub fn on_export(
            mut self,
            export: impl Fn(&$crate::ChartExport, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.options.on_export = Some(std::rc::Rc::new(export));
            self
        }
    };
}
pub(crate) use chart_options;

/// The press on a category as a builder method, on a panel whose chart can be drawn along categories.
macro_rules! press_option {
    () => {
        /// Called with the category that the user presses in the chart, as
        /// [`Chart::on_press`]($crate::Chart::on_press).
        pub fn on_press(
            mut self,
            press: impl Fn(&$crate::ChartPress, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.options.on_press = Some(std::rc::Rc::new(press));
            self
        }
    };
}
pub(crate) use press_option;

impl ChartPanel {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        kind: ChartKind,
        spec: impl Into<ChartSpec>,
    ) -> Self {
        Self {
            id: id.into(),
            frame: Frame {
                title: title.into(),
                expandable: true,
                ..Frame::default()
            },
            kind,
            spec: spec.into(),
            options: ChartOptions::default(),
        }
    }

    frame_options!();
    chart_options!();
    press_option!();
}

impl RenderOnce for ChartPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            frame,
            kind,
            spec,
            options,
        } = self;
        let spec = spec.said(cx);
        let state = window.use_keyed_state((id.clone(), "legend"), cx, |_, _| LegendState::default());
        let own = window.use_keyed_state((id.clone(), "rows"), cx, |_, _| options.default_data);
        let tabled = options.view.unwrap_or(*own.read(cx));
        let offers = options.data && kind != ChartKind::Gauge && !spec.rows.is_empty();
        let button = offers.then(|| {
            let (held, change) = (options.view.is_some(), options.on_view.clone());
            HeadButton {
                words: word(cx, if tabled { "chartFrame.chart" } else { "chartFrame.data" }),
                lit: tabled,
                act: Rc::new(move |_, window, cx| {
                    if !held {
                        own.update(cx, |own, cx| {
                            *own = !tabled;
                            cx.notify();
                        });
                    }
                    if let Some(change) = &change {
                        change(&!tabled, window, cx);
                    }
                }),
            }
        });
        let title = frame.title.clone();
        let size = window.use_keyed_state((id.clone(), "size"), cx, |_, _| Size::default());
        let export = options.on_export.filter(|_| !(tabled && offers)).map(|export| {
            let item = |words: &str, format: ChartFormat| {
                let (export, state, size) = (export.clone(), state.clone(), size.clone());
                let (spec, title, subtitle) = (spec.clone(), title.clone(), frame.subtitle.clone());
                MenuItem::from(MenuItem::action(word(cx, words), move |_, window, cx| {
                    let mut shown = state.read(cx).over(&spec);
                    shown.hovered = None;
                    let room = *size.read(cx);
                    let image = ChartImage::new(kind, &shown, title.clone(), subtitle.clone(), room, window, cx);
                    export(&ChartExport { image, format }, window, cx);
                }))
            };
            vec![
                item("chartFrame.svg", ChartFormat::Svg),
                item("chartFrame.png", ChartFormat::Png),
            ]
        });
        let (body_id, legend) = (id.clone(), options.legend);
        let (height, press) = (options.height, options.on_press);
        let body = move |place: Place, window: &mut Window, cx: &mut App| {
            let t = tokens(window, cx);
            let items = match legend {
                PanelLegend::None => Vec::new(),
                _ => chart_legend(kind, &spec, &t, cx),
            };
            let shown = state.read(cx).over(&spec);
            let hidden = shown.hidden.clone();
            let room = |el: Div| match place {
                Some(_) => el.flex_1().min_h_0(),
                None => el.h(height).flex_none(),
            };
            let drawn = if tabled && offers {
                room(col()).child(data_table(
                    (body_id.clone(), "data").into(),
                    title,
                    kind,
                    spec.clone(),
                    &t,
                    window,
                    cx,
                ))
            } else {
                let ruler = canvas(
                    move |at, _, cx| size.update(cx, |size, _| *size = at.size),
                    |_, (), _, _| {},
                );
                room(col())
                    .relative()
                    .child(
                        Chart::new((body_id.clone(), "chart"), kind, shown)
                            .named(title)
                            .hears_press(press.clone())
                            .fill(),
                    )
                    .child(ruler.absolute().inset_0())
            };
            col()
                .when_some(place, |el, height| el.h(height))
                .gap(px(4.0))
                .child(drawn)
                .when(!items.is_empty(), |el| {
                    let many = items.len() > SHORT_LEGEND;
                    let mut list = ChartLegend::new((body_id.clone(), "list"), items)
                        .hidden(hidden)
                        .format(move |value| spec.written(Some(value)));
                    let table = matches!(legend, PanelLegend::Table(_));
                    if let PanelLegend::Table(stats) = legend {
                        list = list.table(stats);
                    }
                    let (toggles, hovers) = (state.clone(), state);
                    let list = list
                        .on_toggle(move |key, _, cx| {
                            toggles.update(cx, |state, cx| {
                                state.toggle(key);
                                cx.notify();
                            });
                        })
                        .on_hover(move |key, _, cx| {
                            hovers.update(cx, |state, cx| {
                                state.hovered = key.map(str::to_owned);
                                cx.notify();
                            });
                        });
                    if table && many {
                        el.child(
                            scroll_area((body_id, "legend"), window, cx, |area| area.child(list))
                                .flex_none()
                                .max_h(px(160.0)),
                        )
                    } else {
                        el.child(list)
                    }
                })
                .into_any_element()
        };
        chart_frame(&id, frame, button, export.unwrap_or_default(), height, body, window, cx)
    }
}

/// One column of a chart's rows: a field its spec reads.
struct DataColumn {
    field: String,
    numeric: bool,
}

/// The fields a spec reads, from the outermost in: the path, `x`, `series`, then its figures. A
/// fan's bands stand around its `y`, their lows from the outermost in and their highs back out.
fn data_columns(kind: ChartKind, spec: &ChartSpec) -> Vec<DataColumn> {
    let mut columns: Vec<DataColumn> = Vec::new();
    let mut add = |field: &str, numeric: bool| {
        if !columns.iter().any(|column| column.field == field) {
            columns.push(DataColumn {
                field: field.to_owned(),
                numeric,
            });
        }
    };
    spec.path.iter().for_each(|field| add(field, false));
    let numbers = matches!(kind, ChartKind::Scatter | ChartKind::Parallel | ChartKind::Histogram);
    spec.x.iter().for_each(|field| add(field, numbers));
    spec.series.iter().for_each(|field| add(field, false));
    if let Some(ohlc) = &spec.ohlc {
        [&ohlc.open, &ohlc.high, &ohlc.low, &ohlc.close]
            .into_iter()
            .chain(&ohlc.volume)
            .for_each(|field| add(field, true));
    }
    spec.bands.iter().for_each(|band| add(&band.low, true));
    spec.y.iter().for_each(|field| add(field, true));
    spec.bands.iter().rev().for_each(|band| add(&band.high, true));
    [&spec.value, &spec.history, &spec.points]
        .into_iter()
        .flatten()
        .for_each(|field| add(field, true));
    columns
}

/// The letters of the longest cell in each of a table's columns, kept while the rows are the same:
/// the longest by its letters stands for the widest, as measuring every cell is dear.
struct Longest {
    rows: Rc<[Row]>,
    unit: String,
    letters: Vec<usize>,
}

/// How many pixels a column's longest cell or its head takes, a long label cut at 224.
fn column_width(column: &DataColumn, longest: usize, t: &Tokens, window: &Window) -> Pixels {
    let digit = t.role(TextRole::Body).width(&"0".into(), t, window);
    let width = digit * longest as f32 + px(24.0);
    if column.numeric { width } else { width.min(px(224.0)) }
}

fn data_cell(column: &DataColumn, row: &Row, spec: &ChartSpec) -> String {
    let value = row.get(&column.field);
    match number_of(value).filter(|_| column.numeric) {
        Some(figure) => spec.written(Some(figure)),
        None if value.is_none_or(|value| value.is_null()) => "\u{2014}".to_owned(),
        None => label_of(value),
    }
}

/// A chart's rows as a table, in the fields its spec reads and written as it writes them.
fn data_table(
    id: ElementId,
    title: SharedString,
    kind: ChartKind,
    spec: ChartSpec,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let spec = Rc::new(spec);
    let columns = data_columns(kind, &spec);
    let count = || {
        let longest = |column| {
            spec.rows
                .iter()
                .map(|row| data_cell(column, row, &spec).chars().count())
                .max()
        };
        Longest {
            rows: spec.rows.clone(),
            unit: spec.unit.clone(),
            letters: columns.iter().map(|column| longest(column).unwrap_or(0)).collect(),
        }
    };
    let kept = window.use_keyed_state((id.clone(), "longest"), cx, |_, _| count());
    let same = {
        let kept = kept.read(cx);
        Rc::ptr_eq(&kept.rows, &spec.rows) && kept.unit == spec.unit && kept.letters.len() == columns.len()
    };
    if !same {
        kept.update(cx, |kept, _| *kept = count());
    }
    let letters = kept.read(cx).letters.clone();
    let columns: Vec<Column<usize>> = columns
        .into_iter()
        .zip(letters)
        .map(|(column, letters)| {
            let head = spec.named(&column.field).to_owned();
            let width = column_width(&column, letters.max(head.chars().count()), t, window);
            let numeric = column.numeric;
            let (cells, sorted, field) = (spec.clone(), spec.clone(), column.field.clone());
            let made = Column::new(column.field.clone(), head, move |at: &usize| {
                data_cell(&column, &cells.rows[*at], &cells)
            })
            .share(width, 1.0);
            if numeric {
                made.end().sort(move |at| {
                    number_of(sorted.rows[*at].get(&field)).map_or(SortValue::Missing, SortValue::Number)
                })
            } else {
                made.sort(move |at| SharedString::from(label_of(sorted.rows[*at].get(&field))))
            }
        })
        .collect();
    let rows: Vec<usize> = (0..spec.rows.len()).collect();
    Table::new(id, title, rows, |at| at.to_string().into(), columns)
        .unframed()
        .bar(false)
        .stack_below(None)
        .min_width(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChartBand;

    #[test]
    fn a_fans_bands_stand_around_its_median() {
        let spec = ChartSpec::new(Vec::new())
            .x("day")
            .y("median")
            .band(ChartBand::new("q10", "q90"))
            .band(ChartBand::new("q25", "q75"))
            .history("runs");
        let fields: Vec<String> = data_columns(ChartKind::Fan, &spec)
            .into_iter()
            .map(|c| c.field)
            .collect();
        assert_eq!(fields, ["day", "q10", "q25", "median", "q75", "q90", "runs"]);
    }

    #[test]
    fn a_missing_figure_is_a_dash_and_a_label_is_itself() {
        let spec = ChartSpec::new(Vec::new()).unit(" s");
        let row = Row::of([
            ("job", crate::data::Cell::from("send-digest")),
            ("took", crate::data::Cell::Null),
        ]);
        let column = |field: &str, numeric| DataColumn {
            field: field.into(),
            numeric,
        };
        assert_eq!(data_cell(&column("took", true), &row, &spec), "\u{2014}");
        assert_eq!(data_cell(&column("job", false), &row, &spec), "send-digest");
    }
}

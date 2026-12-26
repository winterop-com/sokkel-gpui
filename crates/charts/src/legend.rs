//! The legend of a chart: the entries of each kind, which hide and emphasize their series. It is a
//! row that wraps, or a table of figures.

use std::rc::Rc;

use gpui::{App, ElementId, Hsla, Pixels, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::number_to;
use sokkel_gpui::{
    PaintExt, TextExt, TextRole, Tokens, code_width, col, focus, locale, probe, ring, row, tokens, word,
};

use crate::look::token_color;
use crate::slices::scatter_groups;
use crate::spec::{ChartKind, ChartSpec, Format};
use crate::{flows, line_kinds, radial, spread_kinds, stacked};

/// One entry of a legend: its name, its color and, for the figures of a table, its values.
#[derive(Clone, Debug)]
pub struct LegendItem {
    pub key: String,
    pub label: String,
    pub color: Hsla,
    pub values: Vec<Option<f64>>,
}

/// The legend of a chart of `kind` for `spec`, as `chartLegend` on the web.
///
/// - Bars, lines, areas and radars, and a rose of several series, have an entry for each series.
/// - A pie or a ring has its slices, and a scatter or a parallel chart has its groups.
/// - A rings chart has its rings with their figures.
/// - A treemap or a sunburst has its top branches, and a sankey has its first stage. Each has its
///   figure.
/// - A heatmap, a calendar and a gauge have no legend. The shades of the first two show their
///   meaning.
pub fn chart_legend(kind: ChartKind, spec: &ChartSpec, t: &Tokens, cx: &App) -> Vec<LegendItem> {
    // in the words the chart itself is drawn with, since an entry hides its series by them
    let spec = &spec.clone().said(cx);
    match kind {
        ChartKind::Bar
        | ChartKind::Line
        | ChartKind::Area
        | ChartKind::Step
        | ChartKind::Stream
        | ChartKind::Dual
        | ChartKind::Linked => {
            // the series' own figures, not their shares
            let plain = ChartSpec {
                stack: None,
                ..spec.clone()
            };
            plain.pivot().map_or_else(Vec::new, |data| {
                data.series
                    .into_iter()
                    .enumerate()
                    .map(|(index, entry)| LegendItem {
                        key: entry.name.clone(),
                        color: spec.color_of(t, &entry.name, index),
                        // a linked chart's panels go by what their fields are called
                        label: if kind == ChartKind::Linked {
                            spec.named(&entry.name).to_owned()
                        } else {
                            entry.name
                        },
                        values: entry.values,
                    })
                    .collect()
            })
        }
        ChartKind::Pie | ChartKind::Donut => spec.pivot().map_or_else(Vec::new, |data| {
            let values = data.series.first().map(|s| s.values.clone()).unwrap_or_default();
            data.categories
                .into_iter()
                .enumerate()
                .map(|(index, name)| LegendItem {
                    key: name.clone(),
                    color: spec.color_of(t, &name, index),
                    values: vec![values.get(index).copied().flatten()],
                    label: name,
                })
                .collect()
        }),
        ChartKind::Scatter => scatter_groups(spec)
            .into_iter()
            .enumerate()
            .map(|(index, name)| LegendItem {
                key: name.clone(),
                color: spec.color_of(t, &name, index),
                values: Vec::new(),
                label: name,
            })
            .collect(),
        ChartKind::Heatmap | ChartKind::Boxplot | ChartKind::Gauge | ChartKind::Calendar => Vec::new(),
        ChartKind::Histogram => spread_kinds::histogram_legend(t, spec),
        ChartKind::Waterfall => spread_kinds::waterfall_legend(t, spec),
        ChartKind::Funnel => spread_kinds::funnel_legend(t, spec),
        ChartKind::Bullet => spread_kinds::bullet_legend(t, spec),
        ChartKind::Range => line_kinds::range_legend(t, spec),
        ChartKind::Fan => line_kinds::fan_legend(t, spec),
        ChartKind::Candlestick => candlestick_legend(t, spec),
        ChartKind::Radar | ChartKind::Rose => {
            let plain = ChartSpec {
                stack: None,
                ..spec.clone()
            };
            let series = plain.pivot().map(|data| data.series).unwrap_or_default();
            // a rose of one series colors its categories, and lists none
            if kind == ChartKind::Rose && series.len() <= 1 {
                return Vec::new();
            }
            series
                .into_iter()
                .enumerate()
                .map(|(index, entry)| LegendItem {
                    key: entry.name.clone(),
                    color: spec.color_of(t, &entry.name, index),
                    label: entry.name,
                    values: entry.values,
                })
                .collect()
        }
        ChartKind::Rings => radial::ring_figures(spec)
            .into_iter()
            .enumerate()
            .map(|(index, figure)| LegendItem {
                key: figure.name.clone(),
                color: spec.color_of(t, &figure.name, index),
                values: vec![figure.value],
                label: figure.name,
            })
            .collect(),
        ChartKind::Treemap | ChartKind::Sunburst | ChartKind::Sankey => {
            let Some(first) = spec.path.first() else {
                return Vec::new();
            };
            let (nodes, _) = flows::flows(
                &spec.rows,
                std::slice::from_ref(first),
                spec.y.first().map(String::as_str),
                spec.order.as_deref(),
            );
            flows::top_of(spec, first)
                .into_iter()
                .enumerate()
                .map(|(index, name)| LegendItem {
                    key: name.clone(),
                    color: spec.color_of(t, &name, index),
                    values: vec![nodes.iter().find(|node| node.name == name).map(|node| node.value)],
                    label: name,
                })
                .collect()
        }
        ChartKind::Parallel => scatter_groups(spec)
            .into_iter()
            .enumerate()
            .map(|(index, name)| LegendItem {
                key: name.clone(),
                color: spec.color_of(t, &name, index),
                values: Vec::new(),
                label: name,
            })
            .collect(),
    }
}

/// A candlestick chart's legend, as the web's `candlestickLegend`: its rises and its falls, each
/// with its changes from open to close, then its moving averages.
fn candlestick_legend(t: &Tokens, spec: &ChartSpec) -> Vec<LegendItem> {
    let (Some(x), Some(ohlc)) = (spec.x.as_deref(), spec.ohlc.as_ref()) else {
        return Vec::new();
    };
    let (_, candles) = stacked::candles_of(&spec.rows, x, ohlc, spec.order.as_deref());
    let (rise, fall) = stacked::tones(spec);
    let changes = |up: bool| {
        candles
            .iter()
            .flatten()
            .filter(|candle| candle.rose() == up)
            .map(|candle| Some(candle.close - candle.open))
            .collect()
    };
    let mut items = vec![
        LegendItem {
            key: spec.wording().rise.clone(),
            label: spec.wording().rise.clone(),
            color: token_color(t, &rise),
            values: changes(true),
        },
        LegendItem {
            key: spec.wording().fall.clone(),
            label: spec.wording().fall.clone(),
            color: token_color(t, &fall),
            values: changes(false),
        },
    ];
    for (index, (name, values)) in stacked::averages_of(spec, &candles).into_iter().enumerate() {
        items.push(LegendItem {
            key: name.clone(),
            color: spec.color_of(t, &name, index),
            label: name,
            values,
        });
    }
    items
}

/// A figure that the table of a legend calculates from the values of each series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegendStat {
    Min,
    Max,
    Avg,
    /// The last figure that is not missing.
    Current,
}

impl LegendStat {
    pub const ALL: [Self; 4] = [Self::Min, Self::Max, Self::Avg, Self::Current];

    fn word(self) -> &'static str {
        match self {
            Self::Min => "chartLegend.min",
            Self::Max => "chartLegend.max",
            Self::Avg => "chartLegend.avg",
            Self::Current => "chartLegend.current",
        }
    }

    /// The figure of the values, without the missing ones. It is `None` when there are no values.
    pub fn of(self, values: &[Option<f64>]) -> Option<f64> {
        let figures = || values.iter().flatten().copied().filter(|value| value.is_finite());
        match self {
            Self::Min => figures().reduce(f64::min),
            Self::Max => figures().reduce(f64::max),
            Self::Avg => {
                let count = figures().count();
                (count > 0).then(|| figures().sum::<f64>() / count as f64)
            }
            Self::Current => figures().next_back(),
        }
    }
}

/// A legend's figure in a locale: grouped, at most two decimals below ten and one above.
fn figure_of(value: f64, locale: &str) -> String {
    number_to(value, 0..=if value.abs() < 10.0 { 2 } else { 1 }, locale)
}

/// The state of a legend for its chart: the hidden series, and the series with the pointer or the
/// focus.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegendState {
    pub hidden: Vec<String>,
    pub hovered: Option<String>,
}

impl LegendState {
    /// Hides the series `key`, or shows it again. A hidden series does not keep the emphasis.
    pub fn toggle(&mut self, key: &str) {
        match self.hidden.iter().position(|one| one == key) {
            Some(at) => {
                self.hidden.remove(at);
                self.hovered = Some(key.to_owned());
            }
            None => {
                self.hidden.push(key.to_owned());
                self.hovered = None;
            }
        }
    }

    /// `spec` with the state of the legend: without the hidden series, and with the emphasized one.
    pub fn over(&self, spec: &ChartSpec) -> ChartSpec {
        let mut spec = spec.clone();
        for key in &self.hidden {
            if spec.shown(key) {
                spec.hidden.push(key.clone());
            }
        }
        if self.hovered.is_some() {
            spec.hovered.clone_from(&self.hovered);
        }
        spec
    }
}

type OnToggle = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnHover = Rc<dyn Fn(Option<&str>, &mut Window, &mut App)>;

/// A legend beside a chart and not in it. The app or a panel holds the state ([`LegendState`]) and
/// gives it to the spec of the chart.
#[derive(IntoElement)]
pub struct ChartLegend {
    id: ElementId,
    items: Vec<LegendItem>,
    hidden: Vec<String>,
    stats: Option<Vec<LegendStat>>,
    figures: bool,
    format: Option<Format>,
    on_toggle: Option<OnToggle>,
    on_hover: Option<OnHover>,
}

impl ChartLegend {
    pub fn new(id: impl Into<ElementId>, items: Vec<LegendItem>) -> Self {
        Self {
            id: id.into(),
            items,
            hidden: Vec::new(),
            stats: None,
            figures: false,
            format: None,
            on_toggle: None,
            on_hover: None,
        }
    }

    /// The keys of the hidden series.
    pub fn hidden(mut self, hidden: impl Into<Vec<String>>) -> Self {
        self.hidden = hidden.into();
        self
    }

    /// Shows each entry as a row of a table with these figures.
    pub fn table(mut self, stats: impl Into<Vec<LegendStat>>) -> Self {
        self.stats = Some(stats.into());
        self
    }

    /// Whether each entry shows its last figure after its label.
    pub fn figures(mut self, figures: bool) -> Self {
        self.figures = figures;
        self
    }

    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    pub fn on_toggle(mut self, toggle: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(toggle));
        self
    }

    /// Called with the key of the entry with the pointer or the focus, and with `None` when there
    /// is none.
    pub fn on_hover(mut self, hover: impl Fn(Option<&str>, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(hover));
        self
    }

    fn written(&self, value: f64, cx: &App) -> String {
        match &self.format {
            Some(format) => format(value),
            None => figure_of(value, locale(cx)),
        }
    }

    /// The button an entry is, without its look: pressed while its series is drawn.
    fn entry(&self, index: usize, t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::Stateful<gpui::Div> {
        let item = &self.items[index];
        let off = self.hidden.contains(&item.key);
        let id = ElementId::from((self.id.clone(), item.key.clone()));
        let focus = focus(id.clone(), window, cx);
        let emphasized = window.use_keyed_state((id.clone(), "focused"), cx, |_, _| false);
        let focused = focus.visible && !off;
        if let Some(hover) = self.on_hover.clone().filter(|_| *emphasized.read(cx) != focused) {
            emphasized.update(cx, |held, _| *held = focused);
            let key = focused.then(|| item.key.clone());
            window.defer(cx, move |window, cx| hover(key.as_deref(), window, cx));
        }
        let paint = t.paint("chart.base.focus.legendItem");
        let key = item.key.clone();
        div()
            .id(id)
            .relative()
            .track_focus(&focus.handle.clone().tab_stop(true))
            .role(Role::Button)
            .aria_label(SharedString::from(item.label.clone()))
            .aria_toggled(if off { gpui::Toggled::False } else { gpui::Toggled::True })
            .cursor_pointer()
            .when_some(self.on_toggle.clone(), |el, toggle| {
                el.on_click(move |_, window, cx| toggle(&key, window, cx))
            })
            .when_some(self.on_hover.clone(), |el, hover| {
                let key = item.key.clone();
                el.on_hover(move |over, window, cx| hover((*over && !off).then_some(key.as_str()), window, cx))
            })
            .child(probe(item.label.clone()))
            .when_some(paint.outline.filter(|_| focus.visible), |el, outline| {
                el.child(ring(outline, t.radius("md"), px(0.0)))
            })
    }

    fn swatch(&self, index: usize, t: &Tokens, ink: Hsla) -> gpui::Div {
        let item = &self.items[index];
        let mark = div().square(px(10.0)).rounded(t.radius("mini"));
        if self.hidden.contains(&item.key) {
            mark.border_1().border_color(ink)
        } else {
            mark.bg(item.color)
        }
    }

    fn list(self, t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let mut list = row()
            .id(self.id.clone())
            .role(Role::List)
            .flex_wrap()
            .gap_x(px(4.0))
            .gap_y(px(2.0));
        for (index, item) in self.items.iter().enumerate() {
            let off = self.hidden.contains(&item.key);
            let rest = t.paint(if off {
                "chart.base.hidden.legendItem"
            } else {
                "chart.base.rest.legendItem"
            });
            let ink = rest.ink.unwrap_or(t.color("muted-foreground"));
            let hover = t.paint("chart.base.hover.legendItem");
            let figure = LegendStat::Current.of(&item.values).filter(|_| self.figures);
            list = list.child(
                self.entry(index, t, window, cx)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(t.target(px(24.0)))
                    .px(px(6.0))
                    .rounded(t.radius("md"))
                    .text_role(t, TextRole::Help)
                    .paint(rest)
                    .hover(move |el| el.paint(hover))
                    .child(self.swatch(index, t, ink))
                    .child(div().when(off, |el| el.line_through()).child(item.label.clone()))
                    .when_some(figure, |el, value| {
                        el.child(
                            div()
                                .code_role(t, TextRole::Help)
                                .tabular()
                                .paint(t.paint("chart.base.rest.legendFigure"))
                                .child(self.written(value, cx)),
                        )
                    }),
            );
        }
        list.into_any_element()
    }

    fn rows(self, stats: &[LegendStat], t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let muted = t.color("muted-foreground");
        let line = |el: gpui::Div| el.px(px(8.0)).gap(px(12.0)).min_w_0();
        let written: Vec<Vec<SharedString>> = self
            .items
            .iter()
            .map(|item| {
                let figures = stats.iter().map(|stat| stat.of(&item.values));
                figures
                    .map(|value| value.map_or("\u{2014}".into(), |value| self.written(value, cx).into()))
                    .collect()
            })
            .collect();
        // each column as wide as its widest figure, so a long unit keeps to one line
        let widths: Vec<Pixels> = (0..stats.len())
            .map(|at| {
                let figures = written.iter();
                let wide = figures.map(|row| code_width(&row[at], TextRole::Help, t, window).ceil());
                wide.fold(px(64.0), Pixels::max)
            })
            .collect();
        let figure = |at: usize| div().w(widths[at]).flex_none().text_right().whitespace_nowrap();
        let head = line(row())
            .h(px(28.0))
            .text_role(t, TextRole::Help)
            .text_color(muted)
            .border_b_1()
            .border_color(t.color("border"))
            .child(div().flex_1().min_w_0().child(word(cx, "chartLegend.series")))
            .children(
                stats
                    .iter()
                    .enumerate()
                    .map(|(at, stat)| figure(at).child(word(cx, stat.word()))),
            );
        let mut table = col()
            .id(self.id.clone())
            .role(Role::Table)
            .min_w_0()
            .text_role(t, TextRole::Help)
            .child(head);
        for (index, item) in self.items.iter().enumerate() {
            let off = self.hidden.contains(&item.key);
            let ink = if off { muted } else { t.color("foreground") };
            table =
                table.child(
                    line(row())
                        .h(t.target(px(28.0)))
                        .text_color(ink)
                        .child(
                            self.entry(index, t, window, cx)
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .items_center()
                                // the swatch clear of the ring, which stands inside the cell
                                .mx(px(-6.0))
                                .px(px(6.0))
                                .gap(px(6.0))
                                .rounded(t.radius("sm"))
                                .child(self.swatch(index, t, ink))
                                .child(
                                    div()
                                        .truncate()
                                        .when(off, |el| el.line_through())
                                        .child(item.label.clone()),
                                ),
                        )
                        .children(written[index].iter().enumerate().map(|(at, written)| {
                            figure(at).code_role(t, TextRole::Help).tabular().child(written.clone())
                        })),
                );
        }
        table.into_any_element()
    }
}

impl RenderOnce for ChartLegend {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        match self.stats.take() {
            Some(stats) => self.rows(&stats, &t, window, cx),
            None => self.list(&t, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legend_figure_has_two_decimals_below_ten() {
        assert_eq!(figure_of(1.23456, "en-US"), "1.23");
        assert_eq!(figure_of(1234.56, "en-US"), "1,234.6");
        assert_eq!(figure_of(-12.0, "en-US"), "-12");
        assert_eq!(figure_of(2.5, "en-US"), "2.5");
        assert_eq!(figure_of(1234.56, "nb-NO"), "1\u{a0}234,6");
    }

    #[test]
    fn a_toggled_entry_is_hidden_then_shown() {
        let mut state = LegendState::default();
        state.toggle("failed");
        assert_eq!(state.hidden, ["failed"]);
        assert_eq!(state.hovered, None);
        state.toggle("failed");
        assert!(state.hidden.is_empty());
        assert_eq!(state.hovered.as_deref(), Some("failed"));
    }

    #[test]
    fn a_tables_figures_leave_gaps_out() {
        let values = [Some(4.0), None, Some(1.0), Some(7.0), None];
        assert_eq!(LegendStat::Min.of(&values), Some(1.0));
        assert_eq!(LegendStat::Max.of(&values), Some(7.0));
        assert_eq!(LegendStat::Avg.of(&values), Some(4.0));
        assert_eq!(LegendStat::Current.of(&values), Some(7.0));
        assert_eq!(LegendStat::Avg.of(&[None]), None);
    }
}

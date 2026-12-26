//! Stat panel (sokkel-design `parts/stat-panel`): one reading as a dashboard tile, with a trend
//! behind it, a change, and a meter for a target.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, Role, SharedString, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Button, ChangeWay, ControlSize, MenuItem, PaintExt, TextExt, TextRole, Tokens, Weight, col, icons, locale,
    open_link, ring, row, tokens, word,
};

use super::figure::change_mark;
use super::frame::{Frame, Hears, PanelState, ToolPaints, ToolSize, arranged_tools, info_tool, menu_tool, stale_mark};
use super::loading::loading_over;
use super::threshold_color;
use crate::data::{format_value_in, share_on};
use crate::look::mix_oklab;
use crate::sparkline::spark_area;
use crate::{ChartStep, Format, token_color};

/// The part of the tile that has the color of the reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatColor {
    /// The value.
    #[default]
    Value,
    /// The full tile.
    Background,
    None,
}

#[derive(IntoElement)]
pub struct StatPanel {
    id: ElementId,
    frame: Frame,
    value: Option<f64>,
    unit: Option<SharedString>,
    decimals: Option<usize>,
    format: Option<Format>,
    steps: Vec<ChartStep>,
    color: Option<String>,
    mode: StatColor,
    spark: Vec<f64>,
    change: Option<SharedString>,
    way: Option<ChangeWay>,
    compared: Option<SharedString>,
    good: Option<bool>,
    target: Option<f64>,
    target_range: Option<(f64, f64)>,
    note: Option<SharedString>,
    none: Option<SharedString>,
    press: Option<Hears<ClickEvent>>,
    link: bool,
}

impl StatPanel {
    /// A tile with one reading. `None` shows that there is no data.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, value: impl Into<Option<f64>>) -> Self {
        Self {
            id: id.into(),
            frame: Frame {
                title: title.into(),
                ..Frame::default()
            },
            value: value.into(),
            unit: None,
            decimals: None,
            format: None,
            steps: Vec::new(),
            color: None,
            mode: StatColor::default(),
            spark: Vec::new(),
            change: None,
            way: None,
            compared: None,
            good: None,
            target: None,
            target_range: None,
            note: None,
            none: None,
            press: None,
            link: false,
        }
    }

    /// The unit, as small text after the value: `%`, `ms`.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// The threshold scale that sets the color of the reading.
    pub fn thresholds(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    /// One color token, when there are no thresholds.
    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = Some(token.into());
        self
    }

    pub fn color_mode(mut self, mode: StatColor) -> Self {
        self.mode = mode;
        self
    }

    /// The previous values of the reading, as a faint area at the bottom of the tile.
    pub fn sparkline(mut self, values: impl IntoIterator<Item = f64>) -> Self {
        self.spark = values.into_iter().collect();
        self
    }

    /// The change as text for a reader: `+12%`.
    pub fn change(mut self, change: impl Into<SharedString>) -> Self {
        self.change = Some(change.into());
        self
    }

    /// The direction of the change, when its sign does not show it.
    pub fn way(mut self, way: ChangeWay) -> Self {
        self.way = Some(way);
        self
    }

    /// The comparison of the change: `vs yesterday`.
    pub fn compared(mut self, words: impl Into<SharedString>) -> Self {
        self.compared = Some(words.into());
        self
    }

    /// Whether the change is good. Without it, the change is muted.
    pub fn good(mut self, good: bool) -> Self {
        self.good = Some(good);
        self
    }

    /// The target of the reading, on a meter below it.
    pub fn target(mut self, target: f64) -> Self {
        self.target = Some(target);
        self
    }

    /// The ends of the meter. The default is from 0 to the larger of the reading and the target.
    pub fn target_range(mut self, low: f64, high: f64) -> Self {
        self.target_range = Some((low, high));
        self
    }

    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// The text when there is no value. The default is "No data".
    pub fn none(mut self, words: impl Into<SharedString>) -> Self {
        self.none = Some(words.into());
        self
    }

    /// An explanation of the content of the tile, behind an info marker in its head.
    pub fn info(mut self, words: impl Into<SharedString>) -> Self {
        self.frame.info = Some(words.into());
        self
    }

    /// The items of the tile's own menu.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.frame.menu.extend(items);
        self
    }

    /// The link of the full tile.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        let href = href.into();
        self.press = Some(Rc::new(move |_, window, cx| open_link(&href, window, cx)));
        self.link = true;
        self
    }

    /// Called on a press on the tile.
    pub fn on_select(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self.link = false;
        self
    }

    /// Whether the reading loads again. After 300 ms, the tile becomes dim below a bar.
    pub fn loading(mut self, loading: bool) -> Self {
        self.frame.loading = loading;
        self
    }

    /// Whether the reading did not load. The tile shows this in place of the value, in the words of
    /// the app if there are any.
    pub fn failed(mut self, failed: impl Into<PanelState>) -> Self {
        self.frame.failed = failed.into().0;
        self
    }

    pub fn on_retry(mut self, retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.frame.retry = Some(Rc::new(retry));
        self
    }

    /// Whether the reading is old. The reading stays with a mark, or with the time since when it is
    /// old.
    pub fn stale(mut self, stale: impl Into<PanelState>) -> Self {
        self.frame.stale = stale.into().0;
        self
    }

    fn write(&self, value: f64, cx: &App) -> String {
        match &self.format {
            Some(format) => format(value),
            None => format_value_in(value, self.decimals, locale(cx)),
        }
    }
}

/// A filled tile's ground: its tone's ink darkening across, deeper into the page in the dark.
fn filled_ground(tone: &str, t: &Tokens) -> gpui::Background {
    let name = format!("{tone}-ink");
    let (from, to) = if t.dark {
        let (tone, page) = (token_color(t, tone), t.color("background"));
        (mix_oklab(tone, page, 0.45), mix_oklab(tone, page, 0.34))
    } else {
        let ink = t
            .colors()
            .find(|(key, _)| *key == name)
            .map_or_else(|| token_color(t, tone), |(_, ink)| ink);
        (ink, mix_oklab(ink, t.color("foreground"), 0.8))
    };
    linear_gradient(135.0, linear_color_stop(from, 0.0), linear_color_stop(to, 0.7))
}

impl RenderOnce for StatPanel {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("stat-panel.base.{state}.{piece}"));
        let tone = self
            .value
            .and_then(|value| threshold_color(Some(value), &self.steps).or(self.color.as_deref()))
            .map(str::to_owned);
        let filled = tone.as_deref().filter(|_| self.mode == StatColor::Background);
        let inked = tone
            .as_deref()
            .filter(|_| self.mode == StatColor::Value)
            .map(|tone| token_color(&t, tone));
        let face = if filled.is_some() { "filled" } else { "rest" };
        let written: SharedString = match self.value {
            Some(value) => self.write(value, cx).into(),
            None => self.none.take().unwrap_or_else(|| word(cx, "statPanel.noData")),
        };
        let target = self.target.zip(self.value);

        let look = ToolSize {
            side: px(20.0),
            icon: px(14.0),
            paints: if filled.is_some() {
                ToolPaints::Filled
            } else {
                ToolPaints::Stat
            },
        };
        let info = self
            .frame
            .info
            .take()
            .map(|info| info_tool(&self.id, info, word(cx, "statPanel.info"), look.paints, &t, window, cx));
        let menu = std::mem::take(&mut self.frame.menu);
        let menu = (!menu.is_empty()).then(|| menu_tool(&self.id, menu, look, &t));
        let tool_ink = filled.is_some().then(|| paint("filled", "tool").ink).flatten();
        let arranged = arranged_tools(tool_ink, window, cx);

        let change = self.change.clone().filter(|_| self.value.is_some()).map(|change| {
            let state = match self.good {
                _ if filled.is_some() => "filled",
                None => "rest",
                Some(true) => "good",
                Some(false) => "bad",
            };
            let ink = paint(state, "delta").ink.unwrap_or(t.color("muted-foreground"));
            row()
                .min_w_0()
                .max_w_full()
                .gap(px(6.0))
                .text_color(ink)
                .child(change_mark(change, self.way, ink).weight(&t, Weight::Medium))
                .children(
                    self.compared
                        .clone()
                        .map(|words| div().min_w_0().truncate().child(words)),
                )
        });
        let mut heavy = t.role(TextRole::Help);
        heavy.weight = t.weight(Weight::Medium);
        let title = arranged
            .as_ref()
            .map(|_| heavy.width(&self.frame.title, &t, window).ceil());
        // the change shares the title's line while both fit whole, else drops under it
        let head = row()
            .flex_none()
            .min_h(px(28.0))
            .gap(px(4.0))
            .px(px(10.0))
            .pt(px(4.0))
            .text_role(&t, TextRole::Help)
            .when(arranged.is_some(), |el| el.flex_wrap())
            .child(
                // where the title has no room beside an arranged grid's tools, they take a line of
                // their own
                row()
                    .flex_grow_1()
                    .flex_basis(title.unwrap_or_default())
                    .min_w_0()
                    .flex_wrap()
                    .gap_x(px(4.0))
                    .gap_y(px(2.0))
                    .child(
                        div()
                            .flex_grow_1()
                            .min_w_0()
                            .line_clamp(2)
                            .text_ellipsis()
                            .weight(&t, Weight::Medium)
                            .paint(paint(face, "title"))
                            .child(self.frame.title.clone()),
                    )
                    .children(change),
            )
            // over the cover, so a press on them is theirs alone
            .children(info.map(|info| div().occlude().child(info)))
            .children(menu.map(|menu| div().occlude().child(menu)))
            .children(arranged.map(|tools| div().occlude().ml_auto().child(tools)));

        let content = if let Some(words) = self.frame.failed.clone() {
            let retry = self.frame.retry.clone().map(|retry| {
                div().occlude().child(
                    Button::new((self.id.clone(), "retry"), word(cx, "panelState.retry"))
                        .ghost()
                        .size(ControlSize::Xs)
                        .icon(icons::ROTATE_CW)
                        .ink(paint(face, "tool").ink)
                        .on_click(move |event, window, cx| retry(event, window, cx)),
                )
            });
            col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .px(px(10.0))
                .pb(px(12.0))
                .text_center()
                .text_role(&t, TextRole::Help)
                .child(
                    div()
                        .paint(paint(face, "failure"))
                        .child(words.unwrap_or_else(|| word(cx, "panelState.failed"))),
                )
                .children(retry)
        } else {
            let statistic = t.role(TextRole::Statistic).baseline() - t.role(TextRole::Body).baseline();
            let unit = self.unit.clone().filter(|_| self.value.is_some()).map(|unit| {
                div()
                    .mt(statistic)
                    .text_role(&t, TextRole::Body)
                    .weight(&t, Weight::Medium)
                    .when(filled.is_none() && inked.is_none(), |el| {
                        el.paint(paint("rest", "unit"))
                    })
                    .child(unit)
            });
            let value = div()
                .flex()
                .items_start()
                .gap(px(4.0))
                .tabular()
                .map(|el| match self.value {
                    Some(_) => el.child(div().text_role(&t, TextRole::Statistic).child(written.clone())),
                    None => el
                        .text_role(&t, TextRole::DetailTitle)
                        .paint(paint("noData", "value"))
                        .child(written.clone()),
                });
            let meter = target.map(|(target, value)| {
                let (low, high) = self.target_range.unwrap_or((0.0, value.max(target)));
                let share = |reading| relative(share_on(reading, low, high) as f32);
                let ink = inked.unwrap_or(t.color(if filled.is_some() { "on-fill" } else { "card-foreground" }));
                let radius = t.radius("mini");
                col()
                    .mt(px(8.0))
                    .mb(px(12.0))
                    .w_full()
                    .max_w(px(192.0))
                    .gap(px(4.0))
                    .child(
                        div()
                            .relative()
                            .h(px(6.0))
                            .rounded(radius)
                            .paint(paint(face, "track"))
                            .child(div().h_full().w(share(value)).rounded(radius).bg(ink))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(-4.0))
                                    .bottom(px(-4.0))
                                    .left(share(target))
                                    .ml(px(-1.0))
                                    .w(px(2.0))
                                    .rounded(radius)
                                    .paint(paint(face, "tick")),
                            ),
                    )
                    .child(
                        row()
                            .justify_center()
                            .gap(px(4.0))
                            .text_role(&t, TextRole::Help)
                            .paint(paint(face, "targetLabel"))
                            .child(word(cx, "statPanel.target"))
                            .child(div().code_role(&t, TextRole::Help).tabular().child(format!(
                                "{}{}",
                                self.write(target, cx),
                                self.unit.clone().unwrap_or_default()
                            ))),
                    )
            });
            col()
                .flex_1()
                .items_center()
                .justify_center()
                .px(px(10.0))
                // the meter keeps its own room under it
                .when(meter.is_none(), |el| el.pb(px(28.0)))
                .when_some(inked, |el, ink| el.text_color(ink))
                .child(value.children(unit))
                .children(stale_mark(&self.frame, &t, cx).map(|mark| {
                    let mark = mark.max_w_full();
                    // the warning's ink does not read on a fill
                    if filled.is_some() {
                        mark.paint(paint("filled", "note"))
                    } else {
                        mark
                    }
                }))
                .children(self.note.clone().map(|note| {
                    div()
                        .max_w_full()
                        .truncate()
                        .text_role(&t, TextRole::Help)
                        .paint(paint(face, "note"))
                        .child(note)
                }))
                .children(meter)
        };

        let radius = t.radius("surface");
        let cover = self.press.clone().map(|press| {
            let name = SharedString::from(format!("{}: {written}", self.frame.title));
            let (face, focus) = pressable((self.id.clone(), "cover"), name, window, cx);
            let outline = paint("focus", "cover").outline.filter(|_| focus.visible);
            face.absolute()
                .inset_0()
                .when(self.link, |el| el.role(Role::Link))
                .on_click(move |event, window, cx| press(event, window, cx))
                .when_some(outline, |el, outline| el.child(ring(outline, radius, px(0.0))))
        });
        let hover = paint("hover", "tile");
        let lights = cover.is_some() && filled.is_none();
        let trend = (self.value.is_some() && !self.spark.is_empty()).then(|| {
            let ink = match inked {
                _ if filled.is_some() => t.color("on-fill"),
                Some(ink) => ink,
                None => t.color("muted-foreground"),
            };
            spark_area(&self.spark, ink)
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(relative(if target.is_some() { 0.25 } else { 0.45 }))
        });
        div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .min_h(px(if target.is_some() { 144.0 } else { 112.0 }))
            .overflow_hidden()
            .rounded(radius)
            .border_1()
            .paint(paint(face, "tile"))
            .when_some(filled, |el, tone| el.bg(filled_ground(tone, &t)))
            .when(lights, |el| el.hover(move |el| el.paint(hover)))
            .children(trend)
            .children(cover)
            .child(head)
            .child(loading_over(self.id, self.frame.loading, content.flex_1(), &t, window, cx).flex_1())
    }
}

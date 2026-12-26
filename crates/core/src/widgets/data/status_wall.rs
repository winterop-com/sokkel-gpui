//! Status wall (sokkel-design `parts/status-wall`): data sources as tiles, for a wall screen that people read from a
//! distance.

use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, Hsla, PathBuilder, Pixels, Point, Role, SharedString, Window, canvas, div,
    linear_color_stop, linear_gradient, point, prelude::*, px,
};

use super::pieces::follows;
use super::{Chip, ChipTone, Freshness, press};
use crate::widgets::{button::Click, field::halo, frame::own_width};
use crate::{
    ControlSize, Icon, PaintExt, TextExt, TextRole, Tokens, col, dot, focus, live, probe, ring, row, tokens, word,
};

const GAP: f32 = 12.0;

/// The state of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallStatus {
    Up,
    Degraded,
    Down,
    /// Not known yet.
    Unknown,
}

impl WallStatus {
    fn key(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Degraded => "degraded",
            Self::Down => "down",
            Self::Unknown => "unknown",
        }
    }
}

/// One source.
#[derive(IntoElement)]
pub struct StatusTile {
    id: ElementId,
    name: SharedString,
    status: WallStatus,
    caption: Option<SharedString>,
    icon: Option<Icon>,
    value: Option<SharedString>,
    unit: Option<SharedString>,
    detail: Option<SharedString>,
    detail_lines: usize,
    series: Vec<f64>,
    series_label: Option<SharedString>,
    flag: Option<SharedString>,
    updated: Option<Option<i64>>,
    now: Option<i64>,
    selected: Option<bool>,
    press: Option<Click>,
    link: bool,
}

impl StatusTile {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, status: WallStatus) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            status,
            caption: None,
            icon: None,
            value: None,
            unit: None,
            detail: None,
            detail_lines: 1,
            series: Vec::new(),
            series_label: None,
            flag: None,
            updated: None,
            now: None,
            selected: None,
            press: None,
            link: false,
        }
    }

    /// A muted line above the name, such as the kind of the source.
    pub fn caption(mut self, words: impl Into<SharedString>) -> Self {
        self.caption = Some(words.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The one figure of the tile, such as the latency of the source.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// A text below the figure, such as why the source is degraded.
    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }

    /// The maximum number of lines for the detail. A longer detail is cut.
    pub fn detail_lines(mut self, lines: usize) -> Self {
        self.detail_lines = lines.max(1);
        self
    }

    /// Readings over time, with the oldest first, as a faint line at the bottom of the tile. A value that is not a
    /// number is a gap, and the line continues across it.
    pub fn series(mut self, readings: impl IntoIterator<Item = f64>) -> Self {
        self.series = readings.into_iter().collect();
        self
    }

    /// What the readings are, for a screen reader. Without it, a screen reader ignores the line.
    pub fn series_label(mut self, label: impl Into<SharedString>) -> Self {
        self.series_label = Some(label.into());
        self
    }

    /// A small chip at the end of the head, such as "Simulated".
    pub fn flag(mut self, flag: impl Into<SharedString>) -> Self {
        self.flag = Some(flag.into());
        self
    }

    /// The time of the last data from the source, in milliseconds since the epoch, or `None` if there was never any.
    pub fn updated_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.updated = Some(at.into());
        self
    }

    /// The current time for the freshness of the source. The default is the time of the clock.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Makes the full tile a button.
    pub fn on_select(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Makes the full tile a link.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.press = Some(follows(href.into()));
        self.link = true;
        self
    }
}

/// Where each reading stands in `at`: evenly along it, the lowest and the highest 1 inside.
fn series_points(series: &[f64], at: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    let known = || series.iter().copied().filter(|value| value.is_finite());
    let low = known().fold(f64::INFINITY, f64::min);
    let high = known().fold(f64::NEG_INFINITY, f64::max);
    let last = series.len().saturating_sub(1).max(1) as f32;
    let place = |nth: usize, value: f64| {
        let share = if high > low {
            ((value - low) / (high - low)) as f32
        } else {
            0.5
        };
        let y = at.bottom() - px(1.0) - (at.size.height - px(2.0)) * share;
        point(at.left() + at.size.width * (nth as f32 / last), y)
    };
    let points: Vec<_> = series
        .iter()
        .enumerate()
        .filter(|(_, value)| value.is_finite())
        .map(|(nth, value)| place(nth, *value))
        .collect();
    match points[..] {
        // one reading is a level line
        [only] => vec![point(at.left(), only.y), point(at.right(), only.y)],
        _ => points,
    }
}

fn draw_series(series: Vec<f64>, tone: Hsla, radius: Pixels, t: &Tokens) -> Div {
    let drawn = canvas(
        |_, _, _| {},
        move |at, _, window, _| {
            let points = series_points(&series, at);
            let (mut area, mut line) = (PathBuilder::fill(), PathBuilder::stroke(px(1.5)));
            area.move_to(points[0]);
            line.move_to(points[0]);
            for place in &points[1..] {
                area.line_to(*place);
                line.line_to(*place);
            }
            // round at the foot, as the tile is
            area.line_to(point(at.right(), at.bottom() - radius));
            area.curve_to(point(at.right() - radius, at.bottom()), at.bottom_right());
            area.line_to(point(at.left() + radius, at.bottom()));
            area.curve_to(point(at.left(), at.bottom() - radius), at.bottom_left());
            area.close();
            if let (Ok(area), Ok(line)) = (area.build(), line.build()) {
                window.paint_path(area, tone.opacity(0.12));
                window.paint_path(line, tone.opacity(0.7));
            }
        },
    );
    div()
        .flex_none()
        .mx(t.px(-12.0))
        .mb(t.px(-12.0))
        .h(t.px(32.0))
        .child(drawn.size_full())
}

impl RenderOnce for StatusTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = self.status.key();
        let known = self.status != WallStatus::Unknown;
        let down = self.status == WallStatus::Down;
        let chosen = self.selected == Some(true);
        let paint = |state: &str, piece: &str| t.paint(&format!("status-wall.base.{state}.{piece}"));
        let look = paint(if chosen { "selected" } else { state }, "tile");
        let marks = paint(state, "status");
        let tone = marks.mark.unwrap_or_else(|| t.color("faint"));
        let radius = t.radius("surface");
        let word = word(cx, &format!("statusWall.{state}"));
        let name = SharedString::from(format!("{} {word}", self.name));

        let head = col()
            .min_w_0()
            .gap(t.px(2.0))
            .when(self.caption.is_some() || self.flag.is_some(), |head| {
                let caption = div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Xs)
                    .paint(paint("rest", "caption"))
                    .children(self.caption);
                let flag = self.flag.map(|flag| {
                    let chip = Chip::new((self.id.clone(), "flag"), flag).tone(ChipTone::Outline);
                    div().flex_none().child(chip)
                });
                head.child(row().min_w_0().gap(t.px(8.0)).child(caption).children(flag))
            })
            .child(
                row()
                    .min_w_0()
                    .gap(t.px(6.0))
                    .text_role(&t, TextRole::Label)
                    .children(self.icon.map(|icon| icon.size(t.px(16.0))))
                    .child(div().min_w_0().truncate().child(self.name)),
            );
        let mark = if known {
            dot(t.px(10.0), tone)
        } else {
            div()
                .flex_none()
                .size(t.px(10.0))
                .rounded_full()
                .border_1()
                .border_color(tone)
        };
        let mark = if down {
            live((self.id.clone(), "dot"), mark).into_any_element()
        } else {
            mark.into_any_element()
        };
        let status = row()
            .min_w_0()
            .gap(t.px(6.0))
            .text_role(&t, TextRole::Label)
            .when_some(marks.ink, |el, ink| el.text_color(ink))
            .child(mark)
            .child(div().min_w_0().truncate().child(word));
        let figure = (self.value.is_some() || self.unit.is_some()).then(|| {
            let drop = t.role(TextRole::Statistic).baseline() - t.role(TextRole::Sm).baseline();
            let lone = self.value.is_none();
            row()
                .min_w_0()
                .items_start()
                .gap(t.px(6.0))
                .children(self.value.map(|value| {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_role(&t, TextRole::Statistic)
                        .tabular()
                        .child(value)
                }))
                .children(self.unit.map(|unit| {
                    div()
                        .flex_none()
                        .when(!lone, |el| el.mt(drop))
                        .text_role(&t, TextRole::Sm)
                        .paint(paint("rest", "unit"))
                        .child(unit)
                }))
        });
        let detail = self.detail.map(|words| {
            div()
                .min_w_0()
                .text_role(&t, TextRole::Help)
                .paint(paint("rest", "detail"))
                .line_clamp(self.detail_lines)
                .text_ellipsis()
                .child(words)
        });
        let fresh = self.updated.is_some();
        let foot = self.updated.map(|at| {
            let fresh = Freshness::new((self.id.clone(), "fresh"), at).now(self.now);
            row().mt_auto().min_w_0().justify_end().child(fresh)
        });
        let series = self.series.iter().any(|value| value.is_finite()).then(|| {
            let drawn = draw_series(self.series, tone, radius - px(1.0), &t).when(!fresh, |el| el.mt_auto());
            match self.series_label {
                Some(label) => drawn
                    .id("series")
                    .role(Role::Image)
                    .aria_label(label)
                    .into_any_element(),
                None => drawn.into_any_element(),
            }
        });
        let glow = t.try_paint(&format!("status-wall.base.{state}.glow"));
        let glow = glow.and_then(|glow| glow.ground).map(|wash| {
            let fades = linear_gradient(
                180.0,
                linear_color_stop(wash, 0.0),
                linear_color_stop(wash.opacity(0.0), 1.0),
            );
            let glow = div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(t.px(64.0))
                .rounded_t(radius - px(1.0))
                .bg(fades);
            if down {
                live((self.id.clone(), "glow"), glow).into_any_element()
            } else {
                glow.into_any_element()
            }
        });
        let rule = look.rule.or(paint(state, "tile").rule).map(|rule| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(radius.max(px(4.0)))
                .rounded_t(radius - px(1.0))
                .border_t_2()
                .border_color(rule)
        });
        let tile = col()
            .relative()
            .flex_1()
            .min_w_0()
            .gap(t.px(8.0))
            .p(t.px(12.0))
            .border_1()
            .rounded(radius)
            .when(!known && !chosen, |el| el.border_dashed())
            .paint(look)
            .children(glow)
            .children(rule)
            .child(head)
            .child(status)
            .children(figure)
            .children(detail)
            .children(foot)
            .children(series)
            .when_some(look.ring, |el, (color, width)| el.child(halo(color, width, radius)));
        let Some(click) = self.press else {
            let named = name.clone();
            return tile
                .id(self.id)
                .role(Role::Article)
                .aria_label(name)
                .child(probe(named));
        };
        let own = focus(self.id.clone(), window, cx);
        let wash = paint("hover", "tile").ground;
        let role = if self.link { Role::Link } else { Role::Button };
        press(tile, self.id, role, name, &own, click)
            .when_some(self.selected, |el, on| el.aria_toggled(on.into()))
            .when_some(wash, |el, wash| el.hover(|el| el.bg(wash)))
            .when_some(paint("focus", "tile").outline.filter(|_| own.visible), |el, outline| {
                el.child(ring(outline, radius, px(1.0)))
            })
    }
}

/// How many of `count` tiles stand in a row of `width`, none narrower than `least`.
fn wall_columns(width: Pixels, least: f32, most: Option<usize>, fill: bool, count: usize) -> usize {
    let fit = ((f32::from(width) + GAP) / (least + GAP)).floor() as usize;
    let fit = fit.min(most.unwrap_or(usize::MAX));
    if fill { fit.min(count) } else { fit }.max(1)
}

#[derive(IntoElement)]
pub struct StatusWall {
    id: ElementId,
    label: SharedString,
    tiles: Vec<StatusTile>,
    size: ControlSize,
    fill: bool,
    columns: Option<usize>,
}

impl StatusWall {
    /// `label` tells what the wall shows.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tiles: impl IntoIterator<Item = StatusTile>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tiles: tiles.into_iter().collect(),
            size: ControlSize::default(),
            fill: false,
            columns: None,
        }
    }

    /// The minimum width of the tiles: 160, 224 or 288.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// A few tiles in a wide container share the full row. Without it, there would be empty places at the end of the
    /// row.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// The maximum number of tiles in a row.
    pub fn columns(mut self, most: usize) -> Self {
        self.columns = Some(most.max(1));
        self
    }
}

impl RenderOnce for StatusWall {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let least = match self.size {
            ControlSize::Xs | ControlSize::Sm => 160.0,
            ControlSize::Md => 224.0,
            ControlSize::Lg => 288.0,
        };
        let count = self.tiles.len();
        let columns = width.map_or(1, |width| {
            wall_columns(width / t.zoom, least, self.columns, self.fill, count)
        });
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .relative()
            .w_full()
            .min_w_0()
            .grid()
            .grid_cols(columns as u16)
            .gap(t.px(GAP))
            .children(self.tiles.into_iter().map(|tile| div().flex().min_w_0().child(tile)))
            .child(ruler)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{bounds, size};

    use super::*;

    #[test]
    fn tiles_fill_a_row_as_they_fit() {
        assert_eq!(wall_columns(px(695.0), 224.0, None, false, 2), 2);
        assert_eq!(wall_columns(px(696.0), 224.0, None, false, 2), 3);
        assert_eq!(wall_columns(px(696.0), 224.0, None, true, 2), 2, "they share the row");
        assert_eq!(wall_columns(px(1200.0), 160.0, Some(4), false, 9), 4);
        assert_eq!(wall_columns(px(100.0), 160.0, None, false, 9), 1);
    }

    #[test]
    fn readings_stand_inside_their_strip() {
        let at = bounds(point(px(0.0), px(0.0)), size(px(100.0), px(32.0)));
        let points = series_points(&[1.0, 3.0, 2.0], at);
        assert_eq!(points[0], point(px(0.0), px(31.0)));
        assert_eq!(points[1], point(px(50.0), px(1.0)));
        assert_eq!(points[2], point(px(100.0), px(16.0)));
        let gaps = series_points(&[1.0, f64::NAN, 3.0], at);
        assert_eq!(gaps, [point(px(0.0), px(31.0)), point(px(100.0), px(1.0))]);
        assert!(series_points(&[f64::NAN], at).is_empty());
        let level = series_points(&[7.0], at);
        assert_eq!(level, [point(px(0.0), px(16.0)), point(px(100.0), px(16.0))]);
    }
}

//! Stat (sokkel-design `parts/stat`): one number and what it counts, plain or on a tile of its own.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Hsla, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::follows;
use super::{Fitted, fitted};
use crate::{
    PaintExt, TextExt, TextRole, Tokens, Weight, col, dot, focus, focus_outline, icons, probe, ring, row, tokens,
    widgets::button::Click,
};

/// The direction of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeWay {
    Up,
    Down,
    Flat,
}

/// The direction of a change that is written as text. It is down for a text with a minus.
pub fn change_way(change: &str) -> ChangeWay {
    if change.trim_start().starts_with(['-', '\u{2212}']) {
        ChangeWay::Down
    } else {
        ChangeWay::Up
    }
}

#[derive(IntoElement)]
pub struct Stat {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    drawn: Option<AnyElement>,
    unit: Option<SharedString>,
    change: Option<SharedString>,
    way: Option<ChangeWay>,
    good: Option<bool>,
    note: Option<SharedString>,
    trend: Option<AnyElement>,
    dot: Option<Hsla>,
    tile: bool,
    large: bool,
    emphasis: bool,
    compact: bool,
    press: Option<Click>,
    link: bool,
}

impl Stat {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            drawn: None,
            unit: None,
            change: None,
            way: None,
            good: None,
            note: None,
            trend: None,
            dot: None,
            tile: false,
            large: false,
            emphasis: false,
            compact: false,
            press: None,
            link: false,
        }
    }

    /// Shows `value` in place of the number, such as the chip of a state. The words still name it for a screen reader.
    pub fn value_element(mut self, value: impl IntoElement) -> Self {
        self.drawn = Some(value.into_any_element());
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The change as text: `+12%`, `-0.4 s`.
    pub fn change(mut self, change: impl Into<SharedString>) -> Self {
        self.change = Some(change.into());
        self
    }

    /// The direction of the change, if its sign does not show it.
    pub fn way(mut self, way: ChangeWay) -> Self {
        self.way = Some(way);
        self
    }

    /// Whether the change is an improvement, which sets its color.
    pub fn good(mut self, good: bool) -> Self {
        self.good = Some(good);
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// A small chart below the number.
    pub fn trend(mut self, trend: impl IntoElement) -> Self {
        self.trend = Some(trend.into_any_element());
        self
    }

    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    /// Puts the number on a card of its own.
    pub fn tile(mut self) -> Self {
        self.tile = true;
        self
    }

    /// The one primary figure, larger than the figures beside it.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Gives the tile an edge in the color of its dot, for a count that needs an action.
    pub fn emphasis(mut self) -> Self {
        self.emphasis = true;
        self
    }

    /// Shows the number one size smaller with nothing below it, for a row with little space. The note and the trend are
    /// left out.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn on_select(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// The address that the tile opens.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.press = Some(follows(href.into()));
        self.link = true;
        self
    }

    /// The number at the largest step its room holds; only the smallest breaks, at its spaces.
    fn figure(&self, t: &Tokens, window: &Window) -> Fitted {
        const SMALLER: [TextRole; 5] = [
            TextRole::Page,
            TextRole::Base,
            TextRole::Sm,
            TextRole::Xs,
            TextRole::TwoXs,
        ];
        let first: &[TextRole] = match (self.large, self.tile) {
            (true, _) => &[TextRole::StatisticHero, TextRole::Statistic],
            (_, true) => &[TextRole::Statistic],
            _ => &[],
        };
        let steps: Vec<(TextRole, Pixels, Pixels)> = first
            .iter()
            .chain(&SMALLER[usize::from(self.compact)..])
            .map(|role| {
                let mut spec = t.role(*role);
                spec.weight = t.weight(Weight::Semibold);
                let width = spec.width(&self.value, t, window);
                (*role, width, px(spec.line_height))
            })
            .collect();
        let natural = steps[0].1;
        let last = steps.len() - 1;
        let fits = Rc::new(move |room: Pixels| {
            let at = steps.iter().position(|(_, width, _)| *width <= room + px(0.5));
            let (role, width, line) = steps[at.unwrap_or(last)];
            let lines = if at.is_some() {
                1.0
            } else {
                (width / room.max(px(1.0))).ceil()
            };
            (role, line * lines, at.is_some())
        });
        let (tall, value) = (fits.clone(), self.value.clone());
        fitted(
            move |room, _| tall(room).1,
            move |size, window, cx| {
                let (role, _, whole) = fits(size.width);
                let t = tokens(window, cx);
                div()
                    .text_role(&t, role)
                    .weight(&t, Weight::Semibold)
                    .tabular()
                    .when(whole, |el| el.whitespace_nowrap())
                    .child(value)
            },
        )
        .natural(natural)
    }
}

impl RenderOnce for Stat {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let piece = |state: &str, piece: &str| t.paint(&format!("stat.base.{state}.{piece}"));
        let tile = self.tile;
        if self.compact {
            (self.note, self.trend) = (None, None);
        }
        let paint = t.paint("stat.tile.rest.container");
        let hover = t.paint("stat.tile.hover.container");
        let edge = self.dot.filter(|_| self.emphasis).map(|dot| dot.opacity(0.55));
        let radius = t.radius("surface");
        let plain = if self.compact { TextRole::Base } else { TextRole::Page };
        let figure = match self.drawn.take() {
            Some(drawn) => row()
                .h(px(t.role(if tile { TextRole::Statistic } else { plain }).line_height))
                .child(drawn)
                .into_any_element(),
            None => self.figure(&t, window).into_any_element(),
        };
        let name = SharedString::from(format!("{} {}", self.label, self.value));
        let change = self.change.take().map(|change| {
            let state = match self.good {
                None => "rest",
                Some(true) => "good",
                Some(false) => "bad",
            };
            let icon = match self.way.unwrap_or_else(|| change_way(&change)) {
                ChangeWay::Up => icons::ARROW_UP_RIGHT,
                ChangeWay::Down => icons::ARROW_DOWN_RIGHT,
                ChangeWay::Flat => icons::ARROW_RIGHT,
            };
            row()
                .flex_none()
                .gap(t.px(2.0))
                .text_role(&t, TextRole::Xs)
                .weight(&t, Weight::Medium)
                .tabular()
                .paint(piece(state, "change"))
                .child(icon.size(t.px(14.0)))
                .child(change)
        });
        let unit = self.unit.take().map(|unit| {
            div()
                .flex_none()
                .text_role(&t, TextRole::Sm)
                .paint(piece("rest", "unit"))
                .child(unit)
        });
        let first = match (self.large, tile) {
            (true, _) => TextRole::StatisticHero,
            (_, true) => TextRole::Statistic,
            _ => plain,
        };
        // the small words stand on the number's baseline
        let below = |role: TextRole| t.role(first).baseline() - t.role(role).baseline();
        let label = row()
            .min_w_0()
            .gap(t.px(8.0))
            .text_role(&t, if tile { TextRole::Label } else { TextRole::Xs })
            .when(!tile, |el| el.paint(piece("rest", "label")))
            .children(self.dot.map(|color| dot(t.px(if tile { 10.0 } else { 6.0 }), color)))
            .child(div().min_w_0().truncate().child(self.label.clone()));
        let (unit_down, change_down) = (below(TextRole::Sm), below(TextRole::Xs));
        let numbers = row()
            .items_start()
            .min_w_0()
            .flex_wrap()
            .gap_x(t.px(8.0))
            .when(tile, |el| el.mt(t.px(4.0)))
            .child(figure)
            .children(unit.map(|unit| unit.mt(unit_down)))
            .children(change.map(|change| change.mt(change_down)));
        let note = self.note.take().map(|note| {
            div()
                .text_role(&t, if tile { TextRole::Help } else { TextRole::Xs })
                .paint(piece("rest", "note"))
                .child(note)
        });

        let body = col()
            .id(self.id)
            .relative()
            .min_w_0()
            .gap(t.px(if self.compact { 2.0 } else { 4.0 }))
            .when(tile, |el| {
                // side by side they share the line evenly
                el.w_full()
                    .p(t.px(16.0))
                    .border_1()
                    .rounded(radius)
                    .paint(paint)
                    .when_some(edge, |el, edge| el.border_color(edge))
            })
            .child(label)
            .child(numbers)
            .children(note)
            .children(self.trend.take().map(|trend| div().mt(t.px(4.0)).child(trend)));
        let Some(press) = self.press else {
            return body;
        };
        body.role(if self.link { Role::Link } else { Role::Button })
            .aria_label(name.clone())
            .track_focus(&own.handle.clone().tab_stop(true))
            .cursor_pointer()
            .when(tile, |el| {
                el.hover(|el| {
                    let el = el.paint(hover);
                    match edge {
                        Some(edge) => el.border_color(edge),
                        None => el,
                    }
                })
            })
            .on_click(move |event, window, cx| press(event, window, cx))
            .when(own.visible, |el| {
                el.child(ring(focus_outline(&t), radius, px(if tile { 1.0 } else { 0.0 })))
            })
            .child(probe(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minus_turns_the_arrow_down() {
        assert_eq!(change_way("+12%"), ChangeWay::Up);
        assert_eq!(change_way("3 more"), ChangeWay::Up);
        assert_eq!(change_way("-0.4 s"), ChangeWay::Down);
        assert_eq!(change_way("\u{2212}2"), ChangeWay::Down);
    }
}

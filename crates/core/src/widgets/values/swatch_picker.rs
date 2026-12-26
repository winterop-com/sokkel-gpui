//! Swatch picker (sokkel-design `parts/swatch-picker`): a choice from a few pictures, with a tile for each.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Length, Role, SharedString, Window, div, prelude::*, px, relative};

use super::entry::Change;
use super::radio::Radios;
use crate::widgets::field::explain;
use crate::{ControlSize, Paint, PaintExt, TextExt, TextRole, Weight, probe, ring, tokens};

/// One picture to choose.
pub struct SwatchOption {
    value: SharedString,
    label: SharedString,
    picture: AnyElement,
}

impl SwatchOption {
    /// `picture` fills a box a quarter wider than it is high: a `gpui::img`, or any other element. The picture must
    /// have round corners of its own, with `radius-mini`, because gpui does not cut content at a round corner.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>, picture: impl IntoElement) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            picture: picture.into_any_element(),
        }
    }
}

#[derive(IntoElement)]
pub struct SwatchPicker {
    id: ElementId,
    label: SharedString,
    options: Vec<SwatchOption>,
    value: Option<SharedString>,
    size: ControlSize,
    columns: Option<usize>,
    disabled: bool,
    reason: Option<SharedString>,
    change: Option<Change<SharedString>>,
}

impl SwatchPicker {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = SwatchOption>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into_iter().collect(),
            value: None,
            size: ControlSize::Md,
            columns: None,
            disabled: false,
            reason: None,
            change: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    /// The minimum width of a tile: 64 at `Sm`, 88 at `Md`, 128 at `Lg`.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// The number of tiles in a row, at any width. Without it, a row has as many tiles as fit.
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = Some(columns.max(1));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot change the choice now, in a tooltip. Tab still reaches the picker.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for SwatchPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (least, role) = match self.size {
            ControlSize::Xs | ControlSize::Sm => (px(64.0), TextRole::TwoXs),
            ControlSize::Md => (px(88.0), TextRole::Xs),
            ControlSize::Lg => (px(128.0), TextRole::Xs),
        };
        let shut = self.disabled || self.reason.is_some();
        let count = self.options.len();
        let chosen = self
            .options
            .iter()
            .position(|option| Some(&option.value) == self.value.as_ref());
        let radios = Radios::new(&self.id, count, chosen, window, cx);
        let values: Vec<_> = self.options.iter().map(|option| option.value.clone()).collect();
        let change = self.change.filter(|_| !shut);
        let keys = {
            let change = change.clone();
            radios.keys(move |at, window, cx| {
                if let Some(change) = change.as_ref().filter(|_| chosen != Some(at)) {
                    change(&values[at], window, cx);
                }
            })
        };
        let paint = |state: &str, piece: &str| t.paint(&format!("swatch-picker.base.{state}.{piece}"));
        // each brings half the gap, so the empty ones that keep the last row's tiles as wide as the
        // others' take no room of their own
        let half = px(3.0);
        let basis: Length = match self.columns {
            // a little less than its share, as each brings its gap, and too much for one more
            Some(columns) => relative(1.0 / (columns as f32 + 0.5)).into(),
            None => least.into(),
        };
        let cell = || div().flex_grow_1().flex_shrink_0().flex_basis(basis).min_w_0().mx(half);
        let tiles = self.options.into_iter().enumerate().map(|(at, option)| {
            let on = chosen == Some(at);
            let state = if on { "chosen" } else { "rest" };
            let hover = Paint {
                ink: None,
                ..paint("hover", "tile")
            };
            let press = change.clone();
            let rim = paint(state, "image").ring_outline();
            let focus = paint("focus", "tile").ring_outline();
            cell()
                .my(half)
                .id((self.id.clone(), option.value.clone()))
                .role(Role::RadioButton)
                .aria_label(option.label.clone())
                .aria_toggled(on.into())
                .aria_position_in_set(at + 1)
                .aria_size_of_set(count)
                .relative()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(t.radius("md"))
                .text_role(&t, role)
                .paint(paint(state, "tile"))
                .when(on, |tile| tile.weight(&t, Weight::Medium))
                .map(|tile| match press {
                    Some(press) => {
                        let value = option.value.clone();
                        tile.cursor_pointer().hover(|tile| tile.paint(hover)).when(!on, |tile| {
                            tile.on_click(move |_, window, cx| press(&value, window, cx))
                        })
                    }
                    None if shut => tile.cursor_not_allowed(),
                    None => tile,
                })
                .when(!shut, |tile| tile.track_focus(&radios.handle(at)))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .aspect_ratio(4.0 / 3.0)
                        .child(div().size_full().overflow_hidden().child(option.picture))
                        .children(rim.map(|rim| ring(rim, t.radius("mini"), px(0.0)))),
                )
                .child(div().truncate().child(option.label.clone()))
                .children(
                    focus
                        .filter(|_| radios.visible(at))
                        .map(|rim| ring(rim, t.radius("md"), px(0.0))),
                )
                .child(probe(option.label))
        });
        let tiles = tiles.collect::<Vec<_>>();
        let (id, label) = (self.id.clone(), self.label.clone());
        let group = div().w_full().min_w_0().child(
            div()
                .id(self.id)
                .role(Role::RadioGroup)
                .aria_label(self.label)
                .flex()
                .flex_wrap()
                .m(-half)
                .when(shut, |g| g.opacity(t.number("disabled-opacity")))
                .when(!shut, |g| g.on_key_down(keys))
                .children(tiles)
                .children((1..self.columns.unwrap_or(count)).map(|_| cell().h_0())),
        );
        explain((&id, &label), self.reason, group, window, cx)
    }
}

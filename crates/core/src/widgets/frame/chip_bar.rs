//! Chip bar (sokkel-ui `ChipBar`): a row of chips with one chosen, such as topics above a feed.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Hsla, Pixels, Role, ScrollHandle, SharedString, Window, div, point, prelude::*, px};

use crate::parts::own_width;
use crate::widgets::values::Change;
use crate::{Button, ButtonVariant, ControlSize, IconButton, icons, row, scroll_state, tokens, word};

/// The row of chips. If the chips do not fit, the row scrolls sideways without a scrollbar. The cut edges fade, and an
/// arrow at each edge scrolls most of the row's width in that direction. The chosen chip stays in view.
#[derive(IntoElement)]
pub struct ChipBar {
    id: ElementId,
    label: SharedString,
    chips: Vec<(SharedString, SharedString)>,
    value: SharedString,
    change: Option<Change<SharedString>>,
}

impl ChipBar {
    /// Each item of `chips` is a value and its words.
    pub fn new<V: Into<SharedString>, W: Into<SharedString>>(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        chips: impl IntoIterator<Item = (V, W)>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            chips: chips.into_iter().map(|(v, w)| (v.into(), w.into())).collect(),
            value: value.into(),
            change: None,
        }
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The ground over a cut edge, which the chips run out under: solid at the edge `angle` runs from.
fn fade(ground: Hsla, angle: f32) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(48.0))
        .bg(gpui::linear_gradient(
            angle,
            gpui::linear_color_stop(ground, 0.0),
            gpui::linear_color_stop(ground.opacity(0.0), 1.0),
        ))
}

/// Scrolls most of the row's room on, or back.
fn turn(area: &ScrollHandle, on: bool) {
    let page: Pixels = area.bounds().size.width * 0.8;
    let to = area.offset().x + if on { -page } else { page };
    area.set_offset(point(to.clamp(-area.max_offset().x, px(0.0)), px(0.0)));
}

impl RenderOnce for ChipBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let area = scroll_state(self.id.clone(), window, cx);
        // what there is to scroll is known once the row has been laid out, and drawn a second time
        let (_, ruler) = own_width(self.id.clone(), window, cx);
        let chosen = self.chips.iter().position(|(value, _)| *value == self.value);
        let shown = window.use_keyed_state((self.id.clone(), "shown"), cx, |_, _| None);
        if *shown.read(cx) != chosen {
            shown.update(cx, |shown, _| *shown = chosen);
            if let Some(chosen) = chosen {
                area.scroll_to_item(chosen);
            }
        }
        let back = area.offset().x < px(-1.0);
        let on = area.offset().x > px(1.0) - area.max_offset().x;
        let ground = t.color("background");
        let arrow = |id: &'static str, icon, on: bool, area: &ScrollHandle| {
            let area = area.clone();
            let words = word(cx, if on { "chipBar.forward" } else { "chipBar.back" });
            let button = IconButton::new(id, icon, words)
                .size(ControlSize::Sm)
                .on_click(move |_, window, _| {
                    turn(&area, on);
                    window.refresh();
                });
            div().absolute().occlude().bg(ground).child(button)
        };
        let change = self.change;
        let chips = self.chips.into_iter().enumerate().map(|(at, (value, words))| {
            let on = Some(at) == chosen;
            let button = Button::new(("chip", at), words)
                .size(ControlSize::Sm)
                .variant(if on {
                    ButtonVariant::Default
                } else {
                    ButtonVariant::Secondary
                })
                .pressed(on);
            match change.clone() {
                Some(change) => button.on_click(move |_, window, cx| change(&value, window, cx)),
                None => button,
            }
        });
        let arrows = !t.phone;
        row()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .relative()
            .w_full()
            .min_w_0()
            .child(
                row()
                    .id("chips")
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.0))
                    .py(px(2.0))
                    .overflow_x_scroll()
                    .track_scroll(&area)
                    .children(chips),
            )
            .child(ruler)
            .when(back, |bar| {
                bar.child(fade(ground, 90.0).left_0()).when(arrows, |bar| {
                    bar.child(arrow("back", icons::CHEVRON_LEFT, false, &area).left_0())
                })
            })
            .when(on, |bar| {
                bar.child(fade(ground, 270.0).right_0()).when(arrows, |bar| {
                    bar.child(arrow("on", icons::CHEVRON_RIGHT, true, &area).right_0())
                })
            })
    }
}

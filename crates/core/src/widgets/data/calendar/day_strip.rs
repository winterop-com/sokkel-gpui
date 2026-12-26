//! A row of days (after sokkel-ui's `DayStrip`). The user chooses a day in it, above the list of one day on a phone.

use std::rc::Rc;

use gpui::{App, ElementId, Role, Window, prelude::*, px};

use super::week_grid::number;
use crate::widgets::data::press;
use crate::{Day, TextExt, TextRole, Weight, col, focus, focus_outline, phrase, ring, row, tokens};

type Choose = Rc<dyn Fn(&Day, &mut Window, &mut App)>;

/// The row of days, with the letter of each day above its number. The chosen day is filled, and today has the primary
/// color.
#[derive(IntoElement)]
pub struct DayStrip {
    id: ElementId,
    days: Vec<Day>,
    value: Option<Day>,
    today: Option<Day>,
    change: Option<Choose>,
}

impl DayStrip {
    pub fn new(id: impl Into<ElementId>, days: impl IntoIterator<Item = Day>) -> Self {
        Self {
            id: id.into(),
            days: days.into_iter().collect(),
            value: None,
            today: None,
            change: None,
        }
    }

    /// The chosen day.
    pub fn value(mut self, day: impl Into<Option<Day>>) -> Self {
        self.value = day.into();
        self
    }

    pub fn today(mut self, day: impl Into<Option<Day>>) -> Self {
        self.today = day.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for DayStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut days = Vec::new();
        for day in self.days {
            let (chosen, today) = (self.value == Some(day), self.today == Some(day));
            let id = ElementId::from((self.id.clone(), day.to_string()));
            let own = focus(id.clone(), window, cx);
            let change = self.change.clone();
            let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(change) = &change {
                    change(&day, window, cx);
                }
            });
            let ink = t.color(if today { "primary-ink" } else { "muted-foreground" });
            let face = col()
                .relative()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(4.0))
                .py(px(4.0))
                .rounded(t.radius("control"))
                .child(gpui::div().text_role(&t, TextRole::Xs).text_color(ink).child(phrase(
                    cx,
                    "dayStrip.weekday",
                    &[("date", day.into())],
                )))
                .child(
                    number(day, chosen, px(32.0), &t, cx)
                        .text_role(&t, TextRole::Sm)
                        .when(chosen || today, |el| el.weight(&t, Weight::Medium))
                        .when(today && !chosen, |el| el.text_color(ink)),
                );
            let name = phrase(cx, "dayStrip.day", &[("date", day.into())]);
            days.push(
                press(face, id, Role::Button, name, &own, click)
                    .aria_toggled(chosen.into())
                    .when(own.visible, |el| {
                        el.child(ring(focus_outline(&t), t.radius("control"), px(0.0)))
                    }),
            );
        }
        row().id(self.id).w_full().items_stretch().gap(px(4.0)).children(days)
    }
}

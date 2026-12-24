//! The pages: a day, a week or a month as a grid, and the days ahead as a list.

pub mod agenda;
pub mod grid;

use gpui::prelude::*;
use sokkel_gpui::{Button, ControlSize, Day, IconButton, Tokens, Toolbar, ToolbarItem, ToolbarTitle, icons, row};

use crate::app::{Calendar, Hand};
use crate::prefs::View;

/// What stands over a page: the way through its days, each step called a `noun`, and its title.
fn tools(view: View, noun: &str, steps: [Day; 2], title: String, hand: &Hand, t: &Tokens) -> Toolbar {
    let today = Button::new("today", "Today")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(move |app: &mut Calendar, _, cx| {
            let today = app.today(cx);
            app.show(view, today);
        }));
    let step = |id: &'static str, icon, way: &str, day: Day| {
        IconButton::new(id, icon, format!("{way} {noun}")).on_click(hand.press(move |app, _, _| app.show(view, day)))
    };
    let new = hand.act(|app, window, cx| app.ask_new(None, window, cx));
    let new = ToolbarItem::new("new", "New event", new).icon(icons::PLUS);
    Toolbar::new("tools", [])
        .pane()
        .child(today)
        .child(
            row()
                .flex_none()
                .child(step("previous", icons::CHEVRON_LEFT, "Previous", steps[0]))
                .child(step("next", icons::CHEVRON_RIGHT, "Next", steps[1])),
        )
        .child(ToolbarTitle::new(title).level(1))
        .primary(if t.phone { new.face("New") } else { new })
}

//! The first places of the rail as the tab bar of a phone. The shell draws it from the rail itself.

use gpui::{AnyElement, App, Role, SharedString, Window, prelude::*, px};

use super::{
    Rail, RailEntry,
    rows::{Look, Rows},
};
use crate::{PaintExt, TextRole, row, tokens, word};

/// The places a tab bar holds: the top entries with an icon that lead somewhere or press.
fn first_places(rail: &Rail, count: usize) -> Vec<(&SharedString, &RailEntry)> {
    rail.groups
        .iter()
        .flat_map(|group| group.entries.iter().map(|entry| (&group.id, entry)))
        .filter(|(_, entry)| entry.icon.is_some() && entry.go.is_some())
        .take(count)
        .collect()
}

pub(in crate::widgets::frame) fn place_tabs(
    rail: &Rail,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let places = first_places(rail, count);
    if places.is_empty() {
        return None;
    }
    let t = tokens(window, cx);
    let rows = Rows::new(rail, rail.state(window, cx), &t, window, cx);
    let tabs = places
        .iter()
        .map(|(group, entry)| {
            let rows = rows.under(group);
            let look = match (entry.presses(), entry.active, entry.shown()) {
                (true, true, _) => Look::Pressed,
                (false, _, true) => Look::Active,
                _ => Look::Rest,
            };
            rows.tile(entry, look, false, (48.0, 28.0), (2.0, 10.0), TextRole::Xs, window, cx)
                .flex_1()
                .h_full()
                .justify_center()
                .on_click(rows.go(entry, None))
        })
        .collect::<Vec<_>>();
    let frame = t.paint("rail.base.rest.frame");
    Some(
        row()
            .id("place-tabs")
            .role(Role::Navigation)
            .aria_label(word(cx, "shell.places"))
            .flex_none()
            .h(t.length("spacing-shell-tabs") + px(1.0))
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .border_t_1()
            .paint(frame)
            .children(tabs)
            .into_any_element(),
    )
}

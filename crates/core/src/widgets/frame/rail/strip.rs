//! The rail as a strip. Each place is its icon above a short label, or only its icon.

use gpui::{AnyElement, App, Div, ElementId, Pixels, Role, Stateful, Window, div, prelude::*, px, transparent_black};

use super::{
    Rail, RailEntry, RailFoot, edge_under_buttons,
    rows::{Look, Rows},
};
use crate::{
    PaintExt, TextExt, TextRole, Weight, col, focus_outline, ring, row, scroll_state, tokens, tour_target,
    widgets::frame::{drags_window, pressable, scroll_fade},
};

/// A narrow column's scrolling, with no bar to take its width; its ends fade while more waits
/// beyond them.
pub(super) fn fading(id: impl Into<ElementId>, children: Vec<AnyElement>, window: &mut Window, cx: &mut App) -> Div {
    let id = id.into();
    let t = tokens(window, cx);
    let handle = scroll_state(id.clone(), window, cx);
    let (at, most) = (-handle.offset().y, handle.max_offset().y);
    let ground = t.color("sidebar");
    col()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            col()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&handle)
                .pb(px(12.0))
                .children(children),
        )
        .when(at > px(0.0), |l| {
            l.child(scroll_fade(&handle, at, 180.0, ground).top_0())
        })
        .when(most - at > px(0.5), |l| {
            l.child(scroll_fade(&handle, most - at, 0.0, ground).bottom_0())
        })
}

impl Rail {
    pub(super) fn draw_strip(mut self, rows: Rows, width: Pixels, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let t = tokens(window, cx);
        let labels = self.strip == Some(true);
        let radius = t.length("radius-md");
        let tile = self.mark.take().map(|mark| {
            let face = row()
                .flex_none()
                .justify_center()
                .size(px(if labels { 36.0 } else { 32.0 }))
                .rounded(radius)
                .text_role(&t, TextRole::Action)
                .paint(t.paint("rail.base.rest.mark"))
                .child(mark);
            match self.home.clone() {
                Some(home) => {
                    let (link, focus) = pressable("home", self.name.clone(), window, cx);
                    link.role(Role::Link)
                        .rounded(radius)
                        .child(face)
                        .on_click(move |event, window, cx| home(event, window, cx))
                        .when(focus.visible, |l| l.child(ring(focus_outline(&t), radius, px(0.0))))
                        .into_any_element()
                }
                None => face.into_any_element(),
            }
        });
        let head = row().flex_none().justify_center().h(t.length("spacing-shell-top"));
        let head = if self.lights {
            drags_window(head, window, cx)
        } else {
            head
        };
        let head = match (tile, self.lights) {
            (Some(tile), false) => Some(head.child(tile)),
            (Some(tile), true) => Some(
                col()
                    .flex_none()
                    .child(head)
                    .child(row().justify_center().py(px(4.0)).child(tile)),
            ),
            (None, true) => Some(head),
            (None, false) => None,
        };
        let line = px(t.role(TextRole::Xs).line_height);
        let groups: Vec<AnyElement> = std::mem::take(&mut self.groups)
            .into_iter()
            .enumerate()
            .map(|(i, group)| {
                if labels {
                    let rows = rows.under(&group.id);
                    let entries = group
                        .entries
                        .iter()
                        .map(|entry| rows.strip_entry(entry, window, cx))
                        .collect::<Vec<_>>();
                    col()
                        .id(("group", i))
                        .role(Role::Navigation)
                        .aria_label(group.title.unwrap_or_else(|| self.name.clone()))
                        .flex_none()
                        .px(px(4.0))
                        .gap(px(12.0))
                        .when(i == 0, |g| g.pt(px(8.0)))
                        .when(i > 0, |g| {
                            g.pt(px(12.0)).child(
                                div()
                                    .mx_auto()
                                    .w(px(32.0))
                                    .h(px(1.0))
                                    .paint(rows.paint("rest", "groupRule")),
                            )
                        })
                        .children(entries)
                        .into_any_element()
                } else {
                    let ruled = i > 0 && group.title.is_none();
                    col()
                        .flex_none()
                        .when(ruled, |g| g.child(rows.rule(line).px(px(16.0))))
                        .child(rows.group(i, group, &self.name, true, window, cx))
                        .into_any_element()
                }
            })
            .collect();
        let foot = self.foot.take().map(|foot| {
            let foot = foot(RailFoot::Strip { labels }, window, cx);
            col()
                .flex_none()
                .items_center()
                .gap(px(if labels { 12.0 } else { 4.0 }))
                .pt(px(8.0))
                .pb(px(12.0))
                .child(foot)
        });
        col()
            .id(self.id)
            .role(Role::Complementary)
            .aria_label(self.name)
            .flex_none()
            .h_full()
            .w(width)
            .relative()
            .border_r_1()
            .paint(t.paint("rail.base.rest.frame"))
            .when(self.lights, |r| {
                r.border_color(transparent_black()).child(edge_under_buttons(&t))
            })
            .text_role(&t, TextRole::Body)
            .children(head)
            .child(fading("places", groups, window, cx))
            .children(foot)
    }
}

impl Rows {
    fn strip_entry(&self, entry: &RailEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        if entry.entries.is_empty() {
            return self
                .strip_face(entry, self.look(entry), false, window, cx)
                .children(self.follow(entry, false, cx))
                .on_click(self.go(entry, None))
                .into_any_element();
        }
        let (rows, parent) = (self.clone(), entry.clone());
        let look = self.parent_look(entry);
        self.opens(entry, 8.0, window, cx, move |menu, window, cx| {
            let open = menu.is_open(cx);
            rows.strip_face(&parent, look, open, window, cx)
                .children(rows.follow(&parent, true, cx))
                .aria_expanded(open)
                .on_click(menu.toggles())
                .into_any_element()
        })
    }

    fn strip_face(
        &self,
        entry: &RailEntry,
        look: Look,
        open: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = tokens(window, cx);
        self.tile(entry, look, open, (36.0, 36.0), (2.0, 2.0), TextRole::TwoXs, window, cx)
            .rounded(t.length("radius-md"))
    }

    /// An icon on a tile over its label, as a strip and a phone's tab bar draw a place.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tile(
        &self,
        entry: &RailEntry,
        look: Look,
        open: bool,
        (wide, tall): (f32, f32),
        corner: (f32, f32),
        role: TextRole,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = tokens(window, cx);
        let radius = t.length("radius-md");
        let (face, focus) = pressable(self.key(entry), entry.label.clone(), window, cx);
        let hover = self.paint("hover", "stripTile");
        let tile = self.paint(if open { "open" } else { look.key() }, "stripTile");
        let group = "strip-entry";
        face.group(group)
            .flex()
            .flex_col()
            .items_center()
            .min_w_0()
            .gap(px(2.0))
            .text_role(&t, role)
            .paint(self.paint(look.key(), "stripEntry"))
            .when(look == Look::Rest, |f| {
                f.hover(|f| f.paint(self.paint("hover", "stripEntry")))
            })
            .when(look != Look::Rest, |f| f.weight(&t, Weight::Medium))
            .when(entry.presses(), |f| f.aria_toggled(entry.active.into()))
            .when(!entry.presses(), |f| f.role(Role::Link).aria_selected(entry.shown()))
            .child(
                row()
                    .relative()
                    .flex_none()
                    .justify_center()
                    .w(px(wide))
                    .h(px(tall))
                    .rounded(radius)
                    .paint(tile)
                    .when(look != Look::Active, |b| b.group_hover(group, |b| b.paint(hover)))
                    .children(self.mark(entry, None, true, 20.0))
                    .children(self.corner(entry, corner, cx)),
            )
            .child(div().max_w_full().px(px(2.0)).truncate().child(entry.label.clone()))
            .children(entry.tour.clone().map(tour_target))
            .when(focus.visible, |f| {
                f.child(ring(focus_outline(&t), radius, px(0.0)))
                    .child(self.reveal(self.key(entry)))
            })
    }
}

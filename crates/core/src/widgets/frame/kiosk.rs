//! Kiosk (sokkel-design `patterns/kiosk`): the frame of a view for a wall screen, where nobody uses a keyboard.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Pixels, Role, ScrollHandle, SharedString, Size, Window, div, point,
    prelude::*, px,
};

use super::shell::Home;
use super::shortcuts::focus_nowhere;
use super::{Shortcut, drags_window, listen};
use crate::parts::own_width;
use crate::widgets::surface::shift;
use crate::{Stat, TextExt, TextRole, Weight, col, keep_awake, probe, row, scroll_area, scroll_state, tokens, zoomed};

/// From this width of its own the aside stands beside the stage.
const WIDE: f32 = 768.0;
const STAGE_LEAST: f32 = 288.0;
const FIGURE_LEAST: f32 = 144.0;
const FIGURE_GAP: f32 = 12.0;
/// A page's step: a line of the last page stays in sight.
const PAGE: f32 = 7.0 / 8.0;

/// The size of the text in a [`Kiosk`], and of every height and space with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KioskScale {
    /// The same as the page around it.
    #[default]
    Page,
    /// A size that comes from the window, for a wall that people read from a distance. It is a quarter larger at 1920
    /// by 1080 and two and a half times as large at 3840 by 2160. It is never smaller than the page.
    Room,
}

/// The width of a [`Kiosk`]'s aside beside the stage: 256, 320 or 384.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KioskAsideWidth {
    Sm,
    #[default]
    Md,
    Lg,
}

/// The frame of a wall. It has these parts:
///
/// - a head with a large clock
/// - a row of counters
/// - the stage, which fills the remaining space
/// - an aside beside the stage
/// - a strip along the bottom that always stays visible
///
/// The frame fills the height of its container. Its children are on the stage and fill it.
#[derive(IntoElement)]
pub struct Kiosk {
    id: ElementId,
    title: SharedString,
    mark: Option<AnyElement>,
    clock: Option<SharedString>,
    actions: Vec<AnyElement>,
    figures: Vec<Stat>,
    figures_row: Option<AnyElement>,
    stage: Vec<AnyElement>,
    aside: Option<AnyElement>,
    aside_width: KioskAsideWidth,
    foot: Option<AnyElement>,
    scale: KioskScale,
    label: Option<SharedString>,
    awake: bool,
}

impl Kiosk {
    /// `title` tells what the wall shows.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            mark: None,
            clock: None,
            actions: Vec::new(),
            figures: Vec::new(),
            figures_row: None,
            stage: Vec::new(),
            aside: None,
            aside_width: KioskAsideWidth::default(),
            foot: None,
            scale: KioskScale::default(),
            label: None,
            awake: false,
        }
    }

    /// The mark of the app, before the title.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// The time in the app's own words, large, at the end of the head.
    pub fn clock(mut self, time: impl Into<SharedString>) -> Self {
        self.clock = Some(time.into());
        self
    }

    /// A muted button before the clock, such as the one that leaves the wall.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Counters in a row below the head, each on a tile.
    pub fn figures(mut self, figures: impl IntoIterator<Item = Stat>) -> Self {
        self.figures = figures.into_iter().collect();
        self
    }

    /// Other content in place of the counters, such as a status wall beside two counters. It is as wide as the frame,
    /// and the app sets its layout. If there are also counters, they are above it.
    pub fn figures_row(mut self, row: impl IntoElement) -> Self {
        self.figures_row = Some(row.into_any_element());
        self
    }

    /// Content beside the stage in a wide container, with a scroll of its own. In a narrow container, it is below the
    /// stage.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    pub fn aside_width(mut self, width: KioskAsideWidth) -> Self {
        self.aside_width = width;
        self
    }

    /// A strip along the bottom, such as an `AlertTicker`.
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    pub fn scale(mut self, scale: KioskScale) -> Self {
        self.scale = scale;
        self
    }

    /// The name of the region for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keeps the screen on while the wall is visible, if the system permits it. [`keep_awake`] describes the limits,
    /// and does the same for a view without a kiosk.
    pub fn awake(mut self) -> Self {
        self.awake = true;
        self
    }
}

impl ParentElement for Kiosk {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.stage.extend(children);
    }
}

impl RenderOnce for Kiosk {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let awake = (self.id.clone(), "awake");
        keep_awake(awake, self.title.clone(), self.awake, window, cx);
        match self.scale {
            KioskScale::Page => Framed(self).into_any_element(),
            KioskScale::Room => zoomed(room_scale(window.viewport_size()), Framed(self)).into_any_element(),
        }
    }
}

/// The smaller of the width's and the height's share, never under the page's own size.
fn room_scale(room: Size<Pixels>) -> f32 {
    (room.width / px(1536.0)).min(room.height / px(864.0)).max(1.0)
}

/// How many of `count` counters stand in a row of `room`, by the page's own size.
fn figure_columns(room: f32, count: usize) -> usize {
    let fit = ((room + FIGURE_GAP) / (FIGURE_LEAST + FIGURE_GAP)) as usize;
    fit.min(count).max(1)
}

/// What scrolls, and the focus of what stands in it.
type Area = (FocusHandle, ScrollHandle);

/// The keys that scroll, where what has the focus does not take them: the aside while the focus is
/// in it, or else the frame, or else the aside while the frame fits its room.
fn page_keys(frame: Area, aside: Option<Area>) -> Vec<Shortcut> {
    let turn = Rc::new(move |key: &str, window: &mut Window, cx: &mut App| {
        if !focus_nowhere(window, cx) && !frame.0.contains_focused(window, cx) {
            return;
        }
        let inside = aside.iter().filter(|aside| aside.0.contains_focused(window, cx));
        let mut areas = inside.chain([&frame]).chain(&aside).map(|area| &area.1);
        let Some(area) = areas.find(|area| area.max_offset().y > px(0.5)) else {
            return;
        };
        let (page, all) = (area.bounds().size.height * PAGE, area.max_offset().y);
        let by = match key {
            "pageup" => page,
            "pagedown" => -page,
            "home" => all,
            _ => -all,
        };
        shift(area, point(px(0.0), by));
        window.refresh();
    });
    ["pageup", "pagedown", "home", "end"]
        .map(|key| {
            let turn = turn.clone();
            Shortcut::new(key, move |window, cx| turn(key, window, cx)).repeats()
        })
        .into()
}

/// The kiosk at the size its scale gives it.
#[derive(IntoElement)]
struct Framed(Kiosk);

impl RenderOnce for Framed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kiosk = self.0;
        let t = tokens(window, cx);
        let id = kiosk.id;
        let (own, ruler) = own_width(id.clone(), window, cx);
        let own = own.unwrap_or(window.viewport_size().width);
        let wide = own >= t.px(WIDE);
        let gap = t.px(if wide { 16.0 } else { 12.0 });

        let home = window.use_keyed_state((id.clone(), "home"), cx, Home::new);
        let home = home.read(cx).at.clone();
        let beside = window.use_keyed_state((id.clone(), "aside-focus"), cx, |_, cx| cx.focus_handle());
        let beside = beside.read(cx).clone();
        let (frame_id, aside_id) = (
            ElementId::from((id.clone(), "frame")),
            ElementId::from((id.clone(), "aside")),
        );
        let frame = (home.clone(), scroll_state(frame_id.clone(), window, cx));
        let scrolls = kiosk.aside.is_some() && wide;
        let aside = scrolls.then(|| (beside.clone(), scroll_state(aside_id.clone(), window, cx)));
        listen((id.clone(), "pages"), page_keys(frame, aside), window, cx);

        let lights = crate::desktop::buttons_over(window, cx);
        let head = if lights {
            drags_window(row(), window, cx).pl(t.length("spacing-traffic-lights") - gap)
        } else {
            row()
        };
        let head = head
            .flex_none()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_x(t.px(12.0))
            .gap_y(t.px(4.0))
            .children(kiosk.mark.map(|mark| row().flex_none().child(mark)))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(kiosk.title.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::PageTitle)
                    .child(kiosk.title),
            )
            .when(!kiosk.actions.is_empty(), |head| {
                let actions = row()
                    .flex_none()
                    .gap(t.px(4.0))
                    .text_color(t.color("muted-foreground"))
                    .when(lights, |actions| actions.occlude())
                    .children(kiosk.actions);
                head.child(actions)
            })
            .children(kiosk.clock.map(|time| {
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .map(|clock| match wide {
                        true => clock.text_role(&t, TextRole::Statistic),
                        false => clock.text_role(&t, TextRole::Page).weight(&t, Weight::Semibold),
                    })
                    .tabular()
                    .child(time)
            }));

        let room = f32::from(own - gap * 2.0) / t.zoom;
        let figures = (!kiosk.figures.is_empty()).then(|| {
            div()
                .flex_none()
                .w_full()
                .grid()
                .grid_cols(figure_columns(room, kiosk.figures.len()) as u16)
                .gap(t.px(FIGURE_GAP))
                .children(kiosk.figures.into_iter().map(Stat::tile))
        });
        let figures_row = kiosk
            .figures_row
            .map(|row| div().flex_none().w_full().min_w_0().child(row));

        // each child takes its share of the stage, whatever height it would have by itself
        let fills = |child: AnyElement| div().flex_1().min_h_0().grid().grid_cols(1).grid_rows(1).child(child);
        let stage = div()
            .relative()
            .min_w_0()
            .child(col().absolute().inset_0().children(kiosk.stage.into_iter().map(fills)));
        let least = t.px(STAGE_LEAST);
        let aside = kiosk.aside.map(|aside| {
            let width = match kiosk.aside_width {
                KioskAsideWidth::Sm => 256.0,
                KioskAsideWidth::Md => 320.0,
                KioskAsideWidth::Lg => 384.0,
            };
            // out of the row's measure, so a long aside does not make the stage taller
            let held = match wide {
                true => scroll_area(aside_id, window, cx, |area| area.child(aside))
                    .absolute()
                    .inset_0(),
                false => div().w_full().child(aside),
            };
            div()
                .id("beside")
                .role(Role::Complementary)
                .track_focus(&beside)
                .flex_none()
                .map(|place| match wide {
                    true => place.relative().w(t.px(width)),
                    false => place.w_full(),
                })
                .child(held)
        });
        let body = div().flex().w_full().flex_grow(1.0).gap(gap).map(|body| match wide {
            true => body
                .flex_basis(px(0.0))
                .min_h(least)
                .items_stretch()
                .child(stage.flex_1()),
            false => body
                .flex_col()
                .flex_shrink_0()
                .child(stage.w_full().flex_grow(1.0).flex_shrink_0().flex_basis(least)),
        });

        let foot = kiosk.foot;
        let column = col()
            .w_full()
            .flex_grow(1.0)
            .flex_shrink_0()
            .gap(gap)
            .p(gap)
            .when(foot.is_some(), |column| column.pb_0())
            .child(head)
            .children(figures)
            .children(figures_row)
            .child(body.children(aside));
        // the foot stands under what scrolls: the frame is never shorter than its room, so that is
        // where it would stand anyway
        div()
            .id(id)
            .when_some(kiosk.label, |frame, label| {
                frame.role(Role::Region).aria_label(label.clone()).child(probe(label))
            })
            .track_focus(&home)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(t.color("background"))
            .text_color(t.color("foreground"))
            .text_role(&t, TextRole::Body)
            .child(ruler)
            .child(
                scroll_area(frame_id, window, cx, |area| area.child(column))
                    .flex_1()
                    .w_full(),
            )
            .children(foot.map(|foot| div().flex_none().w_full().p(gap).child(foot)))
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn the_room_sizes_the_type() {
        let at = |width: f32, height: f32| room_scale(size(px(width), px(height)));
        assert_eq!(at(1920.0, 1080.0), 1.25);
        assert_eq!(at(3840.0, 2160.0), 2.5);
        assert_eq!(at(3840.0, 1080.0), 1.25, "the smaller share");
        assert_eq!(at(1280.0, 800.0), 1.0, "never smaller than the page");
    }

    #[test]
    fn as_many_counters_stand_in_a_row_as_fit() {
        assert_eq!(figure_columns(1248.0, 6), 6);
        assert_eq!(figure_columns(700.0, 6), 4);
        assert_eq!(figure_columns(366.0, 6), 2);
        assert_eq!(figure_columns(120.0, 6), 1);
    }
}

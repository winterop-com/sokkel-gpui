//! The parts for the frame around a page: the rail, bars, panels, notices and the command palette.

mod accordion;
mod app_bar;
mod banner;
mod callout;
mod chip_bar;
mod detail_pane;
mod detail_sheet;
mod document_tabs;
mod folding_rail;
mod form_bar;
mod group_label;
mod hotkey_field;
mod inspector;
mod key_caps;
mod kicker;
mod kiosk;
mod no_access;
mod notification_inbox;
mod page_header;
mod page_state;
mod pagination;
mod palette;
mod pane_header;
mod pane_tabs;
mod panel_handle;
mod problem;
mod prose;
mod rail;
mod refresh_control;
mod resize_edge;
mod save_bar;
mod search;
mod search_field;
mod search_results;
mod server_menu;
mod service_notice;
mod setting_row;
mod settings_dialog;
mod settings_page;
mod sheet;
mod shell;
mod shortcuts;
mod side_panel;
mod sidebar_button;
mod split_button;
mod split_pane;
mod status_line;
mod status_server;
mod sub_nav;
mod table_of_contents;
mod tabs;
mod toast;
mod toolbar;
mod top_bar;
mod tour;
mod windowed_pane;

pub use accordion::*;
pub use app_bar::*;
pub use banner::*;
pub use callout::*;
pub use chip_bar::*;
pub use detail_pane::*;
pub use detail_sheet::*;
pub use document_tabs::*;
pub use folding_rail::*;
pub use form_bar::*;
pub use group_label::*;
pub use hotkey_field::*;
pub use inspector::*;
pub use key_caps::*;
pub use kicker::*;
pub use kiosk::*;
pub use no_access::*;
pub use notification_inbox::*;
pub use page_header::*;
pub use page_state::*;
pub use pagination::*;
pub use palette::*;
pub use pane_header::*;
pub use pane_tabs::*;
pub use panel_handle::*;
pub use problem::*;
pub use prose::*;
use rail::place_tabs;
pub use rail::{CountTone, Rail, RailBody, RailEntry, RailFoot, RailGroup};
pub use refresh_control::*;
pub use resize_edge::*;
pub use save_bar::*;
pub use search::*;
pub use search_field::*;
pub use search_results::*;
pub use server_menu::*;
pub use service_notice::*;
pub use setting_row::*;
pub use settings_dialog::*;
pub use settings_page::*;
pub use sheet::*;
pub use shell::*;
pub use shortcuts::*;
pub use side_panel::*;
pub use split_button::*;
pub use split_pane::*;
pub use status_line::*;
pub use status_server::*;
pub use sub_nav::*;
pub use table_of_contents::*;
pub use tabs::*;
pub use toast::*;
pub use toolbar::*;
pub use top_bar::*;
pub use tour::*;
pub use windowed_pane::*;

use gpui::{App, Div, ElementId, Hsla, MouseButton, Pixels, ScrollHandle, Window, div, prelude::*, px};

pub(crate) use crate::parts::{keep_focus, own_width, pressable};
use crate::{PaintExt, TextExt, TextRole, Tokens, Weight, row};

/// The window's widths the frame changes at. sokkel-design has a token for the middle two.
#[derive(Clone, Copy)]
pub(crate) enum Breakpoint {
    Sm,
    Md,
    Lg,
    Xl,
}

impl Breakpoint {
    pub fn width(self, t: &Tokens) -> Pixels {
        match self {
            Self::Sm => px(640.0),
            Self::Md => t.length("breakpoint-md"),
            Self::Lg => t.length("breakpoint-lg"),
            Self::Xl => px(1280.0),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many times a bar started to move its window, and how many times it zoomed it.
    pub(crate) static DRAGGED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Starts the move of the window. The window of a test cannot move, so a test counts the moves.
fn move_window(window: &mut Window) {
    #[cfg(test)]
    {
        let _ = window;
        DRAGGED.set((DRAGGED.get().0 + 1, DRAGGED.get().1));
    }
    #[cfg(not(test))]
    window.start_window_move();
}

/// Lets the user drag a window without a title bar by `bar`, and zoom it with a double click. A
/// [`Panel`](crate::desktop::Panel) only moves. Each element in the bar that the user can press must `occlude()`. If a
/// window has two such bars, put each one in an element with an id of its own.
pub fn drags_window(bar: Div, window: &mut Window, cx: &mut App) -> Div {
    let taken = window.use_keyed_state("drags-window", cx, |_, _| false);
    let (moves, ends) = (taken.clone(), taken.clone());
    bar.on_mouse_down(MouseButton::Left, move |event, window, cx| {
        if event.click_count == 2 && !crate::desktop::is_panel(window, cx) {
            #[cfg(test)]
            DRAGGED.set((DRAGGED.get().0, DRAGGED.get().1 + 1));
            window.titlebar_double_click();
        }
        taken.update(cx, |taken, _| *taken = event.click_count == 1);
    })
    .on_mouse_move(move |event, window, cx| {
        if moves.update(cx, |taken, _| std::mem::take(taken)) && event.pressed_button == Some(MouseButton::Left) {
            move_window(window);
        }
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        ends.update(cx, |taken, _| *taken = false)
    })
}

/// A strip along the top edge of a page that fills a window and has no bar, such as a [`PageState`] while the app
/// starts. In a window without a title bar, it moves the window, and a double click zooms the window. In other windows,
/// the result is `None`.
///
/// Put the strip first in a `relative` page. Each element on top of it that the user can press must `occlude()`.
pub fn window_strip(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Option<Div> {
    if !crate::desktop::buttons_over(window, cx) {
        return None;
    }
    let tall = crate::tokens(window, cx).length("spacing-shell-top");
    let strip = div().absolute().top_0().left_0().right_0().h(tall);
    Some(window.with_id(id, |window| drags_window(strip, window, cx)))
}

/// What a scrolling column fades into at an end it has `left` to scroll toward: from `ground` at that
/// end to nothing, full once 96 are left.
pub(crate) fn scroll_fade(area: &ScrollHandle, left: Pixels, angle: f32, ground: Hsla) -> Div {
    let share = (f32::from(left) / 96.0).clamp(0.0, 1.0);
    div()
        .absolute()
        .left_0()
        .right_0()
        .h(area.bounds().size.height.min(px(333.0)) * 0.12)
        .bg(gpui::linear_gradient(
            angle,
            gpui::linear_color_stop(ground.opacity(share), 0.0),
            gpui::linear_color_stop(ground.opacity(0.0), 1.0),
        ))
}

/// A small count over an icon's corner, as `paint` says; past 99 it says so.
pub(crate) fn count_badge(count: usize, paint: crate::Paint, t: &Tokens) -> Div {
    let mut spec = t.role(TextRole::TwoXs);
    spec.line_height = 16.0;
    spec.weight = t.weight(Weight::Semibold);
    row()
        .flex_none()
        .justify_center()
        .h(px(16.0))
        .min_w(px(16.0))
        .px(px(4.0))
        .rounded(px(8.0))
        .text_spec(t, spec)
        .tabular()
        .paint(paint)
        .child(if count > 99 {
            "99+".to_owned()
        } else {
            count.to_string()
        })
}

#[cfg(test)]
mod tests {
    use gpui::{AnyElement, Context, Modifiers, Render, TestAppContext, VisualTestContext, point, size};

    use super::*;

    struct Page(fn(&mut Window, &mut App) -> AnyElement);

    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            (self.0)(window, cx)
        }
    }

    /// Presses in the top strip of a page in a window without a title bar, and moves. Gives how
    /// many times the window started to move.
    fn moves(cx: &mut TestAppContext, page: fn(&mut Window, &mut App) -> AnyElement) -> usize {
        cx.update(|cx| {
            if !cx.has_global::<crate::Theme>() {
                crate::init(cx);
            }
        });
        let window = cx.add_window(move |window, cx| {
            crate::desktop::hide_title_bar(window, cx);
            Page(page)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(size(px(900.0), px(600.0)));
        cx.run_until_parked();
        let before = DRAGGED.get().0;
        let to = point(px(456.0), px(22.0));
        cx.simulate_mouse_down(point(px(450.0), px(20.0)), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        DRAGGED.get().0 - before
    }

    #[gpui::test]
    fn the_bar_of_a_no_access_page_moves_the_window(cx: &mut TestAppContext) {
        let moved = moves(cx, |_, _| {
            NoAccess::new("no-access", "ada@tidevann.example").into_any_element()
        });
        assert_eq!(moved, 1);
    }

    #[gpui::test]
    fn a_page_state_moves_the_window_only_with_a_strip(cx: &mut TestAppContext) {
        let alone = moves(cx, |_, _| PageState::loading("state").unframed().into_any_element());
        assert_eq!(alone, 0);
        let with_a_strip = moves(cx, |window, cx| {
            div()
                .relative()
                .size_full()
                .children(window_strip("strip", window, cx))
                .child(PageState::loading("state").unframed())
                .into_any_element()
        });
        assert_eq!(with_a_strip, 1);
    }
}

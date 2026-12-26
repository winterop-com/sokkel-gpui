//! The surfaces that other parts use: for content that opens on top of the page, and for content that scrolls.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, FocusHandle, Pixels, Point, ScrollHandle, Stateful, Window, canvas, point, prelude::*,
    px,
};
use gpui_base::{ScrollbarMode, ScrollbarStyles};

use crate::within::{innermost, within};
use crate::{PaintExt, Tokens, col, tokens};

/// The surface of a menu, a list or a picker: the color `popover`, its edge and its shadow.
pub fn popup_surface(t: &Tokens) -> Div {
    col()
        .bg(t.color("popover"))
        .text_color(t.color("popover-foreground"))
        .border_1()
        .border_color(t.color("border-strong"))
        .corner(t, "surface")
        .elevation(t, "pop")
}

pub(crate) fn bar_styles(t: &Tokens) -> ScrollbarStyles {
    let thumb = t.color("scroll-thumb");
    ScrollbarStyles::default()
        .track(|track| track.width(t.length("scrollbar-width")))
        .thumb(|bar| {
            bar.bg(thumb)
                .width(px(6.0))
                .inset(px(2.0))
                .radius(px(3.0))
                .min_length(px(24.0))
        })
        .thumb_hover(|bar| bar.bg(thumb).width(px(6.0)).inset(px(2.0)).radius(px(3.0)))
        .thumb_active(|bar| bar.bg(thumb).width(px(6.0)).inset(px(2.0)).radius(px(3.0)))
}

/// The library's scrollbar for a handle. It covers the end of a `relative()` box.
pub fn scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle, t: &Tokens) -> impl IntoElement {
    let styles = bar_styles(t);
    gpui_base::Scrollbar::vertical(handle)
        .id(id)
        .mode(ScrollbarMode::Hover)
        .styles(move |_| styles)
}

/// The same scrollbar along the bottom.
pub fn scrollbar_across(id: impl Into<ElementId>, handle: &ScrollHandle, t: &Tokens) -> impl IntoElement {
    let styles = bar_styles(t);
    gpui_base::Scrollbar::horizontal(handle)
        .id(id)
        .mode(ScrollbarMode::Hover)
        .styles(move |_| styles)
}

/// The scroll position of the area with the name `id` here. It stays the same from frame to frame.
pub fn scroll_state(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> ScrollHandle {
    window
        .use_keyed_state(ElementId::from((id.into(), "scroll")), cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone()
}

/// A column with the library's scrollbar. It scrolls when it is higher than its space. Give the result its size
/// (`flex_1().min_h_0()`, `max_h(..)`). `fill` adds the children to the column.
pub fn scroll_area(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
    fill: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Div {
    let id = id.into();
    let t = tokens(window, cx);
    let handle = scroll_state(id.clone(), window, cx);
    let area = col()
        .id(id.clone())
        .min_h_0()
        .flex_1()
        .overflow_y_scroll()
        .track_scroll(&handle);
    col()
        .relative()
        .min_h_0()
        .child(within(handle.clone(), fill(area)))
        .child(scrollbar((id, "bar"), &handle, &t))
}

/// Scrolls the area around a box to show the box in its center, one time for each change of `wanted` to true. Make it a
/// child of the box, which must be `relative()`.
pub fn reveal<I: Into<ElementId>>(id: I, wanted: bool, window: &mut Window, cx: &mut App) -> impl IntoElement + use<I> {
    // where it stood along the area when it was last scrolled to, and that it stayed there
    let last = window.use_keyed_state((id.into(), "reveal"), cx, |_, _| (None::<Pixels>, false));
    if !wanted {
        last.update(cx, |last, _| *last = (None, false));
    }
    let waits = wanted && !last.read(cx).1;
    canvas(
        move |bounds, window, cx| {
            let Some(area) = innermost::<ScrollHandle>(cx).filter(|_| waits) else {
                return;
            };
            // what is above it may find its size a frame later, so it is looked at until it stays
            let along = bounds.top() - area.offset().y;
            let stays = last.read(cx).0 == Some(along);
            last.update(cx, |last, _| *last = (Some(along), stays));
            if !stays {
                let spare = (area.bounds().size.height - bounds.size.height).max(px(0.0));
                let by = area.bounds().top() + spare / 2.0 - bounds.top();
                shift(&area, point(px(0.0), by));
                window.defer(cx, |window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// The keys that scroll a page, on an area that has the focus itself: the arrows, the page keys,
/// Space, Home and End.
pub(crate) fn scroll_keys(area: Stateful<Div>, own: &FocusHandle, handle: &ScrollHandle) -> Stateful<Div> {
    let (own, handle) = (own.clone(), handle.clone());
    area.on_key_down(move |event, window, cx| {
        let keys = &event.keystroke;
        if !own.is_focused(window) || keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform {
            return;
        }
        let page = handle.bounds().size.height * 0.9;
        let by = match keys.key.as_str() {
            "down" => px(-40.0),
            "up" => px(40.0),
            "space" if keys.modifiers.shift => page,
            "pagedown" | "space" => -page,
            "pageup" => page,
            "end" => -handle.max_offset().y,
            "home" => handle.max_offset().y,
            _ => return,
        };
        cx.stop_propagation();
        if shift(&handle, point(px(0.0), by)).y != px(0.0) {
            window.refresh();
        }
    })
}

/// Scrolls the least that brings `part` into view, and says how far that moves it.
pub(crate) fn bring_into_view(handle: &ScrollHandle, part: Bounds<Pixels>) -> Point<Pixels> {
    let view = handle.bounds();
    let by = |start: Pixels, end: Pixels, from: Pixels, to: Pixels| match () {
        () if start < from => from - start,
        // one taller than the view shows its start
        () if end > to => (to - end).max(from - start),
        () => px(0.0),
    };
    shift(
        handle,
        point(
            by(part.left(), part.right(), view.left(), view.right()),
            by(part.top(), part.bottom(), view.top(), view.bottom()),
        ),
    )
}

/// Adds `by` as far as there is anything to scroll to, and says how far that was.
pub(crate) fn shift(handle: &ScrollHandle, by: Point<Pixels>) -> Point<Pixels> {
    let (was, most) = (handle.offset(), handle.max_offset());
    let to = point(
        (was.x + by.x).clamp(-most.x, px(0.0)),
        (was.y + by.y).clamp(-most.y, px(0.0)),
    );
    handle.set_offset(to);
    to - was
}

/// What is carried this near an edge scrolls the area that way.
const EDGE: Pixels = px(40.0);
/// How far that goes in a second.
const GLIDE: Pixels = px(480.0);

/// Scrolls an area on while something is carried near its edge, a little each frame.
#[derive(Default)]
pub(crate) struct Glide(Option<Instant>);

impl Glide {
    /// One frame of it over `areas`, with the pointer at `at`; true while it goes on, which asks for
    /// another.
    pub fn step<'a>(
        &mut self,
        areas: impl IntoIterator<Item = &'a ScrollHandle>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &App,
    ) -> bool {
        let now = cx.background_executor().now();
        let past = self
            .0
            .map_or(Duration::from_millis(16), |last| now.saturating_duration_since(last));
        let by = GLIDE * past.as_secs_f32().clamp(0.004, 0.05);
        let toward = |at: Pixels, start: Pixels, end: Pixels| match () {
            () if at < start + EDGE => by,
            () if at > end - EDGE => -by,
            () => px(0.0),
        };
        let mut moved = false;
        for area in areas {
            let view = area.bounds();
            let by = point(
                toward(at.x, view.left(), view.right()),
                toward(at.y, view.top(), view.bottom()),
            );
            moved |= view.contains(&at) && shift(area, by) != Point::default();
        }
        self.0 = moved.then_some(now);
        if moved {
            window.request_animation_frame();
        }
        moved
    }
}

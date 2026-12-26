//! Small elements that more than one of these parts uses.

use std::rc::Rc;

use gpui::{
    AnyElement, App, CursorStyle, Div, ElementId, Pixels, Role, SharedString, Stateful, Window, div, prelude::*, px,
    relative,
};

use super::press;
use crate::widgets::{button::Click, frame::own_width};
use crate::{
    Focus, Icon, Paint, PaintExt, TextRole, TextSpec, Tokens, Tooltip, focus, focus_outline, icons, one_line,
    open_link, probe, ring, row, tokens,
};

/// A small square button with an icon in a card's or a head's corner, painted as `look`'s menu.
pub(super) fn tool(
    id: impl Into<ElementId>,
    icon: Icon,
    name: SharedString,
    look: &str,
    open: bool,
    click: Click,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let t = tokens(window, cx);
    let own = focus(id.clone(), window, cx);
    let paint = |state: &str| t.paint(&format!("{look}.{state}.menu"));
    let (radius, hover) = (t.length("radius-md"), paint("hover"));
    let face = row()
        .relative()
        .flex_none()
        .size(px(28.0))
        .justify_center()
        .rounded(radius)
        .paint(if open { hover } else { paint("rest") })
        .hover(|el| el.paint(hover))
        .child(icon.size(px(16.0)));
    press(face, id, Role::Button, name, &own, click)
        .when_some(paint("focus").outline.filter(|_| own.visible), |el, outline| {
            el.child(ring(outline, radius, px(0.0)))
        })
}

/// The six dots a thing is picked up by. With `group` it shows only while that group is hovered,
/// or the focus is on it.
pub(super) fn grip(
    id: impl Into<ElementId>,
    name: SharedString,
    own: &Focus,
    group: Option<&'static str>,
    t: &Tokens,
) -> Stateful<Div> {
    let radius = t.length("radius-md");
    let (hover, ink) = (t.color("hover"), t.color("foreground"));
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .track_focus(&own.handle.clone().tab_stop(true))
        .relative()
        .flex_none()
        .size(t.density("control-xs"))
        .justify_center()
        .rounded(radius)
        .text_color(t.color("muted-foreground"))
        .hover(|el| el.bg(hover).text_color(ink))
        .cursor(CursorStyle::OpenHand)
        .when_some(group.filter(|_| !own.visible && !t.phone), |el, group| {
            el.opacity(0.0).group_hover(group, |el| el.opacity(1.0))
        })
        .child(icons::GRIP_VERTICAL.size(px(14.0)))
        .child(probe(name))
        .when(own.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// A bar 4 tall, filled as far as `share`, for a part with a progress of its own.
pub(super) fn progress_bar(
    id: impl Into<ElementId>,
    share: f32,
    height: Pixels,
    name: SharedString,
    said: SharedString,
    track: Paint,
    fill: Paint,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(name)
        .aria_value(said)
        .aria_numeric_value(f64::from(share) * 100.0)
        .aria_min_numeric_value(0.0)
        .aria_max_numeric_value(100.0)
        .child(bar(share, height, track, fill))
}

/// The bar itself, for a part that says the progress on another element.
pub(super) fn bar(share: f32, height: Pixels, track: Paint, fill: Paint) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(height)
        .rounded_full()
        .overflow_hidden()
        .paint(track)
        .child(div().h_full().w(relative(share)).rounded_full().paint(fill))
}

/// What a press on a whole card or tile does when it leads somewhere.
pub(super) fn follows(href: SharedString) -> Click {
    Rc::new(move |_, window, cx| open_link(&href, window, cx))
}

/// The face a text is drawn in, as measuring needs it.
pub(super) struct Lettering {
    family: SharedString,
    size: Pixels,
}

impl Lettering {
    pub fn sans(spec: TextSpec, t: &Tokens) -> Self {
        Self {
            family: t.sans(spec.weight),
            size: px(spec.size),
        }
    }

    pub fn code(role: TextRole, t: &Tokens) -> Self {
        let spec = t.role(role);
        Self {
            family: t.mono(spec.weight),
            size: px(spec.size * t.mono_scale(spec.size)),
        }
    }

    /// How wide `text` is on one line.
    pub fn width(&self, text: &SharedString, window: &Window) -> Pixels {
        let mut style = window.text_style();
        style.font_family = self.family.clone();
        let text = one_line(text);
        let run = style.to_run(text.len());
        let line = window.text_system().shape_line(text, self.size, &[run], None);
        line.width
    }

    /// Whether `text` takes more than `lines` where it wraps at `width`, or is cut there.
    fn cuts(&self, text: &SharedString, lines: usize, width: Pixels, window: &Window) -> bool {
        // half a pixel for what layout rounds
        let room = width + px(0.5);
        if lines == 1 {
            return self.width(text, window) > room;
        }
        let mut style = window.text_style();
        style.font_family = self.family.clone();
        let run = style.to_run(text.len());
        let shaped = window
            .text_system()
            .shape_text(text.clone(), self.size, &[run], Some(room), None);
        let rows = shaped.map(|rows| rows.iter().map(|row| row.wrap_boundaries().len() + 1).sum::<usize>());
        rows.is_ok_and(|rows| rows > lines)
    }
}

/// A text cut after `lines`, with the whole of it in a tooltip while it is cut.
pub(super) fn whole(
    id: impl Into<ElementId>,
    text: &SharedString,
    face: Lettering,
    lines: usize,
    el: Stateful<Div>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (width, ruler) = own_width((id.clone(), "room"), window, cx);
    let el = el.relative().child(ruler);
    if width.is_some_and(|width| face.cuts(text, lines, width, window)) {
        Tooltip::new(text.clone())
            .on((id, "whole"), false, el, window, cx)
            .into_any_element()
    } else {
        el.into_any_element()
    }
}

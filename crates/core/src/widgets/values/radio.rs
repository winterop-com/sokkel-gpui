//! The behavior that a choice list, a swatch picker and a rating share as groups of radio buttons. Tab stops one time,
//! at the chosen button or the first one. The arrows move and choose, and continue from the last button to the first.

use std::rc::Rc;

use gpui::{App, Div, ElementId, KeyDownEvent, Pixels, Window, div, prelude::*, px};

use crate::{Focus, PaintExt, Tokens, focus, ring};

pub(crate) struct Radios {
    focuses: Rc<Vec<Focus>>,
    stop: usize,
}

impl Radios {
    pub fn new(id: &ElementId, count: usize, chosen: Option<usize>, window: &mut Window, cx: &mut App) -> Self {
        let focuses = (0..count).map(|i| focus((id.clone(), format!("radio-{i}")), window, cx));
        Self {
            focuses: Rc::new(focuses.collect()),
            stop: chosen.filter(|at| *at < count).unwrap_or(0),
        }
    }

    pub fn visible(&self, at: usize) -> bool {
        self.focuses[at].visible
    }

    /// The button's handle, a tab stop when the group is entered at it.
    pub fn handle(&self, at: usize) -> gpui::FocusHandle {
        self.focuses[at].handle.clone().tab_stop(at == self.stop)
    }

    /// Hears the arrows on the group; `pick` is told the button moved to.
    pub fn keys(
        &self,
        pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        let focuses = self.focuses.clone();
        move |event, window, cx| {
            let count = focuses.len();
            let Some(at) = focuses.iter().position(|own| own.handle.is_focused(window)) else {
                return;
            };
            let next = match event.keystroke.key.as_str() {
                "down" | "right" => (at + 1) % count,
                "up" | "left" => (at + count - 1) % count,
                _ => return,
            };
            cx.stop_propagation();
            window.focus(&focuses[next].handle, cx);
            pick(next, window, cx);
        }
    }
}

/// The round button itself, 16 across.
pub(crate) fn radio_mark(chosen: bool, focused: bool, t: &Tokens) -> Div {
    let side: Pixels = px(16.0);
    let mut look = t.paint(if chosen {
        "choice-list.base.chosen.radio"
    } else {
        "choice-list.base.rest.radio"
    });
    if t.dark && !chosen {
        look.ground = Some(t.color_at("input", 0.3));
    }
    let outline = t.paint("choice-list.base.focus.radio").outline;
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .square(side)
        .border_1()
        .rounded_full()
        .paint(look)
        .when_some(look.ink.filter(|_| chosen), |r, ink| r.child(crate::dot(px(8.0), ink)))
        .when_some(outline.filter(|_| focused), |r, outline| {
            r.child(ring(outline, side / 2.0, px(1.0)))
        })
}

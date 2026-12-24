//! Putting a part's resolved paint and the tokens' shapes on an element.

use gpui::{Div, ElementId, FocusHandle, Pixels, SharedString, Styled, Window, div, prelude::*, px};

use crate::{Outline, Paint, Tokens};

pub trait PaintExt: Styled + Sized {
    /// The paint's ground, edge, ink and opacity. A field the paint leaves to the surroundings
    /// changes nothing; the edge shows where the element has a border width.
    fn paint(mut self, paint: Paint) -> Self {
        if let Some(ground) = paint.ground {
            self = self.bg(ground);
        }
        if let Some(edge) = paint.edge {
            self = self.border_color(edge);
        }
        if let Some(ink) = paint.ink {
            self = self.text_color(ink);
        }
        if let Some(opacity) = paint.opacity {
            self = self.opacity(opacity);
        }
        self
    }

    /// A corner by role, such as `control` or `surface`.
    fn corner(self, t: &Tokens, role: &str) -> Self {
        self.rounded(t.radius(role))
    }

    /// A box shadow by token, such as `pop`.
    fn elevation(self, t: &Tokens, key: &str) -> Self {
        self.shadow(t.elevation(key))
    }

    /// Exactly this square, in any row.
    fn square(self, side: Pixels) -> Self {
        self.flex_none().size(side)
    }
}

impl<E: Styled> PaintExt for E {}

/// A row, its children centered on it.
pub fn row() -> Div {
    div().flex().flex_row().items_center()
}

/// A column.
pub fn col() -> Div {
    div().flex().flex_col()
}

/// A part's keyboard focus: its handle, and whether to draw its ring, which only the keyboard
/// brings.
#[derive(Clone)]
pub struct Focus {
    pub handle: FocusHandle,
    pub visible: bool,
}

impl Focus {
    /// The focus of a handle the part was given.
    pub fn of(handle: FocusHandle, window: &Window) -> Self {
        let visible = handle.is_focused(window) && window.last_input_was_keyboard();
        Self { handle, visible }
    }
}

/// The focus of the part named `id` here, kept from frame to frame.
pub fn focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut gpui::App) -> Focus {
    let key = ElementId::from((id.into(), "focus"));
    let handle = window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    Focus::of(handle, window)
}

/// The focus ring of a part whose corner is `radius` and whose border is `border` wide: an absolute
/// child, so the part must be `relative()` and must not clip its children.
pub fn ring(outline: Outline, radius: Pixels, border: Pixels) -> Div {
    let out = outline.offset + outline.width;
    div()
        .absolute()
        .inset(-(out + border))
        .rounded((radius + out).max(px(0.0)))
        .border(outline.width)
        .border_color(outline.color)
}

/// The ring every part without a paint of its own wears: `ring`, at the tokens' width and offset.
pub fn focus_outline(t: &Tokens) -> Outline {
    Outline {
        color: t.color("ring"),
        width: t.length("focus-ring-width"),
        offset: t.length("focus-ring-offset"),
    }
}

/// Records where `name` is drawn, for a test to hover or press it by name; draws nothing.
/// The library's pressable parts do it themselves with their accessible name.
pub fn probe(name: impl Into<SharedString>) -> impl IntoElement {
    let name = name.into();
    gpui::canvas(
        move |bounds, _, cx| {
            if cx.has_global::<Probe>() {
                cx.global_mut::<Probe>().0.push((name, bounds));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Where the named parts of the last frames are, when a test has set it.
#[derive(Default)]
pub struct Probe(pub Vec<(SharedString, gpui::Bounds<Pixels>)>);

impl gpui::Global for Probe {}

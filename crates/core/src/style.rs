//! Puts the resolved paint of a part and the shapes of the tokens on an element.

use gpui::{Div, ElementId, FocusHandle, Pixels, SharedString, Styled, Window, div, prelude::*, px};

use crate::{Outline, Paint, Tokens};

pub trait PaintExt: Styled + Sized {
    /// Sets the background, border color, text color and opacity of the paint. A field without a
    /// value changes nothing. The border shows only when the element has a border width.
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

    /// Sets a corner by its role, such as `control` or `surface`.
    fn corner(self, t: &Tokens, role: &str) -> Self {
        self.rounded(t.radius(role))
    }

    /// Sets a box shadow by its token, such as `pop`.
    fn elevation(self, t: &Tokens, key: &str) -> Self {
        self.shadow(t.elevation(key))
    }

    /// Sets a square of exactly this size, in any row.
    fn square(self, side: Pixels) -> Self {
        self.flex_none().size(side)
    }
}

impl<E: Styled> PaintExt for E {}

/// A row whose children are centered on it.
pub fn row() -> Div {
    div().flex().flex_row().items_center()
}

/// A column.
pub fn col() -> Div {
    div().flex().flex_col()
}

/// The keyboard focus of a part: its handle, and whether to draw its ring. Only the keyboard shows
/// the ring.
#[derive(Clone)]
pub struct Focus {
    pub handle: FocusHandle,
    pub visible: bool,
}

impl Focus {
    /// The focus of a handle that the part received.
    pub fn of(handle: FocusHandle, window: &Window) -> Self {
        let visible = handle.is_focused(window) && window.last_input_was_keyboard();
        Self { handle, visible }
    }
}

/// The focus of the part with the name `id`. It stays from frame to frame.
pub fn focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut gpui::App) -> Focus {
    let key = ElementId::from((id.into(), "focus"));
    let handle = window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    Focus::of(handle, window)
}

/// The focus ring of a part. `radius` is the corner of the part, and `border` is the width of its
/// border. The ring is an absolute child, so the part must be `relative()` and must not clip its
/// children.
pub fn ring(outline: Outline, radius: Pixels, border: Pixels) -> Div {
    let out = outline.offset + outline.width;
    div()
        .absolute()
        .inset(-(out + border))
        .rounded((radius + out).max(px(0.0)))
        .border(outline.width)
        .border_color(outline.color)
}

/// The ring of every part without its own paint: `ring`, with the width and offset from the tokens.
pub fn focus_outline(t: &Tokens) -> Outline {
    Outline {
        color: t.color("ring"),
        width: t.length("focus-ring-width"),
        offset: t.length("focus-ring-offset"),
    }
}

/// Records the place of `name`, so that a test can hover or press it by name. It draws nothing. The
/// pressable parts of the library do this themselves with their accessible name.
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

/// The places of the named parts in the last frames, when a test has set this global.
#[derive(Default)]
pub struct Probe(pub Vec<(SharedString, gpui::Bounds<Pixels>)>);

impl gpui::Global for Probe {}

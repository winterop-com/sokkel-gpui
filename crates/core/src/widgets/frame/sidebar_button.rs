//! The button that shows and hides the sidebar, at the start of the window. A rail has it in its head, and the top bar
//! has it in a frame without a rail.

use gpui::{App, Pixels, SharedString, Window, prelude::*, px};

use super::{Shortcut, pressable, shortcut_label, shortcuts::listen_fallback};
use crate::{PaintExt, Tooltip, focus_outline, icons, overlay::Align, ring, tokens, widgets::dialog::Act};

/// The side of the button.
pub(super) const SIDEBAR: Pixels = px(32.0);

const KEYS: &str = "mod-b";

/// The button, with the same icon in both states. `name` is what a press does now. Mod+B presses it, unless the app
/// has a shortcut for these keys.
pub(super) fn sidebar_button(
    open: bool,
    name: SharedString,
    act: Act,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let press = act.clone();
    let keys = Shortcut::new(KEYS, move |window, cx| press(window, cx)).label(name.clone());
    let heard = !t.phone && listen_fallback("sidebar", keys, window, cx);
    let radius = t.length("radius-md");
    let (face, focus) = pressable("sidebar", name.clone(), window, cx);
    let face = face
        .aria_expanded(open)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .occlude()
        .size(SIDEBAR)
        .rounded(radius)
        .paint(t.paint("rail.base.rest.collapse"))
        .hover(|b| b.paint(t.paint("rail.base.hover.collapse")))
        .child(icons::PANEL_LEFT.size(px(16.0)))
        .when(focus.visible, |b| b.child(ring(focus_outline(&t), radius, px(0.0))))
        .on_click(move |_, window, cx| act(window, cx));
    Tooltip::new(name)
        .keys(heard.then(|| shortcut_label(KEYS, cx)))
        .side(crate::Side::Bottom)
        .align(Align::Start)
        .on("sidebar", focus.visible, face, window, cx)
}

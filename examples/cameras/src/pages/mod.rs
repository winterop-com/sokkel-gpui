//! The watch's pages, and the panel beside a camera.

pub mod alerts;
pub mod camera;
pub mod panel;
pub mod review;
pub mod sightings;
pub mod wall;
pub mod zones;

use gpui::{Div, SharedString, Window, div, prelude::*};
use sokkel_gpui::{TextExt as _, TextRole, tokens};

/// Words said quietly in a page or a panel.
fn quiet(words: impl Into<SharedString>, window: &Window, cx: &gpui::App) -> Div {
    let t = tokens(window, cx);
    div()
        .text_role(&t, TextRole::Body)
        .text_color(t.color("muted-foreground"))
        .child(words.into())
}

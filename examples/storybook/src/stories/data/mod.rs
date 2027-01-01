use gpui::{App, Div, IntoElement, Window, div, prelude::*};

use crate::{Story, shelf};

mod assets;
mod boards;
mod cards;
mod chips;
mod facts;
mod filters;
mod outputs;
mod readings;
mod schemas;
mod tables;
mod timelines;
mod trees;
mod walls;

pub fn stories() -> Vec<Story> {
    [
        assets::stories(),
        boards::stories(),
        cards::stories(),
        chips::stories(),
        facts::stories(),
        filters::stories(),
        outputs::stories(),
        readings::stories(),
        schemas::stories(),
        tables::stories(),
        timelines::stories(),
        trees::stories(),
        walls::stories(),
    ]
    .concat()
}

/// Parts that take the width they are given, under a caption at their start.
fn wide(caption: &str, part: impl IntoElement, window: &Window, cx: &App) -> Div {
    let part = div().flex_1().min_w_0().child(part);
    shelf(caption, window, cx).flex_nowrap().w_full().child(part)
}

/// The moment every story that tells time stands at: 2026-12-03 14:30 UTC.
pub(super) const NOW: i64 = 1_796_308_200_000;

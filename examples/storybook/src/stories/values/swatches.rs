use gpui::{AnyView, App, SharedString, Window, div, linear_color_stop, linear_gradient, prelude::*, px};
use sokkel_gpui::{ControlSize, SwatchOption, SwatchPicker, col, tokens};

use super::{hold, put};
use crate::{Story, page};

fn pictures(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, SharedString::from("Dawn"), |sky, window, cx| {
        let t = tokens(window, cx);
        let skies = || {
            [
                ("Dawn", "kind-pink", "kind-blue"),
                ("Noon", "kind-teal", "kind-blue"),
                ("Dusk over the harbor", "kind-violet", "kind-pink"),
                ("Night", "kind-violet", "kind-blue"),
                ("Fog", "kind-jade", "kind-teal"),
            ]
            .map(|(name, low, high)| {
                let (low, high) = (
                    linear_color_stop(t.color(low), 0.0),
                    linear_color_stop(t.color(high), 1.0),
                );
                SwatchOption::new(
                    name,
                    name,
                    div()
                        .size_full()
                        .rounded(t.radius("mini"))
                        .bg(linear_gradient(0.0, low, high)),
                )
            })
        };
        let picker = |id: &'static str| {
            SwatchPicker::new(id, "Sky", skies())
                .value(sky.clone())
                .on_change(put(cx, |held, sky| *held = sky))
        };
        page().child(
            col()
                .w_full()
                .gap(px(16.0))
                .child(picker("sm").size(ControlSize::Sm))
                .child(picker("md"))
                .child(picker("shut").size(ControlSize::Lg).disabled(true)),
        )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Swatch picker", "Pictures", (420.0, 800.0), pictures)
            .act("hover", |s| s.hover("Night"))
            .act("moved", |s| s.keys("tab right")),
    ]
}

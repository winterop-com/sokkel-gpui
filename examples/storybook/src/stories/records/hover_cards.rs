use gpui::{App, FontWeight, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{Align, Chip, HoverCard, TextExt, TextLink, TextLinkVariant, TextRole, col, icons, row, tokens};

use crate::{Story, still};

fn service(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let muted = t.color("muted-foreground");
    col()
        .gap(px(8.0))
        .child(
            row()
                .gap(px(8.0))
                .child(icons::SERVER.size(px(16.0)).ink(muted))
                .child(gpui::div().font_weight(FontWeight::MEDIUM).child("Orders API")),
        )
        .child(gpui::div().code_role(&t, TextRole::Xs).text_color(muted).child("api"))
        .child(gpui::div().text_color(muted).child("A service used by 3 jobs."))
        .child(
            row()
                .flex_wrap()
                .justify_between()
                .gap(px(8.0))
                .text_role(&t, TextRole::Xs)
                .text_color(muted)
                .child("Checked 2026-11-04 14:02")
                .child(Chip::status("state", "succeeded", cx).no_dot()),
        )
}

pub fn stories() -> Vec<Story> {
    fn sentence(open: bool, cx: &mut App) -> gpui::AnyView {
        still(cx, move |window, cx| {
            let t = tokens(window, cx);
            let link = TextLink::new("api", "api")
                .variant(TextLinkVariant::Inline)
                .code()
                .on_click(|_, _, _| {});
            row()
                .gap(px(4.0))
                .text_role(&t, TextRole::Sm)
                .child("nightly-export writes to")
                .child(
                    HoverCard::new("service")
                        .align(Align::Start)
                        .default_open(open)
                        .trigger(link)
                        .content(service),
                )
                .child("once a night.")
        })
    }
    vec![
        Story::new("Hover card", "Open", (480.0, 240.0), |_, cx| sentence(true, cx)),
        Story::new("Hover card", "In a sentence", (480.0, 240.0), |_, cx| {
            sentence(false, cx)
        })
        .light_only()
        .act("focus", |stage| stage.keys("tab")),
    ]
}

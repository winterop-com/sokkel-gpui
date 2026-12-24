use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Image, ImageFormat, Window, div, prelude::*, px};
use sokkel_gpui::{
    CallBar, CallBarMenu, CallDevices, CallStage, CallTile, KindColor, MenuItem, ReactionBar, TextExt, TextRole, col,
    icons, tokens,
};

use crate::{Story, still};

/// A frame of video: a window, a desk and someone at it.
const FRAME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480" viewBox="0 0 640 480">
<defs><linearGradient id="w" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#8fb4c9"/><stop offset="1" stop-color="#e7d9c2"/></linearGradient></defs>
<rect width="640" height="480" fill="#5a4c42"/><rect x="40" y="40" width="240" height="220" fill="url(#w)"/>
<circle cx="400" cy="210" r="78" fill="#d9a583"/><path d="M260 480c0-120 60-180 140-180s140 60 140 180z" fill="#31586b"/>
<rect y="430" width="640" height="50" fill="#33291f"/></svg>"##;

fn frame() -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, FRAME.as_bytes().to_vec()))
}

fn microphones() -> Vec<CallDevices> {
    vec![
        CallDevices::new(
            "Microphone",
            [("built-in", "Built-in microphone"), ("headset", "Headset")],
            |_, _, _| {},
        )
        .selected("headset"),
        CallDevices::new(
            "Speaker",
            [("built-in", "Built-in speakers"), ("headset", "Headset")],
            |_, _, _| {},
        )
        .selected("built-in"),
    ]
}

fn cameras() -> Vec<CallDevices> {
    vec![
        CallDevices::new(
            "Camera",
            [("built-in", "Built-in camera"), ("desk", "Desk camera")],
            |_, _, _| {},
        )
        .selected("built-in"),
    ]
}

fn more() -> Vec<MenuItem> {
    vec![
        MenuItem::check("Captions", true, |_, _, _| {}).icon(icons::CAPTIONS),
        MenuItem::action("Change layout", |_, _, _| {})
            .icon(icons::LAYOUT_GRID)
            .into(),
        MenuItem::action("Settings", |_, _, _| {}).icon(icons::SETTINGS).into(),
    ]
}

/// A bar whose buttons turn what they say.
fn bar(id: &'static str, start: [bool; 4], window: &mut Window, cx: &mut App) -> CallBar {
    let state = window.use_keyed_state(id, cx, |_, _| start);
    let [muted, off, sharing, raised] = *state.read(cx);
    let turn = |which: usize| {
        let state = state.clone();
        move |on: &bool, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| {
                state[which] = *on;
                cx.notify();
            })
        }
    };
    CallBar::new((id, 0usize))
        .microphone(muted, turn(0))
        .microphones(microphones())
        .camera(off, turn(1))
        .cameras(cameras())
        .share(sharing, turn(2))
        .on_react(|_, _, _| {})
        .hand(raised, turn(3))
        .more(more())
        .on_leave(|_, _, _| {})
        .shortcuts()
}

fn people() -> Vec<CallTile> {
    vec![
        CallTile::new("Ada").video(frame()).speaking(true),
        CallTile::new("Grace").color(KindColor::Violet).muted(true),
        CallTile::new("Linus").color(KindColor::Teal).hand_raised(true),
        CallTile::new("Margaret Holm of the harbor project")
            .muted(true)
            .hand_raised(true),
    ]
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Call tile", "Tiles", (760.0, 520.0), |_, cx| {
            still(cx, |_, _| {
                let colors = [
                    KindColor::Blue,
                    KindColor::Green,
                    KindColor::Jade,
                    KindColor::Pink,
                    KindColor::Teal,
                    KindColor::Violet,
                ];
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap(px(16.0))
                            .children(people().into_iter().take(1))
                            .child(CallTile::new("Grace Lind").muted(true).speaking(true)),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(3)
                            .gap(px(16.0))
                            .children(colors.map(|color| CallTile::new(color.key()).color(color).muted(true))),
                    )
            })
        })
        .light_only(),
        Story::new("Call bar", "Bar", (700.0, 360.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .w_full()
                    .gap(px(20.0))
                    .pt(px(190.0))
                    .child(bar("plain", [false; 4], window, cx))
                    .child(bar("docked", [true, true, true, true], window, cx).docked())
            })
        })
        .act("hover", |s| {
            s.hover("Mute");
            s.advance(Duration::from_millis(600));
        })
        .act("devices", |s| s.click("Microphone settings"))
        .act("reactions", |s| s.click("Reactions"))
        .act("more", |s| s.click("More options"))
        .act("keys", |s| s.keys("tab right right right")),
        Story::new("Call bar", "Rooms", (520.0, 580.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .gap(px(20.0))
                    .pt(px(270.0))
                    .child(
                        div()
                            .w(px(472.0))
                            .child(bar("mid", [false, true, true, false], window, cx)),
                    )
                    .child(div().w(px(340.0)).child(bar("narrow", [false; 4], window, cx)))
                    .child(div().w(px(170.0)).child(bar("least", [false; 4], window, cx)))
            })
        })
        .light_only()
        .act("submenu", |s| {
            s.press_at(gpui::point(px(230.0), px(384.0)), 1);
            s.hover("Microphone");
            s.click("Microphone");
        }),
        Story::new("Call stage", "Stage", (720.0, 560.0), |_, cx| {
            still(cx, |window, cx| {
                CallStage::new("stage", people()).bar(bar("bar", [true, false, false, false], window, cx))
            })
        })
        .act("reactions", |s| s.click("Reactions")),
        Story::new("Call stage", "Filled", (560.0, 420.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let names = [
                    "Ada",
                    "Grace",
                    "Linus",
                    "Margaret",
                    "Harbor desk",
                    "Juniper desk",
                    "Larkspur desk",
                ];
                div().w_full().h(px(372.0)).child(
                    CallStage::new("stage", names.map(CallTile::new))
                        .fill()
                        .overlay(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom(px(84.0))
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(4.0))
                                        .rounded(px(6.0))
                                        .bg(gpui::black())
                                        .text_role(&t, TextRole::Body)
                                        .text_color(gpui::white())
                                        .child("The export is back, so the sync can go."),
                                ),
                        )
                        .bar(
                            CallBar::new("bar")
                                .microphone(false, |_, _, _| {})
                                .on_react(|_, _, _| {})
                                .reactions(ReactionBar::new("own").reactions([("\u{1F44D}", "thumbs up")]))
                                .on_leave(|_, _, _| {}),
                        ),
                )
            })
        })
        .light_only()
        .act("end", |s| s.keys("tab end")),
        Story::new("Call bar", "Phone", (390.0, 470.0), |_, cx| {
            still(cx, |window, cx| {
                div()
                    .w_full()
                    .pt(px(364.0))
                    .child(bar("phone", [false; 4], window, cx).default_open_menu(CallBarMenu::More))
            })
        })
        .light_only()
        .phone(),
    ]
}

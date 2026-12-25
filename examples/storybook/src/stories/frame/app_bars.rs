//! The bar of a page without a shell, the scheme's switch in it, and the server said at a page's
//! foot.

use gpui::{App, Window, div, prelude::*, px};
use sokkel_gpui::{
    AppBar, Button, ControlSize, Crumb, LoadingBar, SchemeToggle, ServerState, StatusColor, StatusItem, StatusLine,
    StatusLook, StatusServer, TextExt, TextRole, TopBar, col, desktop, icons, tokens,
};

use super::window_buttons;
use crate::{Story, page, still};

fn bar(id: &'static str) -> TopBar {
    TopBar::new(id)
        .mark(icons::WAVES.size(px(16.0)))
        .palette(false)
        .trail([Crumb::new("Tidevann status")])
}

fn bars() -> Story {
    Story::new("App bar", "Over a page of its own", (720.0, 320.0), |_, cx| {
        still(cx, |window: &mut Window, cx: &mut App| {
            let t = tokens(window, cx);
            let words = |words: &'static str| {
                div()
                    .p(px(24.0))
                    .text_role(&t, TextRole::Body)
                    .text_color(t.color("muted-foreground"))
                    .child(words)
            };
            let sign_in = Button::new("sign-in", "Sign in").outline().size(ControlSize::Sm);
            let loading = div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .child(LoadingBar::new("loading").value(0.4));
            let public = AppBar::new(bar("public").action(SchemeToggle::new("scheme")).action(sign_in));
            let app = AppBar::new(bar("app").trail([Crumb::new("Tidevann"), Crumb::new("Set up the project")]));
            page()
                .p_0()
                .gap(px(0.0))
                .child(public.child(loading))
                .child(words("Everything works. Updated a minute ago."))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .child(desktop::buttons(true, app))
                        .child(window_buttons()),
                )
                .child(words("In a window without a title bar."))
        })
    })
}

fn servers() -> Story {
    Story::new("Status server", "States", (560.0, 300.0), |_, cx| {
        still(cx, |_, _| {
            let slow = StatusLook::new("Slow", StatusColor::Running);
            let states = [
                ("up", ServerState::Up),
                ("checking", ServerState::Checking),
                ("slow", ServerState::Own(slow)),
                ("down", ServerState::Down),
            ];
            col().w_full().gap(px(16.0)).children(states.map(|(id, state)| {
                col().w_full().child(
                    StatusLine::new()
                        .note("Ready")
                        .item(StatusItem::new("14 jobs"))
                        .child(StatusServer::new(id, "runs.tidevann.example", state).code()),
                )
            }))
        })
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        bars().act("the other scheme", |stage| stage.click("Switch to dark")),
        servers(),
    ]
}

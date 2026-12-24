//! The storybook app: `make storybook`.

use gpui::{App, prelude::*};
use sokkel_gpui::desktop;
use storybook::gallery::Gallery;

fn main() {
    gpui_platform::application()
        .with_assets(sokkel_gpui::Assets::new())
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            desktop::start("Storybook", cx);
            desktop::open_window("Storybook", cx, |window, cx| {
                let gallery = Gallery::new(window, cx);
                cx.new(|_| gallery)
            });
        });
}

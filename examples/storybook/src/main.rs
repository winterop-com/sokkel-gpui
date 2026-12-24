//! The storybook app: `make storybook`.

use gpui::{App, WindowOptions, prelude::*};
use storybook::gallery::Gallery;

fn main() {
    gpui_platform::application()
        .with_assets(sokkel_gpui::Assets::new())
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            let window = cx.open_window(WindowOptions::default(), |window, cx| {
                let gallery = Gallery::new(window, cx);
                let gallery = cx.new(|_| gallery);
                sokkel_gpui::root(gallery, window, cx)
            });
            cx.spawn(async move |_| window.await.map(|_| ()).expect("a window opens"))
                .detach();
            cx.activate(true);
        });
}

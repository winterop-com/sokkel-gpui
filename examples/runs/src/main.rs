//! Tidevann's jobs console in a window: `make runs`.

use gpui::{App, WindowOptions, prelude::*};
use runs::{Console, Pictures};

fn main() {
    gpui_platform::application()
        .with_assets(sokkel_gpui::Assets::with(Pictures))
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            runs::init(cx);
            let window = cx.open_window(WindowOptions::default(), |window, cx| {
                let console = cx.new(|cx| Console::new(window, cx));
                sokkel_gpui::root(console, window, cx)
            });
            cx.spawn(async move |_| window.await.map(|_| ()).expect("a window opens"))
                .detach();
            cx.activate(true);
        });
}

//! The least an app needs: `cargo run -p sokkel-gpui --example hello`.

use gpui::{App, Context, Render, Window, WindowOptions, prelude::*, px};
use sokkel_gpui::{Button, col, icons, root, tokens};

struct Hello {
    runs: usize,
}

impl Render for Hello {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .p(px(24.0))
            .gap(px(12.0))
            .items_start()
            .text_color(t.color("foreground"))
            .child(format!("nightly-export has run {} times", self.runs))
            .child(
                Button::new("run", "Run now")
                    .icon(icons::PLAY)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.runs += 1;
                        cx.notify();
                    })),
            )
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(sokkel_gpui::Assets::new())
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            cx.open_window(WindowOptions::default(), |window, cx| {
                let hello = cx.new(|_| Hello { runs: 0 });
                root(hello, window, cx)
            })
            .detach();
            cx.activate(true);
        });
}

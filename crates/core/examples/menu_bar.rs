//! An app in the menu bar of macOS, with a panel below its item:
//! `cargo run -p sokkel-gpui --example menu_bar`. A right-click on the item has the menu to quit.

use std::time::Duration;

use gpui::{ActivationPolicy, App, Context, MenuItem, QuitMode, Render, Window, prelude::*, px, size};
use sokkel_gpui::desktop::{self, MenuBarImage, MenuBarItem, Panel, PanelPlace};
use sokkel_gpui::{TextExt as _, TextRole, col, tokens};

/// How many runs wait in each of the queues, a different figure each second.
fn waiting(second: usize) -> [usize; 4] {
    [7, 3, 5, 2].map(|by| 2 + (second * by) % 13)
}

/// A bar for each queue, in the color of the menu bar.
fn bars(waiting: [usize; 4]) -> MenuBarImage {
    let bars: String = waiting
        .iter()
        .enumerate()
        .map(|(at, high)| {
            let (x, y) = (1 + at * 5, 16 - high);
            format!(r#"<rect x="{x}" y="{y}" width="3" height="{high}" rx="1"/>"#)
        })
        .collect();
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 16">{bars}</svg>"#);
    MenuBarImage::new(svg, size(px(20.0), px(16.0)))
}

struct Queues;

impl Render for Queues {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .size_full()
            .p(px(16.0))
            .gap(px(8.0))
            .bg(t.color("popover"))
            .text_color(t.color("foreground"))
            .child(gpui::div().text_role(&t, TextRole::SectionTitle).child("Queues"))
            .child("nightly-export and sync-inventory wait for a runner.")
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(sokkel_gpui::Assets::new())
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            desktop::start("Queues", cx);
            // the app stays when its panel closes, and is not in the Dock
            cx.set_quit_mode(QuitMode::Explicit);
            cx.set_activation_policy(ActivationPolicy::Accessory);

            let panel = Panel::new("Queues", size(px(360.0), px(200.0))).close_on_blur();
            let opens = panel.clone();
            let item = MenuBarItem::new("Queues", cx).on_press(move |press, cx| {
                let panel = opens.clone().place(PanelPlace::Below(press.place));
                panel.toggle(cx, |_, cx| cx.new(|_| Queues));
            });
            item.mark_while_open(&panel);
            item.set_menu([MenuItem::action("Quit Queues", desktop::Quit)]);
            cx.spawn(async move |cx| {
                let mut second = 0;
                loop {
                    let waiting = waiting(second);
                    item.set_image(&bars(waiting));
                    let all = waiting.iter().sum::<usize>();
                    item.set_text(Some(&all.to_string()));
                    item.set_label(&format!("Queues: {all} wait"));
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    second += 1;
                }
            })
            .detach();
        });
}

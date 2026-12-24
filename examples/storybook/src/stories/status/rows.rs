use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AsideWidth, ChipBar, ListInset, ListRow, ListRows, PersonRow, Section, Split, StatusColor, col, dot, icons, row,
    tokens,
};

use crate::{Story, page, still};

fn rows(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let seen = |color: StatusColor| dot(px(8.0), color.color(&t));
    let failed = [
        ListRow::new("run-1", "nightly-export")
            .detail("exit 1: a column is missing: depth_m")
            .icon(seen(StatusColor::Critical))
            .aside("2 h ago")
            .on_press(|_, _, _| {}),
        ListRow::new("run-2", "sync-inventory")
            .detail("Timed out after 30 min while it waited for the queue to answer")
            .icon(seen(StatusColor::Warning))
            .aside("yesterday")
            .current(true)
            .on_press(|_, _, _| {}),
        ListRow::new("run-3", "Two more in the archive"),
    ];
    let hosts = [
        ("tide-1", "up 41 days"),
        ("tide-2", "up 3 hours"),
        ("tide-3", "restarting"),
    ];
    let dense = hosts.map(|(host, detail)| {
        ListRow::new(host, host)
            .detail(detail)
            .mono()
            .dense()
            .icon(icons::SERVER.size(px(16.0)))
            .on_press(|_, _, _| {})
    });
    div().w_full().child(
        row()
            .w_full()
            .items_start()
            .gap(px(24.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ListRows::new("failed", failed).label("Failed runs")),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Section::new("hosts", "Hosts")
                        .flush()
                        .child(ListRows::new("rows", dense).flush(ListInset::Panel)),
                ),
            ),
    )
}

fn people(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    div().child(
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(280.0))
            .child(PersonRow::new("ada").note("(you)").detail("On call since Monday"))
            .child(PersonRow::new("grace").detail("Platform").aside("Admin"))
            .child(PersonRow::new("margaret").detail("Answers for harbor, juniper and larkspur this week")),
    )
}

struct Topics {
    chosen: SharedString,
}

impl Render for Topics {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let topics = [
            "All",
            "Harbors",
            "Lighthouses",
            "Tides",
            "Buoys",
            "Charts",
            "Weather",
            "Ferries",
            "Pilots",
            "Wrecks",
        ];
        let chips = topics.map(|topic| (topic.to_lowercase(), topic));
        let bar = |id: &'static str| {
            ChipBar::new(id, "Topics", chips.clone(), self.chosen.clone()).on_change(cx.listener(
                |this, topic: &SharedString, _, cx| {
                    this.chosen = topic.clone();
                    cx.notify();
                },
            ))
        };
        page()
            .child(div().w(px(820.0)).child(bar("wide")))
            .child(div().w(px(360.0)).child(bar("narrow")))
    }
}

fn split(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let block = |words: &'static str, tall: f32| {
        row()
            .justify_center()
            .w_full()
            .h(px(tall))
            .rounded(t.radius("surface"))
            .bg(t.color("muted"))
            .child(words)
    };
    col()
        .w_full()
        .gap(px(24.0))
        .child(Split::new("end", block("Updates", 96.0), block("Details", 64.0)))
        .child(
            Split::new("start", block("Updates", 96.0), block("Contents", 64.0))
                .at_start()
                .width(AsideWidth::Third),
        )
        .child(
            div()
                .w(px(420.0))
                .child(Split::new("narrow", block("Updates", 48.0), block("Details", 48.0))),
        )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("ListRow", "", (760.0, 190.0), |_, cx| still(cx, rows))
            .act("keys", |stage| stage.keys("tab tab tab")),
        Story::new("PersonRow", "", (328.0, 200.0), |_, cx| still(cx, people)),
        Story::new("ChipBar", "", (868.0, 140.0), |_, cx| {
            cx.new(|_| Topics { chosen: "all".into() }).into()
        })
        .act("scrolled", |stage| {
            stage.click("Scroll forward");
            stage.move_to(Default::default());
        })
        .act("chosen", |stage| stage.click("Wrecks")),
        Story::new("Split", "", (928.0, 400.0), |_, cx| still(cx, split)).light_only(),
    ]
}

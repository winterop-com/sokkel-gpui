//! What happened while the person was away.

use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{ActivityItem, ActivityList, ActivityTone, Icon, icons, row, tokens};

use crate::{Story, still};

struct Inbox {
    read: Vec<SharedString>,
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let item = |id: &'static str, text: &'static str, when: &'static str, icon: Icon, tone| {
            ActivityItem::new(id, text, when).icon(icon).tone(tone)
        };
        let failed = "nightly-export failed at validate in harbor: a column is missing";
        let items = [
            item("failed", failed, "12 min ago", icons::CIRCLE_X, ActivityTone::Critical)
                .group("Today")
                .unread(true)
                .action("See the run", |_, _, _| {}),
            item(
                "slow",
                "Tokyo is slow",
                "40 min ago",
                icons::TRIANGLE_ALERT,
                ActivityTone::Warning,
            )
            .group("Today")
            .unread(true),
            item(
                "back",
                "Sydney is back",
                "2 h ago",
                icons::CIRCLE_CHECK,
                ActivityTone::Good,
            )
            .group("Today"),
            item(
                "deployed",
                "grace deployed worker 2.14.0",
                "yesterday",
                icons::ROCKET,
                ActivityTone::Info,
            )
            .group("Yesterday"),
            ActivityItem::new("asked", "linus asked for access to juniper", "yesterday")
                .group("Yesterday")
                .action("Answer", |_, _, _| {}),
        ];
        let read = self.read.clone();
        let items = items.map(|item| {
            let done = read.iter().any(|id| id == item.id());
            if done { item.unread(false) } else { item }
        });
        let (one, all) = (cx.weak_entity(), cx.weak_entity());
        let list = ActivityList::new("inbox", items)
            .on_read(move |id, _, cx| {
                one.update(cx, |inbox, cx| {
                    inbox.read.push(id.clone());
                    cx.notify();
                })
                .ok();
            })
            .on_read_all(move |_, cx| {
                all.update(cx, |inbox, cx| {
                    inbox.read = vec!["failed".into(), "slow".into()];
                    cx.notify();
                })
                .ok();
            });
        let framed = div()
            .border_1()
            .border_color(t.color("border"))
            .rounded(t.radius("surface"))
            .child(list);
        div().size_full().p(px(16.0)).child(framed)
    }
}

fn plain(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let framed = |list: ActivityList| {
        div()
            .flex_1()
            .min_w_0()
            .border_1()
            .border_color(t.color("border"))
            .rounded(t.radius("surface"))
            .child(list)
    };
    let items = [
        ActivityItem::new("one", "send-digest succeeded in larkspur", "4 min ago"),
        ActivityItem::new("two", "rebuild-index succeeded in juniper", "9 min ago"),
    ];
    row()
        .size_full()
        .items_start()
        .gap(px(16.0))
        .p(px(16.0))
        .child(framed(ActivityList::new("bare", items).no_head()))
        .child(framed(ActivityList::new("none", [])))
        .child(framed(
            ActivityList::new("said", [])
                .title("Harbor")
                .empty("Nothing has happened in harbor."),
        ))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Activity list", "Inbox", (460.0, 440.0), |_, cx| {
            cx.new(|_| Inbox { read: Vec::new() }).into()
        })
        .act("read one", |s| s.click("See the run"))
        .act("read all", |s| s.click("Mark all read"))
        .act("focus", |s| s.keys("tab tab")),
        Story::new("Activity list", "Without a head, and empty", (900.0, 180.0), |_, cx| {
            still(cx, plain)
        }),
    ]
}

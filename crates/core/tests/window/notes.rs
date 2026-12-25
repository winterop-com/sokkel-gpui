use std::time::Duration;

use gpui::{SharedString, Task, div, point, prelude::*, px};
use sokkel_gpui::{
    Day, DocumentTab, DocumentTabs, Item, MiniMonth, Search, SearchGroup, SearchHit, SearchResult, SplitPane,
    WindowedPane,
};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("Enter opens the result the arrows reached", search_opens),
    ("a search's Escape closes its list, then clears it", search_escape),
    ("a search asks once typing rests", search_rests),
    ("the arrows show the document they reach", document_keys),
    ("a document closed leaves the focus to the one shown", document_closed),
    ("the arrows turn a small month", month_keys),
    ("a split's rule shares the room", split_shares),
    ("an item's own control does not open it", item_action),
    (
        "a pane's window takes the whole screen and gives it back",
        pane_fullscreen,
    ),
];

type Log = Vec<String>;

fn search(held: &Log, cx: &mut gpui::Context<crate::play::Page<Log>>) -> gpui::AnyElement {
    let _ = held;
    let asked = put(cx, |held: &mut Log, query: &SharedString| {
        held.push(format!("ask {query}"))
    });
    let asked = std::rc::Rc::new(asked);
    let page = cx.entity();
    let search = Search::new("search", move |query, cx| {
        page.update(cx, |page, _| page.held.push(format!("ask {query}")));
        let results = ["Harbor plan", "Night watch"].map(|title| SearchResult::new(title, title));
        Task::ready(Ok(vec![SearchGroup::new("notes", "Notes", results)]))
    })
    .on_open(put(cx, |held: &mut Log, hit: &SearchHit| {
        held.push(format!("open {}", hit.result.title))
    }))
    .on_see_all(move |query, window, cx| asked(&format!("all {query}").into(), window, cx));
    div().w(px(240.0)).child(search).into_any_element()
}

fn search_opens() {
    let mut play = Play::new((700.0, 500.0), Log::new(), |held, _, cx| search(held, cx));
    play.stage.keys("/");
    play.stage.type_text("a");
    assert!(play.stage.has("Harbor plan"));
    play.stage.keys("down enter");
    assert_eq!(play.held(), ["ask a", "open Night watch"]);
    assert!(!play.stage.has("Harbor plan"), "the list closes");
    play.stage.keys("down end enter");
    assert_eq!(play.held().last().unwrap(), "ask all a");
}

fn search_escape() {
    let mut play = Play::new((700.0, 500.0), Log::new(), |held, _, cx| search(held, cx));
    play.stage.keys("/");
    play.stage.type_text("a");
    play.stage.keys("escape");
    assert!(!play.stage.has("Harbor plan"));
    assert!(play.stage.has("Clear the search"), "the words stay");
    play.stage.keys("escape");
    assert!(!play.stage.has("Clear the search"));
}

fn search_rests() {
    let mut play = Play::new((700.0, 500.0), Log::new(), |held, _, cx| search(held, cx));
    play.stage.keys("/");
    for letter in ["b", "l", "å"] {
        play.stage.type_text(letter);
    }
    play.stage.advance(Duration::from_millis(200));
    assert_eq!(play.held(), ["ask b", "ask blå"]);
}

#[derive(Clone)]
struct Open {
    tabs: Vec<&'static str>,
    active: SharedString,
}

fn documents() -> Play<Open> {
    let held = Open {
        tabs: vec!["Welcome", "Harbor plan", "Night watch"],
        active: "Harbor plan".into(),
    };
    Play::new((600.0, 200.0), held, |held, _, cx| {
        DocumentTabs::new("tabs", held.tabs.iter().map(|name| DocumentTab::new(*name, *name)))
            .active(held.active.clone())
            .on_active_change(put(cx, |held: &mut Open, id: &SharedString| held.active = id.clone()))
            .on_remove(put(cx, |held: &mut Open, id: &SharedString| {
                held.tabs.retain(|name| *name != id.as_ref());
                if held.active == *id {
                    held.active = held.tabs[0].into();
                }
            }))
            .into_any_element()
    })
}

fn document_keys() {
    let mut play = documents();
    play.stage.keys("tab right right");
    assert_eq!(play.held().active, "Night watch");
    play.stage.keys("home");
    assert_eq!(play.held().active, "Welcome");
}

fn document_closed() {
    let mut play = documents();
    play.stage.keys("tab delete");
    assert_eq!(play.held().tabs, ["Welcome", "Night watch"]);
    play.stage.keys("end");
    assert_eq!(play.held().active, "Night watch");
    play.stage.click("Close Welcome");
    assert_eq!(play.held().tabs, ["Night watch"]);
    assert_eq!(play.held().active, "Night watch", "its button does not show it");
}

fn month_keys() {
    let mut play = Play::new((400.0, 400.0), Vec::<Day>::new(), |_, _, cx| {
        div()
            .w(px(240.0))
            .child(
                MiniMonth::new("month")
                    .today(Day::from_ymd(2026, 11, 28))
                    .on_change(put(cx, |held: &mut Vec<Day>, day: &Day| held.push(*day))),
            )
            .into_any_element()
    });
    play.stage.keys("tab tab tab down enter left enter");
    assert_eq!(play.held(), [Day::from_ymd(2026, 12, 5), Day::from_ymd(2026, 12, 4)]);
    play.stage.click("Previous month");
    play.stage.click("Tuesday, November 3, 2026");
    assert_eq!(play.held().last(), Some(&Day::from_ymd(2026, 11, 3)));
}

fn split_shares() {
    let mut play = Play::new((848.0, 300.0), 0.0f32, |_, _, cx| {
        div()
            .flex()
            .size_full()
            .child(
                SplitPane::new("split", div(), div()).on_share_change(put(cx, |held: &mut f32, share: &f32| {
                    *held = *share;
                })),
            )
            .into_any_element()
    });
    let edge = play.stage.find("Resize the panes").center();
    play.stage.drag(edge, edge + point(px(-80.0), px(0.0)));
    assert!((play.held() - 0.4).abs() < 0.01, "{}", play.held());
    let edge = play.stage.find("Resize the panes").center();
    play.stage.drag(edge, edge + point(px(-400.0), px(0.0)));
    assert!((play.held() - 0.2).abs() < 0.01, "{}", play.held());
}

fn item_action() {
    let mut play = Play::new((400.0, 200.0), Log::new(), |_, _, cx| {
        Item::new("item", "Harbor plan")
            .action(
                sokkel_gpui::Button::new("link", "Link")
                    .on_click(put(cx, |held: &mut Log, _: &gpui::ClickEvent| held.push("link".into()))),
            )
            .on_click(put(cx, |held: &mut Log, _: &gpui::ClickEvent| held.push("open".into())))
            .into_any_element()
    });
    play.stage.click("Link");
    play.stage.click("Harbor plan");
    assert_eq!(play.held(), ["link", "open"]);
}

fn pane_fullscreen() {
    let mut play = Play::new((700.0, 500.0), true, |open, _, cx| {
        WindowedPane::new("board", "Harbor board", |_, _, _| "Three charts")
            .own_button()
            .fullscreen()
            .close_label("Stop presenting")
            .away_words("Presented full screen.")
            .open(*open)
            .on_open_change(put(cx, |held: &mut bool, open: &bool| *held = *open))
            .into_any_element()
    });
    assert!(play.stage.update(|window, _| window.is_fullscreen()));
    play.stage.click("Stop presenting");
    assert!(!play.held());
    assert!(!play.stage.update(|window, _| window.is_fullscreen()));
}

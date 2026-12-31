//! What shows during a wait and after which time, and where the keyboard goes while content is covered.

use std::time::Duration;

use gpui::{ClickEvent, div, prelude::*, px};
use sokkel_gpui::{Appearance, Button, Dialog, DialogClose, LoadingOverlay, Motion, PageProgress, col, set_appearance};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a short load shows no bar at the top of the page", short_load),
    ("the bar of a page shows after 200 ms and goes away", page_bar),
    (
        "the bar of a page fills and fades when the page is there",
        page_bar_fades,
    ),
    ("content is covered after 300 ms", covered_after),
    ("covered content takes no press", no_press),
    ("Tab goes past covered content, in both directions", tab_past),
    ("Tab goes past two covered contents", tab_past_two),
    ("Tab in a dialog goes past covered content", tab_in_a_dialog),
    ("Tab has no place to go when everything is covered", tab_nowhere),
    ("a covered control gets the focus back", focus_back),
    ("a control that is gone leaves its place to the next Tab", focus_gone),
    ("a person who moved keeps the new place", moved_on),
    ("a button that is off while it loads gets the focus back", button_back),
    ("a short load does not move the focus", short_wait),
    ("the focus that an app sends to covered content waits", sent_focus),
];

fn millis(time: u64) -> Duration {
    Duration::from_millis(time)
}

fn page(loading: bool) -> Play<bool> {
    Play::new((400.0, 200.0), loading, |loading, _, _| {
        div()
            .relative()
            .w(px(300.0))
            .h(px(100.0))
            .child(PageProgress::new("page", *loading))
            .into_any_element()
    })
}

const BAR: &str = "Loading the page";

fn short_load() {
    let mut play = page(true);
    play.stage.advance(millis(150));
    assert!(!play.stage.has(BAR));
    play.set(|loading| *loading = false);
    play.stage.advance(millis(1000));
    assert!(!play.stage.has(BAR));
    // each load has its own 200 ms
    play.set(|loading| *loading = true);
    play.stage.advance(millis(150));
    assert!(!play.stage.has(BAR));
}

fn page_bar() {
    let mut play = page(false);
    assert!(!play.stage.has(BAR));
    play.set(|loading| *loading = true);
    play.stage.advance(millis(199));
    assert!(!play.stage.has(BAR));
    play.stage.advance(millis(1));
    let bar = play.stage.find(BAR);
    assert_eq!((bar.size.width, bar.size.height), (px(300.0), px(3.0)));
    // with reduced motion there is no fade
    play.set(|loading| *loading = false);
    assert!(!play.stage.has(BAR));
}

fn page_bar_fades() {
    let mut play = page(false);
    play.stage.update(|_, cx| {
        set_appearance(
            Appearance {
                motion: Motion::On,
                ..Default::default()
            },
            cx,
        )
    });
    play.set(|loading| *loading = true);
    play.stage.advance(millis(200));
    assert!(play.stage.has(BAR));
    play.set(|loading| *loading = false);
    play.stage.advance(millis(399));
    assert!(play.stage.has(BAR));
    play.stage.advance(millis(1));
    assert!(!play.stage.has(BAR));
}

/// Two controls in content that loads again, between two that stay.
#[derive(Clone, Default)]
struct Runs {
    loading: bool,
    /// The button that starts the load is off during it.
    off: bool,
    /// The first control of the content is gone.
    gone: bool,
    pressed: Vec<&'static str>,
}

const COVER: &str = "Loading";

fn runs() -> Play<Runs> {
    Play::new((500.0, 400.0), Runs::default(), |held, _, cx| {
        let press = |name: &'static str| {
            let press = put(cx, move |held: &mut Runs, _: &ClickEvent| held.pressed.push(name));
            Button::new(name, name).on_click(press)
        };
        let content = LoadingOverlay::new("runs", held.loading)
            .children((!held.gone).then(|| press("Retry")))
            .child(press("Cancel"));
        col()
            .child(press("Refresh").disabled(held.off && held.loading))
            .child(content)
            .child(press("Export"))
            .into_any_element()
    })
}

fn cover(play: &mut Play<Runs>) {
    play.set(|held| held.loading = true);
    play.stage.advance(millis(300));
    assert!(play.stage.has(COVER));
}

fn covered_after() {
    let mut play = runs();
    assert!(!play.stage.has(COVER));
    play.set(|held| held.loading = true);
    play.stage.advance(millis(299));
    assert!(!play.stage.has(COVER));
    play.stage.click("Retry");
    assert_eq!(play.held().pressed, ["Retry"], "it still takes a press");
    play.stage.advance(millis(1));
    assert!(play.stage.has(COVER));
    play.set(|held| held.loading = false);
    assert!(!play.stage.has(COVER));
}

fn no_press() {
    let mut play = runs();
    cover(&mut play);
    play.stage.click("Retry");
    play.stage.tap("Cancel");
    assert_eq!(play.held().pressed, Vec::<&str>::new());
    play.stage.click("Export");
    play.set(|held| held.loading = false);
    play.stage.click("Retry");
    assert_eq!(play.held().pressed, ["Export", "Retry"]);
}

fn tab_past() {
    let mut play = runs();
    cover(&mut play);
    play.stage.keys("tab enter tab enter");
    assert_eq!(play.held().pressed, ["Refresh", "Export"]);
    play.stage.keys("shift-tab enter");
    assert_eq!(play.held().pressed, ["Refresh", "Export", "Refresh"]);
    play.set(|held| held.loading = false);
    play.stage.keys("tab enter");
    assert_eq!(play.held().pressed.last(), Some(&"Retry"));
}

fn tab_past_two() {
    let mut play = Play::new((500.0, 400.0), Vec::new(), |_, _, cx| {
        let press = |name: &'static str| {
            let press = put(cx, move |held: &mut Vec<&'static str>, _: &ClickEvent| held.push(name));
            Button::new(name, name).on_click(press)
        };
        let covered = |id: &'static str| LoadingOverlay::new(id, true).delay(Duration::ZERO);
        col()
            .child(covered("one").child(press("a")).child(press("b")))
            .child(covered("two").child(press("c")))
            .child(press("d"))
            .into_any_element()
    });
    play.stage.keys("tab enter tab enter");
    assert_eq!(play.held(), ["d", "d"], "the only control that is not covered");
}

fn tab_in_a_dialog() {
    #[derive(Clone, Default)]
    struct Held {
        closed: bool,
        pressed: Vec<&'static str>,
    }
    let mut play = Play::new((600.0, 500.0), Held::default(), |held, _, cx| {
        let press = |name: &'static str| {
            let press = put(cx, move |held: &mut Held, _: &ClickEvent| held.pressed.push(name));
            Button::new(name, name).on_click(press)
        };
        let dialog = Dialog::new("runs", "Choose a run")
            .on_close(put(cx, |held: &mut Held, _: &DialogClose| held.closed = true))
            .child(
                LoadingOverlay::new("list", true)
                    .delay(Duration::ZERO)
                    .child(press("Retry")),
            )
            .child(press("New run"));
        col()
            .child(press("Behind"))
            .children((!held.closed).then_some(dialog))
            .into_any_element()
    });
    // back to the close button and forward again, past the covered button both times
    play.stage.click("New run");
    play.stage.keys("shift-tab tab enter");
    let pressed = play.held().pressed;
    assert_eq!(pressed, ["New run", "New run"]);
}

fn tab_nowhere() {
    let mut play = Play::new((500.0, 400.0), 0, |_, _, cx| {
        let press = put(cx, |held: &mut usize, _: &ClickEvent| *held += 1);
        LoadingOverlay::new("all", true)
            .delay(Duration::ZERO)
            .child(Button::new("retry", "Retry").on_click(press))
            .into_any_element()
    });
    play.stage.keys("tab enter tab enter shift-tab enter");
    assert_eq!(play.held(), 0);
}

fn focus_back() {
    let mut play = runs();
    play.stage.keys("tab tab tab");
    cover(&mut play);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, Vec::<&str>::new(), "a covered button gets no key");
    play.set(|held| held.loading = false);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Cancel"]);
}

fn focus_gone() {
    let mut play = runs();
    play.stage.keys("tab tab");
    cover(&mut play);
    play.set(|held| held.gone = true);
    play.set(|held| held.loading = false);
    play.stage.keys("enter tab enter");
    assert_eq!(play.held().pressed, ["Cancel"], "the first control of the content");
}

fn moved_on() {
    let mut play = runs();
    play.stage.keys("tab tab");
    cover(&mut play);
    play.stage.keys("tab");
    play.set(|held| held.loading = false);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Export"]);
}

fn button_back() {
    let mut play = Play::new((500.0, 400.0), Runs::default(), |held, _, cx| {
        let refresh = put(cx, |held: &mut Runs, _: &ClickEvent| {
            held.loading = true;
            held.pressed.push("Refresh");
        });
        let retry = put(cx, |held: &mut Runs, _: &ClickEvent| held.pressed.push("Retry"));
        col()
            .child(
                Button::new("refresh", "Refresh")
                    .disabled(held.loading)
                    .on_click(refresh),
            )
            .child(LoadingOverlay::new("runs", held.loading).child(Button::new("retry", "Retry").on_click(retry)))
            .into_any_element()
    });
    // the window gives the focus to Retry, which is covered 300 ms later
    play.stage.keys("tab enter");
    play.stage.advance(millis(300));
    assert!(play.stage.has(COVER));
    play.stage.keys("enter");
    play.stage.advance(millis(2000));
    play.set(|held| held.loading = false);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Refresh", "Refresh"]);
}

fn short_wait() {
    let mut play = runs();
    play.stage.keys("tab tab");
    play.set(|held| held.loading = true);
    play.stage.advance(millis(200));
    play.set(|held| held.loading = false);
    play.stage.advance(millis(500));
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Retry"]);
}

fn sent_focus() {
    let mut play = runs();
    // the button is disabled, and the window gives its focus to a covered control
    play.set(|held| held.off = true);
    play.stage.keys("tab enter");
    cover(&mut play);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Refresh"]);
    play.set(|held| held.loading = false);
    play.stage.keys("enter");
    assert_eq!(play.held().pressed, ["Refresh", "Refresh"]);
}

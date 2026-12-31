//! Where the focus goes when its element is not drawn anymore, in a window without a `Shell`.

use std::time::Duration;

use gpui::{ClickEvent, KeyDownEvent, div, prelude::*};
use sokkel_gpui::{Button, Dialog, DialogClose, DialogConfirm, col};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a removed row gives the focus to the next one", next_row),
    ("the last row gives the focus to the one before it", row_before),
    ("Tab works after the pointer removed the focused row", after_the_pointer),
    ("a button that is off while it saves gets the focus back", comes_back),
    (
        "a dialog that removes its opener gives the focus to the next row",
        dialog_removes,
    ),
    ("a held key removes one row", held_key),
];

#[derive(Clone)]
struct Files {
    names: Vec<&'static str>,
    asked: Option<&'static str>,
    asks: bool,
}

fn files(asks: bool) -> Play<Files> {
    let held = Files {
        names: vec!["orders.csv", "stock.csv", "plan.pdf"],
        asked: None,
        asks,
    };
    Play::new((500.0, 400.0), held, |held, _, cx| {
        let rows = held.names.iter().map(|&name| {
            let press = put(cx, move |held: &mut Files, _: &ClickEvent| {
                if held.asks {
                    held.asked = Some(name);
                } else {
                    held.names.retain(|one| *one != name);
                }
            });
            Button::new(name, name).on_click(press)
        });
        let asked = held.asked.map(|name| {
            let delete = put(cx, move |held: &mut Files, _: &ClickEvent| {
                held.names.retain(|one| *one != name);
                held.asked = None;
            });
            Dialog::new("ask", "Delete the file?")
                .on_close(put(cx, |held: &mut Files, _: &DialogClose| held.asked = None))
                .confirm(DialogConfirm::new("Delete", delete))
        });
        col().children(rows).children(asked).into_any_element()
    })
}

fn next_row() {
    let mut play = files(false);
    play.stage.keys("tab tab enter");
    assert_eq!(play.held().names, ["orders.csv", "plan.pdf"]);
    play.stage.keys("enter");
    assert_eq!(play.held().names, ["orders.csv"], "the row after it had the focus");
}

fn row_before() {
    let mut play = files(false);
    play.stage.keys("tab tab tab enter enter");
    assert_eq!(play.held().names, ["orders.csv"]);
}

fn after_the_pointer() {
    let mut play = files(false);
    play.stage.keys("tab");
    play.stage.click("orders.csv");
    assert_eq!(play.held().names.len(), 2);
    play.stage.keys("enter");
    assert_eq!(
        play.held().names.len(),
        2,
        "no control is chosen after a press with a pointer"
    );
    play.stage.keys("tab enter");
    assert_eq!(play.held().names, ["plan.pdf"]);
}

fn comes_back() {
    #[derive(Clone, Default)]
    struct Form {
        saving: bool,
        saves: usize,
        left: bool,
    }
    let mut play = Play::new((500.0, 300.0), Form::default(), |held, _, cx| {
        let save = put(cx, |held: &mut Form, _: &ClickEvent| {
            held.saving = true;
            held.saves += 1;
        });
        let leave = put(cx, |held: &mut Form, _: &ClickEvent| held.left = true);
        col()
            .child(Button::new("save", "Save").disabled(held.saving).on_click(save))
            .child(Button::new("cancel", "Cancel").on_click(leave))
            .into_any_element()
    });
    play.stage.keys("tab enter");
    assert_eq!(play.held().saves, 1);
    play.set(|held| held.saving = false);
    play.stage.advance(Duration::from_millis(200));
    play.stage.keys("enter");
    assert_eq!(play.held().saves, 2, "Save has the focus again");
    assert!(!play.held().left);
}

fn dialog_removes() {
    let mut play = files(true);
    play.stage.keys("tab tab enter");
    assert_eq!(play.held().asked, Some("stock.csv"));
    // past the close button and Cancel
    play.stage.keys("tab tab tab enter");
    assert_eq!(play.held().names, ["orders.csv", "plan.pdf"]);
    play.stage.keys("enter");
    assert_eq!(play.held().asked, Some("plan.pdf"));
}

fn held_key() {
    let mut play = files(false);
    play.stage.keys("tab");
    play.stage.hold_key("enter", 3);
    assert_eq!(play.held().names, ["stock.csv", "plan.pdf"]);

    // rows that a key removes when it goes down
    let names = vec!["orders.csv", "stock.csv", "plan.pdf"];
    let mut play = Play::new((500.0, 300.0), names, |held, _, cx| {
        let rows = held.iter().map(|&name| {
            let remove = put(cx, move |held: &mut Vec<&'static str>, _: &KeyDownEvent| {
                held.retain(|one| *one != name);
            });
            div()
                .id(name)
                .tab_index(0)
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "delete" {
                        remove(event, window, cx);
                    }
                })
                .child(name)
        });
        col().children(rows).into_any_element()
    });
    play.stage.keys("tab");
    play.stage.hold_key("delete", 3);
    assert_eq!(play.held(), ["stock.csv", "plan.pdf"]);
    play.stage.keys("delete");
    assert_eq!(play.held(), ["plan.pdf"], "the next press is a new one");
}

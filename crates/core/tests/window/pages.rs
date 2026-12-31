//! The pages of a list and the sections of an accordion, by the keyboard and by the pointer.

use std::time::Duration;

use gpui::{ClickEvent, SharedString, prelude::*, px};
use sokkel_gpui::{Accordion, AccordionItem, Button, Pagination, col, set_phone};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a number and a step change the page", changes_the_page),
    ("a page's number is square, and a step is as wide as its words", widths),
    ("a step on a phone is as wide as a finger", widths_on_a_phone),
    ("next on the last page gives the focus to its number", last_page),
    ("the steps alone give the focus to each other", steps_alone),
    ("a step that is off while a page loads gets the focus back", step_back),
    ("Enter and Space open a section", section_keys),
    ("one section is open at a time", one_section),
    ("a disabled section takes no press and no Tab", disabled_section),
    ("the app controls the open sections", controlled_sections),
];

#[derive(Clone)]
struct List {
    page: usize,
    pages: usize,
    numbers: bool,
    loads: bool,
    loading: bool,
    deleted: usize,
}

fn list(page: usize, pages: usize) -> Play<List> {
    let held = List {
        page,
        pages,
        numbers: true,
        loads: false,
        loading: false,
        deleted: 0,
    };
    Play::new((700.0, 300.0), held, |held, _, cx| {
        let pages = Pagination::new("pages", held.page, held.pages)
            .disabled(held.loading)
            .on_change(put(cx, |held: &mut List, page: &usize| {
                held.page = *page;
                held.loading = held.loads;
            }));
        let pages = if held.numbers { pages } else { pages.no_numbers() };
        let delete = put(cx, |held: &mut List, _: &ClickEvent| held.deleted += 1);
        col()
            .w_full()
            .child(pages)
            .child(Button::new("delete", "Delete").on_click(delete))
            .into_any_element()
    })
}

const NEXT: &str = "Go to the next page";
const PREVIOUS: &str = "Go to the previous page";

fn changes_the_page() {
    let mut play = list(1, 12);
    play.stage.click(NEXT);
    assert_eq!(play.held().page, 2);
    play.stage.click("12");
    assert_eq!(play.held().page, 11);
    play.stage.click(NEXT);
    assert_eq!(play.held().page, 11);
    play.stage.tap(PREVIOUS);
    assert_eq!(play.held().page, 10);
    // the first stop of Tab is the step back, and then the number of page 1
    let mut play = list(5, 12);
    play.stage.keys("tab enter");
    assert_eq!(play.held().page, 4);
    play.stage.keys("tab space");
    assert_eq!(play.held().page, 0);
}

fn widths() {
    let mut play = list(1, 12);
    let number = play.stage.find("2").size;
    assert_eq!(number.width, number.height);
    for step in [PREVIOUS, NEXT] {
        let step = play.stage.find(step).size;
        assert_eq!(step.height, number.height);
        assert!(step.width > step.height * 2.0, "{step:?}");
    }
    let mut play = list(1, 12_000);
    let number = play.stage.find("12000").size;
    assert!(number.width > number.height, "{number:?}");
}

fn widths_on_a_phone() {
    let mut play = list(5, 12);
    play.stage.update(|_, cx| set_phone(Some(true), cx));
    for name in [PREVIOUS, "1", "6", "12", NEXT] {
        // inside its edge of 1 on each side
        let size = play.stage.find(name).size;
        assert_eq!((size.width, size.height), (px(42.0), px(42.0)), "{name}");
    }
    assert!(!play.stage.has("5"));
}

fn last_page() {
    let mut play = list(10, 12);
    // the step back, 1, 10, 11, 12 and the step forward
    play.stage.keys("tab tab tab tab tab tab enter");
    assert_eq!(play.held().page, 11);
    play.stage.keys("enter enter");
    play.stage.hold_key("enter", 3);
    assert_eq!(
        (play.held().page, play.held().deleted),
        (11, 0),
        "one more press does nothing"
    );
    play.stage.keys("shift-tab enter");
    assert_eq!(play.held().page, 10, "the focus was on the number of the last page");
    // the number that has the focus is now the current one, and keeps it
    play.stage.keys("shift-tab enter");
    assert_eq!(play.held().page, 9);
    play.stage.keys("enter tab enter");
    assert_eq!(play.held().page, 10);
}

fn steps_alone() {
    let mut play = list(1, 3);
    play.set(|held| held.numbers = false);
    play.stage.keys("tab tab enter");
    assert_eq!(play.held().page, 2);
    play.stage.keys("enter");
    assert_eq!(play.held().page, 1, "the step back has the focus");
}

fn step_back() {
    let mut play = list(5, 12);
    play.set(|held| held.loads = true);
    // the step back, 1, 5, 6, 7, 12 and the step forward
    play.stage.keys("tab tab tab tab tab tab tab enter");
    assert_eq!(play.held().page, 6);
    play.stage.advance(Duration::from_millis(500));
    play.set(|held| held.loading = false);
    play.stage.advance(Duration::from_millis(200));
    play.stage.keys("enter");
    assert_eq!((play.held().page, play.held().deleted), (7, 0));
}

fn sections(accordion: fn(Accordion) -> Accordion) -> Play<Vec<Vec<SharedString>>> {
    thread_local!(static SET: std::cell::Cell<fn(Accordion) -> Accordion> = const { std::cell::Cell::new(|all| all) });
    SET.set(accordion);
    Play::new((400.0, 300.0), Vec::new(), |_, _, cx| {
        let section = |name: &'static str| {
            AccordionItem::new(name, name).child(Button::new(name, SharedString::from(format!("Open {name}"))))
        };
        let items = [section("fetch"), section("validate").disabled(true), section("upload")];
        let change = put(cx, |held: &mut Vec<_>, open: &Vec<SharedString>| {
            held.push(open.clone())
        });
        SET.get()(Accordion::new("steps", items).on_change(change)).into_any_element()
    })
}

fn section_keys() {
    let mut play = sections(|all| all.multiple());
    play.stage.keys("tab enter");
    assert!(play.stage.has("Open fetch"));
    // past the button in the open section and past the disabled one
    play.stage.keys("tab tab space");
    assert!(play.stage.has("Open fetch") && play.stage.has("Open upload"));
    play.stage.keys("space");
    assert!(!play.stage.has("Open upload"));
    let told = play.held();
    assert_eq!(told, [vec!["fetch"], vec!["fetch", "upload"], vec!["fetch"]]);
}

fn one_section() {
    let mut play = sections(|all| all.default_open(["fetch"]));
    assert!(play.stage.has("Open fetch"));
    play.stage.click("upload");
    assert!(play.stage.has("Open upload") && !play.stage.has("Open fetch"));
    play.stage.click("upload");
    assert!(!play.stage.has("Open upload"));
    assert_eq!(play.held(), [vec!["upload"], vec![]]);
}

fn disabled_section() {
    let mut play = sections(|all| all);
    play.stage.click("validate");
    play.stage.keys("tab tab enter");
    assert_eq!(play.held(), [vec!["upload"]]);
}

fn controlled_sections() {
    let mut play = sections(|all| all.open(["fetch"]));
    play.stage.click("upload");
    assert_eq!(play.held(), [vec!["upload"]]);
    assert!(play.stage.has("Open fetch"), "the app did not change it");
}

//! The fields of a schema, and the card of an input and an output.

use std::rc::Rc;

use gpui::{ClickEvent, SharedString, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{Button, IOCard, IOSide, MenuItem, SchemaView, col, set_phone};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a press opens and closes a field", press_a_field),
    ("Enter and Space open a field", field_keys),
    ("another schema shows its own fields", another_schema),
    ("a wide object shows more on a press", more_fields),
    ("a chevron on a phone takes a finger beside it", finger_beside),
    ("each side of a card changes to its example", card_sides),
    ("the sides are beside each other on a wide card", card_width),
    ("the menu of a card runs its item", card_menu),
    ("two cards on one page keep their own views", two_cards),
];

#[derive(Clone)]
struct Read {
    schema: Rc<Value>,
    open: usize,
}

fn order() -> Value {
    json!({
        "type": "object",
        "properties": {
            "customer": { "type": "object", "properties": {
                "ship_to": { "type": "object", "properties": { "city": { "type": "string" } } }
            } },
            "lines": { "type": "array", "items": { "properties": { "sku": { "type": "string" } } } }
        }
    })
}

fn view(schema: Value, open: usize) -> Play<Read> {
    let schema = Rc::new(schema);
    Play::new((520.0, 420.0), Read { schema, open }, |held, _, _| {
        SchemaView::new("fields", held.schema.clone())
            .open(held.open)
            .into_any_element()
    })
}

fn press_a_field() {
    let mut play = view(order(), 0);
    assert!(play.stage.has("customer") && !play.stage.has("ship_to"));
    play.stage.click("customer");
    assert!(play.stage.has("ship_to"));
    let lines = play.stage.find("lines").origin.y;
    play.stage.tap("ship_to");
    let lower = play.stage.find("lines").origin.y;
    assert!(lower > lines);
    play.stage.click("customer");
    assert!(!play.stage.has("ship_to"));
    play.stage.click("customer");
    // a field inside stays open
    assert_eq!(play.stage.find("lines").origin.y, lower);
}

fn field_keys() {
    let mut play = view(order(), 0);
    play.stage.keys("tab enter");
    assert!(play.stage.has("ship_to"));
    play.stage.keys("tab space");
    assert!(play.stage.has("ship_to"));
    // back to the first field
    play.stage.keys("shift-tab space");
    assert!(!play.stage.has("ship_to"));
}

fn another_schema() {
    let mut play = view(order(), 1);
    assert!(play.stage.has("ship_to"));
    play.set(|held| {
        let inside = json!({ "properties": { "zone": { "properties": {} } } });
        held.schema = Rc::new(json!({ "properties": { "schedule": inside } }));
    });
    assert!(play.stage.has("schedule") && play.stage.has("zone") && !play.stage.has("customer"));
    play.set(|held| held.open = 0);
    assert!(!play.stage.has("zone"));
}

fn more_fields() {
    let fields = (0..230).map(|nth| (format!("field_{nth}"), json!({ "properties": {} })));
    let schema = json!({ "properties": fields.collect::<serde_json::Map<_, _>>() });
    let mut play = view(schema, 0);
    assert!(play.stage.has("field_199") && !play.stage.has("field_200"));
    let more = play.stage.find("Show 30 more");
    assert!(more.origin.y > px(420.0), "it is below the window");
    let mut play = Play::new((520.0, 420.0), (), |_, _, _| {
        let fields = (0..230).map(|nth| (format!("field_{nth}"), json!({ "properties": {} })));
        let schema = json!({ "properties": fields.collect::<serde_json::Map<_, _>>() });
        let view = SchemaView::new("fields", schema).open(0);
        // the end of the list is in the window
        col().h(px(300.0)).justify_end().child(view).into_any_element()
    });
    play.stage.click("Show 30 more");
    assert!(play.stage.has("field_229") && !play.stage.has("Show 30 more"));
}

fn finger_beside() {
    let mut play = view(order(), 0);
    let beside = play.stage.find("customer").bottom_right() + gpui::point(px(4.0), px(6.0));
    play.stage.press_at(beside, 1);
    assert!(!play.stage.has("ship_to"));
    play.stage.update(|_, cx| set_phone(Some(true), cx));
    let beside = play.stage.find("customer").bottom_right() + gpui::point(px(4.0), px(6.0));
    play.stage.press_at(beside, 1);
    assert!(play.stage.has("ship_to"));
}

#[derive(Clone)]
struct Card {
    width: f32,
    opened: usize,
}

fn card(id: &'static str) -> IOCard {
    let input = IOSide::new(json!({ "properties": { "rows": { "type": "array" }, "strict": { "properties": {} } } }));
    let output = IOSide::new(json!({ "properties": { "accepted": { "properties": {} } } }));
    IOCard::new(id)
        .title("Validate orders")
        .code("validate")
        .input(input.example(&json!({ "strict": true })))
        .output(output.example(&json!({ "accepted": 2 })))
}

fn one_card(width: f32) -> Play<Card> {
    Play::new((1000.0, 420.0), Card { width, opened: 0 }, |held, _, cx| {
        let opened = put(cx, |held: &mut Card, _: &ClickEvent| held.opened += 1);
        let opened = Rc::new(opened);
        let open = MenuItem::action("Open the step", move |event, window, cx| opened(event, window, cx));
        let card = card("card").menu([open.into()]);
        gpui::div().w(px(held.width)).child(card).into_any_element()
    })
}

fn card_sides() {
    let mut play = one_card(800.0);
    assert!(play.stage.has("strict") && play.stage.has("accepted"));
    play.stage.click("Example");
    assert!(!play.stage.has("strict") && play.stage.has("accepted"));
    play.stage.click("Schema");
    assert!(play.stage.has("strict"));
    // by the keyboard: the menu, and then each view of the input
    let mut play = one_card(800.0);
    play.stage.keys("tab tab tab enter");
    assert!(!play.stage.has("strict") && play.stage.has("accepted"));
}

fn card_width() {
    let mut play = one_card(800.0);
    let (input, output) = (play.stage.find("strict"), play.stage.find("accepted"));
    assert!(output.origin.x > input.origin.x + px(300.0));
    play.set(|held| held.width = 600.0);
    let (input, output) = (play.stage.find("strict"), play.stage.find("accepted"));
    assert!(output.origin.x == input.origin.x && output.origin.y > input.origin.y);
}

fn card_menu() {
    let mut play = one_card(800.0);
    play.stage.click("More actions");
    play.stage.click("Open the step");
    assert_eq!(play.held().opened, 1);
    play.stage.keys("shift-tab tab enter");
    play.stage.click("Open the step");
    assert_eq!(play.held().opened, 2);
}

fn two_cards() {
    let mut play = Play::new((1000.0, 700.0), SharedString::default(), |_, _, _| {
        let empty = IOCard::new("digest").code("send-digest");
        col()
            .w_full()
            .gap(px(16.0))
            .child(card("first"))
            .child(card("second"))
            .child(empty)
            .child(Button::new("after", "After"))
            .into_any_element()
    });
    let names = |play: &mut Play<SharedString>, name: &str| {
        let names = play.stage.names();
        names.iter().filter(|(one, _)| one == name).count()
    };
    assert_eq!(names(&mut play, "strict"), 2);
    play.stage.click("Example");
    assert_eq!(names(&mut play, "strict"), 1);
    assert_eq!(names(&mut play, "accepted"), 2);
}

//! The steps of a wizard as a page: its moves, its places for the steps, and where the keyboard goes.

use gpui::{ClickEvent, SharedString, div, prelude::*};
use sokkel_gpui::{Button, DialogConfirm, Step, WizardView};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a wizard's page goes on, back and to its end", walked),
    ("a wizard's page not ready says why and stays", held_back),
    ("a wizard's page at work does not move", busy),
    ("a wizard's page is left by Cancel", canceled),
    ("a wizard's page past its finish has the app's buttons", finished),
    ("a wizard's page has its steps on top in a narrow window", narrow),
    ("a wizard's page keeps the keyboard", keyboard_kept),
];

#[derive(Clone, Default)]
struct Held {
    at: usize,
    why: Option<&'static str>,
    busy: bool,
    log: Vec<&'static str>,
}

fn play(size: (f32, f32), held: Held) -> Play<Held> {
    Play::new(size, held, |held, _, cx| {
        let finish = put(cx, |held: &mut Held, _: &ClickEvent| {
            held.log.push("created");
            held.at = 3;
        });
        let finish = DialogConfirm::new("Create job", finish)
            .busy_label("Creating")
            .busy(held.busy);
        let open = Button::new("open", "Open the job")
            .on_click(put(cx, |held: &mut Held, _: &ClickEvent| held.log.push("opened")));
        let steps = ["Basics", "Source", "Review"].map(Step::new);
        let view = WizardView::new("wizard", "New job", steps, finish)
            .current(held.at)
            .on_current_change(put(cx, |held: &mut Held, step: &usize| held.at = *step))
            .reason(held.why.map(SharedString::from))
            .on_cancel(put(cx, |held: &mut Held, _: &ClickEvent| held.log.push("canceled")))
            .after(Step::new("First run"), [open.into_any_element()]);
        div().absolute().inset_0().child(view).into_any_element()
    })
}

const WIDE: (f32, f32) = (1200.0, 700.0);

fn walked() {
    let mut play = play(WIDE, Held::default());
    assert!(!play.stage.has("Back"), "the first step has no step before it");
    play.stage.click("Next");
    play.stage.click("Next");
    assert_eq!(play.held().at, 2);
    assert!(!play.stage.has("Next"));
    play.stage.click("Back");
    assert_eq!(play.held().at, 1);
    play.stage.click("Basics");
    assert_eq!(play.held().at, 0);
    // a step to come is not a button
    assert!(!play.stage.has("Source"));
    play.stage.click("Next");
    play.stage.click("Next");
    play.stage.click("Create job");
    assert_eq!(play.held().log, ["created"]);
}

fn held_back() {
    let mut play = play(
        WIDE,
        Held {
            at: 1,
            why: Some("Choose a source"),
            ..Default::default()
        },
    );
    play.stage.click("Next");
    assert_eq!(play.held().at, 1);
    play.stage.click("Back");
    assert_eq!(play.held().at, 0, "the reason stops only the way on");
}

fn busy() {
    let mut play = play(
        WIDE,
        Held {
            at: 2,
            busy: true,
            ..Default::default()
        },
    );
    assert!(!play.stage.has("Basics"), "a completed step is not a button now");
    for name in ["Back", "Cancel", "Creating"] {
        play.stage.click(name);
    }
    let held = play.held();
    assert!(held.at == 2 && held.log.is_empty());
}

fn canceled() {
    let mut play = play(WIDE, Held::default());
    play.stage.click("Cancel");
    assert_eq!(play.held().log, ["canceled"]);
}

fn finished() {
    let mut play = play(
        WIDE,
        Held {
            at: 2,
            ..Default::default()
        },
    );
    play.stage.click("Create job");
    assert_eq!(play.held().at, 3);
    for gone in ["Back", "Cancel", "Next", "Create job", "Basics"] {
        assert!(!play.stage.has(gone), "{gone}");
    }
    // the finish had the focus, and the app's button gets it
    play.stage.keys("enter");
    assert_eq!(play.held().log, ["created", "opened"]);
}

fn narrow() {
    let at = Held {
        at: 1,
        ..Default::default()
    };
    let mut wide = play(WIDE, at.clone());
    let mut narrow = play((1000.0, 700.0), at);
    let (side, top) = (wide.stage.find("Basics"), narrow.stage.find("Basics"));
    assert!(
        side.right().as_f32() < 256.0 && side.size.width.as_f32() > 180.0,
        "a row of the column"
    );
    assert!(top.size.width.as_f32() < 180.0, "a step in a row");
    narrow.stage.click("Basics");
    assert_eq!(narrow.held().at, 0);
}

fn keyboard_kept() {
    let mut play = play(
        WIDE,
        Held {
            at: 2,
            ..Default::default()
        },
    );
    // Back is gone on the first step, and Next gets the keys
    play.stage.click("Back");
    play.stage.keys("enter");
    assert_eq!(play.held().at, 0, "Back keeps the focus while it is there");
    play.stage.keys("enter");
    assert_eq!(play.held().at, 1);
    play.stage.keys("enter");
    assert_eq!(play.held().at, 2);
    // the pressed step is the current one now, and the one before it gets the keys
    play.stage.click("Source");
    assert_eq!(play.held().at, 1);
    play.stage.keys("enter");
    assert_eq!(play.held().at, 0);
    // there is no completed step any more, so Next gets them
    play.stage.keys("enter");
    assert_eq!(play.held().at, 1);
}

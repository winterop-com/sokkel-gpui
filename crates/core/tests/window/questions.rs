//! The questions of an assistant, by the keyboard and by the pointer.

use gpui::{Context, prelude::*, px};
use sokkel_gpui::{
    Question, QuestionAnswer, QuestionChoice, QuestionKeys, Questionnaire, QuestionnaireState, set_phone,
};

use crate::{
    Test,
    play::{Page, Play, put},
};

pub const TESTS: &[Test] = &[
    ("a press chooses and Next goes on", by_pointer),
    ("the arrows and Enter answer the questions", by_keys),
    ("Left and Right go between the questions", sideways),
    (
        "Cmd+Enter and Ctrl+Enter continue from any place",
        continue_from_anywhere,
    ),
    ("a letter chooses its answer", letters),
    ("a number checks and clears its answer", numbers),
    ("a letter in the text field is a letter", letters_in_a_text),
    ("the arrows leave a text field only while it is empty", arrows_in_a_text),
    ("a text takes the place of the one choice", text_or_choice),
    ("Tab stops one time at the choices of one answer", tab_stops),
    ("a question without an answer keeps the person there", missing_answer),
    ("submit opens the first question without an answer", submit_checks_all),
    ("Skip clears the answer and goes on", skipping),
    ("a refused answer holds until it changes", refused_answer),
    ("a disabled choice takes no press and no key", disabled_choice),
    ("a disabled question keeps its answer", disabled_question),
    ("a screen reader hears the step and the problem", spoken_words),
    ("the choices and the steps are as high as a finger", finger_size),
    ("a questionnaire without questions shows nothing", no_questions),
];

const ACTION: &str = "What should happen to import-orders?";
const RERUN: &str = "Rerun it now";
const PAUSE: &str = "Pause its schedule";
const LEAVE: &str = "Leave it";
const NOTIFY: &str = "Who hears when it fails again?";
const NOTE: &str = "Anything to add to the change?";

fn action() -> Question {
    Question::new("action", ACTION).choices([
        QuestionChoice::new("rerun", RERUN),
        QuestionChoice::new("pause", PAUSE),
        QuestionChoice::new("leave", LEAVE),
    ])
}

fn notify() -> Question {
    Question::new("notify", NOTIFY).multiple().choices([
        QuestionChoice::new("email", "Email"),
        QuestionChoice::new("chat", "Chat"),
        QuestionChoice::new("webhook", "Webhook"),
    ])
}

fn note() -> Question {
    Question::new("note", NOTE).typed("A note for the run log")
}

#[derive(Clone)]
struct Asking {
    ask: fn() -> Vec<Question>,
    keys: Option<QuestionKeys>,
    sent: Vec<Vec<QuestionAnswer>>,
    refuses: bool,
}

fn draw(held: &Asking, window: &mut gpui::Window, cx: &mut Context<Page<Asking>>) -> gpui::AnyElement {
    let ask = held.ask;
    let state = window.use_keyed_state("asks", cx, |window, cx| QuestionnaireState::new(ask(), window, cx));
    let sent = put(cx, |held: &mut Asking, answers: &Vec<QuestionAnswer>| {
        held.sent.push(answers.clone());
    });
    let (refuses, asked) = (held.refuses, state.clone());
    let part = Questionnaire::new(&state).on_submit(move |answers, window, cx| {
        if refuses && answers[0].choices == ["pause"] {
            asked.update(cx, |state, cx| {
                state.refuse("action", "The schedule is already off.", cx)
            });
        } else {
            sent(answers, window, cx);
        }
    });
    let part = match held.keys {
        Some(keys) => part.shortcuts(keys),
        None => part,
    };
    gpui::div().w_full().child(part).into_any_element()
}

fn asking(ask: fn() -> Vec<Question>, keys: Option<QuestionKeys>) -> Play<Asking> {
    let held = Asking {
        ask,
        keys,
        sent: Vec::new(),
        refuses: false,
    };
    Play::new((560.0, 460.0), held, draw)
}

fn three() -> Vec<Question> {
    vec![action(), notify(), note()]
}

/// The values of each answer sent last, a text in quotes and a skip as a dash.
fn sent(play: &mut Play<Asking>) -> Vec<String> {
    let answers = play.held().sent.pop().unwrap_or_default();
    let answers = answers.iter().map(|answer| {
        let choices = answer.choices.iter().map(|one| one.to_string());
        let text = answer.text.iter().map(|text| format!("\"{text}\""));
        let skip = answer.skipped.then(|| "-".to_owned());
        choices.chain(text).chain(skip).collect::<Vec<_>>().join(" ")
    });
    answers.collect()
}

fn by_pointer() {
    let mut play = asking(three, None);
    assert!(!play.stage.has("Previous"));
    play.stage.click(PAUSE);
    play.stage.click(LEAVE);
    play.stage.click("Next");
    assert!(play.stage.has("Email") && !play.stage.has(LEAVE));
    play.stage.tap("Webhook");
    play.stage.click("Email");
    play.stage.click("Chat");
    play.stage.click("Chat");
    play.stage.click("Previous");
    play.stage.click("Next");
    play.stage.click("Next");
    assert!(!play.stage.has("Next"));
    play.stage.click(NOTE);
    play.stage.type_text(" after the export ");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["leave", "email webhook", "\"after the export\""]);
}

fn by_keys() {
    let mut play = asking(three, None);
    // the first Tab is at the first choice, which is not chosen yet
    play.stage.keys("tab enter");
    assert!(play.stage.has(RERUN));
    play.stage.keys("down enter");
    // the question has the focus now, and Down goes to its first answer
    play.stage.keys("down space down down space enter");
    assert!(play.stage.has("Submit"));
    play.stage.keys("down");
    play.stage.type_text("Tell ada");
    play.stage.keys("enter");
    assert_eq!(sent(&mut play), ["pause", "email webhook", "\"Tell ada\""]);
    // Up from the first choice is the last one
    let mut play = asking(|| vec![action()], None);
    play.stage.keys("tab down up up enter");
    assert_eq!(sent(&mut play), ["leave"]);
    // Left and Right are arrows of a radio button too
    let mut play = asking(|| vec![action()], None);
    play.stage.keys("tab right right left enter");
    assert_eq!(sent(&mut play), ["pause"]);
}

fn sideways() {
    let mut play = asking(|| vec![notify(), action()], None);
    play.stage.keys("tab right");
    assert!(play.stage.has("Email"), "there is no answer yet");
    play.stage.keys("space right");
    assert!(play.stage.has(RERUN));
    play.stage.keys("left");
    assert!(play.stage.has("Email"));
    play.stage.keys("right");
    assert!(play.stage.has(RERUN));
    // the last question goes on only by a submit
    play.stage.keys("down tab tab right");
    assert!(play.held().sent.is_empty());
}

fn continue_from_anywhere() {
    let mut play = asking(|| vec![notify(), note()], None);
    play.stage.keys("tab space down down cmd-enter");
    assert!(play.stage.has("Submit"));
    play.stage.keys("tab");
    play.stage.type_text("Tell ada");
    play.stage.keys(if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    });
    assert_eq!(sent(&mut play), ["email", "\"Tell ada\""]);
    let mut play = asking(|| vec![action()], None);
    play.stage.click(PAUSE);
    play.stage.keys("ctrl-enter");
    assert_eq!(sent(&mut play), ["pause"]);
}

fn letters() {
    let mut play = asking(|| vec![action()], Some(QuestionKeys::Letters));
    play.stage.keys("b");
    assert!(play.held().sent.is_empty());
    play.stage.keys("tab b enter");
    assert_eq!(sent(&mut play), ["pause"]);
    play.stage.keys("shift-c enter");
    assert_eq!(sent(&mut play), ["leave"]);
    play.stage.keys("cmd-a d 1 enter");
    assert_eq!(sent(&mut play), ["leave"]);
}

fn numbers() {
    let mut play = asking(|| vec![notify()], Some(QuestionKeys::Numbers));
    play.stage.keys("tab 1 3 1 2 enter");
    assert_eq!(sent(&mut play), ["chat webhook"]);
}

fn letters_in_a_text() {
    let mut play = asking(|| vec![action().typed("Another step")], Some(QuestionKeys::Letters));
    play.stage.keys("tab up");
    play.stage.type_text("b");
    play.stage.keys("enter");
    assert_eq!(sent(&mut play), ["\"b\""]);
}

fn arrows_in_a_text() {
    let mut play = asking(|| vec![action().typed("Another step")], None);
    play.stage.keys("tab up down");
    play.stage.keys("enter");
    assert_eq!(sent(&mut play), ["rerun"]);
    play.stage.keys("up");
    play.stage.type_text("Tell ada");
    play.stage.keys("up down left enter");
    assert_eq!(sent(&mut play), ["\"Tell ada\""]);
}

fn text_or_choice() {
    let mut play = asking(|| vec![action().typed("Another step")], None);
    play.stage.click(PAUSE);
    play.stage.click(ACTION);
    play.stage.type_text("Tell ada");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["\"Tell ada\""]);
    play.stage.click(LEAVE);
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["leave"]);
    // more than one answer can have both
    let mut play = asking(|| vec![notify().typed("A person")], None);
    play.stage.click("Chat");
    play.stage.click(NOTIFY);
    play.stage.type_text("linus");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["chat \"linus\""]);
}

fn tab_stops() {
    let mut play = asking(|| vec![action().chosen(["pause"])], None);
    play.stage.keys("tab enter");
    assert_eq!(sent(&mut play), ["pause"]);
    // the choices, Skip and then Submit
    play.stage.keys("tab tab enter");
    assert_eq!(play.held().sent.len(), 2);
    assert_eq!(sent(&mut play), ["pause"]);
    let mut play = asking(|| vec![notify()], None);
    play.stage.keys("tab tab space enter");
    assert_eq!(sent(&mut play), ["chat"]);
}

const CHOOSE: &str = "Choose a value";

fn missing_answer() {
    let mut play = asking(|| vec![action().required(), note().required()], None);
    assert!(!play.stage.has("Skip"));
    play.stage.click("Next");
    assert!(play.stage.has(CHOOSE));
    // the focus is at the first answer
    play.stage.keys("down");
    assert!(!play.stage.has(CHOOSE));
    play.stage.keys("enter");
    play.stage.click("Submit");
    assert!(play.stage.has("Enter a value") && play.held().sent.is_empty());
    play.stage.type_text("Tell ada");
    assert!(!play.stage.has("Enter a value"));
    play.stage.keys("enter");
    assert_eq!(sent(&mut play), ["pause", "\"Tell ada\""]);
    let ask = || vec![note().required().missing("Give the schedule a code.")];
    let mut play = asking(ask, None);
    play.stage.click("Submit");
    assert!(play.stage.has("Give the schedule a code."));
    play.stage.type_text("   ");
    assert!(play.stage.has("Give the schedule a code."));
}

fn submit_checks_all() {
    let mut play = asking(three, None);
    // back from the last question with no answer in the one before it
    play.stage.click(RERUN);
    play.stage.click("Next");
    play.stage.click("Email");
    play.stage.click("Next");
    play.stage.click("Previous");
    play.stage.click("Email");
    play.stage.click("Chat");
    play.stage.click("Next");
    play.stage.click("Skip");
    assert_eq!(sent(&mut play), ["rerun", "chat", "-"]);
    let start = |_: &Asking, window: &mut gpui::Window, cx: &mut Context<Page<Asking>>| {
        let state = window.use_keyed_state("asks", cx, |window, cx| {
            QuestionnaireState::new(three(), window, cx).start("note")
        });
        Questionnaire::new(&state).into_any_element()
    };
    let held = play.held();
    let mut play = Play::new((560.0, 460.0), held, start);
    assert!(play.stage.has("Submit"));
    play.stage.click(NOTE);
    play.stage.type_text("Tell ada");
    play.stage.keys("enter");
    assert!(play.stage.has(RERUN) && play.stage.has(CHOOSE));
}

fn skipping() {
    let mut play = asking(three, None);
    play.stage.click(PAUSE);
    play.stage.click("Skip");
    assert!(play.stage.has("Email"));
    play.stage.click("Previous");
    // a skipped question is not a problem, and Right passes it
    play.stage.keys("right");
    assert!(play.stage.has("Email") && !play.stage.has(CHOOSE));
    play.stage.click("Skip");
    play.stage.click(NOTE);
    play.stage.type_text("Tell ada");
    play.stage.click("Skip");
    assert_eq!(sent(&mut play), ["-", "-", "-"]);
    // an answer after a skip counts
    play.stage.type_text("no field has the focus");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["-", "-", "-"]);
    play.stage.click(NOTE);
    play.stage.type_text("Tell grace");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["-", "-", "\"Tell grace\""]);
}

fn refused_answer() {
    let why = "The schedule is already off.";
    let mut play = asking(|| vec![action()], None);
    play.set(|held| held.refuses = true);
    play.stage.click(PAUSE);
    play.stage.click("Submit");
    assert!(play.stage.has(why));
    play.stage.click(PAUSE);
    play.stage.click("Submit");
    assert!(play.stage.has(why));
    play.stage.click(LEAVE);
    assert!(!play.stage.has(why));
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["leave"]);
}

fn disabled_choice() {
    let ask = || {
        let choices = [
            QuestionChoice::new("staging", "harbor-staging"),
            QuestionChoice::new("exports", "harbor-exports").disabled(true),
            QuestionChoice::new("archive", "harbor-archive"),
        ];
        vec![Question::new("target", "Where should upload write?").choices(choices)]
    };
    let mut play = asking(ask, Some(QuestionKeys::Letters));
    play.stage.click("harbor-exports");
    play.stage.click("Submit");
    assert!(play.stage.has(CHOOSE));
    play.stage.keys("b enter");
    assert_eq!(sent(&mut play), ["archive"]);
    play.stage.keys("up enter");
    assert_eq!(sent(&mut play), ["staging"]);
}

fn disabled_question() {
    let ask = || {
        let schedule = Question::new("schedule", "Cron schedule").typed("").text("2 * * * *");
        vec![schedule.disabled(true), action().chosen(["pause"]).disabled(true)]
    };
    let mut play = asking(ask, Some(QuestionKeys::Letters));
    assert!(!play.stage.has("Skip"));
    play.stage.click("Next");
    play.stage.click(LEAVE);
    play.stage.keys("a");
    play.stage.click("Submit");
    assert_eq!(sent(&mut play), ["\"2 * * * *\"", "pause"]);
}

fn spoken_words() {
    let mut play = asking(three, None);
    play.stage.heard();
    play.stage.click("Next");
    assert_eq!(play.stage.heard(), [CHOOSE]);
    play.stage.click(RERUN);
    play.stage.click("Next");
    assert_eq!(play.stage.heard(), ["Step 2 of 3"]);
}

fn finger_size() {
    let mut play = asking(three, None);
    play.stage.update(|_, cx| set_phone(Some(true), cx));
    // inside the edge of 1 on each side
    for name in [RERUN, "Skip", "Next"] {
        let size = play.stage.find(name).size;
        assert!(size.height >= px(42.0), "{name} {size:?}");
    }
}

fn no_questions() {
    let mut play = asking(Vec::new, None);
    assert!(!play.stage.has("Submit"));
}

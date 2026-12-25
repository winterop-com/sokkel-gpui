//! Messages and code, whose text comes from someone else.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{Entity, Focusable as _, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    CodeEditor, CodeEditorState, Conversation, ConversationEntry, ConversationHistory, LazyColumn, MarkPlace,
    MarkdownView, SharedDocument, col, probe,
};

use crate::{Test, stage};

pub const TESTS: &[Test] = &[
    (
        "a message nested deep is drawn in a small stack",
        a_message_nested_deep_is_drawn,
    ),
    ("code editor: two edit one document", two_edit_one_document),
    ("code editor: a line is gone to", a_line_is_gone_to),
    (
        "lazy column: a long conversation draws its end alone",
        a_long_conversation_draws_its_end_alone,
    ),
    (
        "conversation history: a title is changed in place",
        a_title_is_changed_in_place,
    ),
    ("code editor: a field fills its room", a_field_fills_its_room),
];

const MAC: bool = cfg!(target_os = "macos");
const UNDO: &str = if MAC { "cmd-z" } else { "ctrl-z" };
const REDO: &str = if MAC { "cmd-shift-z" } else { "ctrl-y" };
const LINE: &str = if MAC { "cmd-alt-g" } else { "ctrl-alt-g" };

/// Two editors of one document, one over the other.
fn a_shared_document(
    text: &'static str,
) -> (
    sokkel_gpui_testkit::Stage,
    Entity<SharedDocument>,
    [Entity<CodeEditorState>; 2],
) {
    let mut made = None;
    let (mut stage, view) = stage(None::<[Entity<CodeEditorState>; 2]>, |states, _, _| {
        let editors = states.iter().flatten().zip(["Pane", "Window"]);
        col().children(editors.map(|(state, name)| {
            CodeEditor::new(state, name)
                .search(true)
                .phrases([("Go to line", "Gå til linje")])
        }))
    });
    stage.update(|window, cx| {
        let doc = cx.new(|_| SharedDocument::new(text));
        let states = [0, 1].map(|_| cx.new(|cx| CodeEditorState::shared(&doc, window, cx)));
        view.update(cx, |view, cx| {
            view.state = Some(states.clone());
            cx.notify();
        });
        made = Some((doc, states));
    });
    stage.settle();
    let (doc, states) = made.expect("made above");
    (stage, doc, states)
}

fn two_edit_one_document() {
    let (mut stage, doc, [pane, window]) = a_shared_document("port: 80\nhost: harbor\n");
    let texts = |stage: &mut sokkel_gpui_testkit::Stage| {
        stage.update(|_, cx| [doc.read(cx).text(), pane.read(cx).text(cx), window.read(cx).text(cx)])
    };
    stage.update(|win, cx| {
        window.update(cx, |state, cx| state.reveal(&MarkPlace::Line(2), win, cx));
        pane.update(cx, |state, cx| state.reveal(&MarkPlace::Line(1), win, cx));
    });
    stage.keys("end");
    let before = stage.update(|_, cx| window.read(cx).selected_range(cx));
    stage.type_text("80");
    assert_eq!(texts(&mut stage), ["port: 8080\nhost: harbor\n"; 3]);
    let after = stage.update(|_, cx| window.read(cx).selected_range(cx));
    assert_eq!(after, before.start + 2..before.end + 2, "its own place moved along");

    // what one typed the other takes back
    stage.update(|win, cx| window.update(cx, |state, cx| win.focus(&state.focus_handle(cx), cx)));
    stage.keys(UNDO);
    assert_eq!(texts(&mut stage), ["port: 80\nhost: harbor\n"; 3]);
    stage.update(|_, cx| assert_eq!(window.read(cx).selected_range(cx), 8..8));
    stage.keys(REDO);
    assert_eq!(texts(&mut stage), ["port: 8080\nhost: harbor\n"; 3]);

    // a place shown leaves the focus where it is
    stage.update(|_, cx| assert!(pane.update(cx, |state, cx| state.show(&MarkPlace::Line(2), cx))));
    stage.update(|win, cx| {
        assert_eq!(pane.read(cx).selected_range(cx), 11..23);
        assert!(window.read(cx).focus_handle(cx).is_focused(win));
    });

    stage.update(|_, cx| doc.update(cx, |doc, cx| doc.set_text("port: 1", cx)));
    stage.keys(UNDO);
    assert_eq!(texts(&mut stage), ["port: 1"; 3]);
}

fn a_line_is_gone_to() {
    let (mut stage, _, [pane, _]) = a_shared_document("one\ntwo\nthree\nfour");
    stage.update(|win, cx| win.focus(&pane.focus_handle(cx), cx));
    stage.keys(LINE);
    assert!(stage.has("Gå til linje"), "the bar in the app's words");
    stage.type_text("3:2");
    stage.keys("enter");
    assert!(!stage.has("Gå til linje"));
    stage.update(|win, cx| {
        assert_eq!(pane.read(cx).selected_range(cx), 10..10);
        assert!(pane.focus_handle(cx).is_focused(win));
    });
    stage.keys(LINE);
    stage.keys("escape");
    assert!(!stage.has("Gå til linje"));
}

fn a_field_fills_its_room() {
    let (mut stage, view) = stage(None::<Entity<CodeEditorState>>, |state, _, _| {
        let fields = state.iter().map(|state| CodeEditor::new(state, "Notes").fill());
        div().h(px(200.0)).children(fields)
    });
    stage.update(|window, cx| {
        let text = "a line\n".repeat(60);
        let state = cx.new(|cx| CodeEditorState::new(text, window, cx));
        view.update(cx, |view, cx| {
            view.state = Some(state);
            cx.notify();
        });
    });
    stage.settle();
    let names = stage.names();
    let (_, field) = names
        .iter()
        .find(|(name, _)| name == "Notes")
        .expect("the field is drawn");
    assert_eq!(field.size.height, px(198.0), "the room between its edges");
}

fn a_message_nested_deep_is_drawn() {
    // the main thread has 8 MB on a Mac and on Linux, and an app has views of its own around the message
    with_less_stack(6, &mut || {
        let deep = [
            "> ".repeat(400) + "harbor",
            "- ".repeat(400) + "juniper",
            "> - ".repeat(200) + "larkspur",
            "<blockquote>".repeat(400) + "nightly-export",
            format!("${}x{}$", "{\\sqrt".repeat(400), "}".repeat(400)),
            "*a **b ".repeat(400),
        ];
        let (mut stage, _) = stage(deep, |deep, _, _| {
            col().children(deep.iter().enumerate().map(|(at, text)| {
                MarkdownView::new(SharedString::from(format!("message-{at}")), text.clone()).allow_html()
            }))
        });
        stage.settle();
    });
}

/// Runs `then` with `megabytes` of the stack already used.
#[inline(never)]
fn with_less_stack(megabytes: usize, then: &mut dyn FnMut()) {
    if megabytes == 0 {
        return then();
    }
    let used = [0u8; 1 << 20];
    std::hint::black_box(&used);
    with_less_stack(megabytes - 1, then);
    std::hint::black_box(&used);
}

fn a_long_conversation_draws_its_end_alone() {
    const ROWS: usize = 300;
    let drawn = Rc::new(RefCell::new(BTreeSet::new()));
    let seen = drawn.clone();
    // how tall the last row is
    let (mut stage, view) = stage(40.0_f32, move |last, _, _| {
        let (last, seen) = (*last, seen.clone());
        let keys = (0..ROWS).map(|nth| nth.to_string().into());
        Conversation::new("talk").child(LazyColumn::new("rows", keys, move |nth, _, _| {
            seen.borrow_mut().insert(nth);
            let height = if nth + 1 == ROWS {
                last
            } else {
                30.0 + (nth % 7) as f32 * 20.0
            };
            div().h(px(height)).child(probe(format!("row {nth}")))
        }))
    });
    stage.settle();
    stage.settle();
    assert!(drawn.borrow().len() < 40, "the rows out of view are not drawn");
    let foot = px(500.0);
    let below = |stage: &mut sokkel_gpui_testkit::Stage| foot - stage.find("row 299").bottom();
    let at_first = below(&mut stage);
    assert!(at_first >= px(0.0) && at_first < px(80.0), "it opens at its end");

    drawn.borrow_mut().clear();
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state = 400.0;
            cx.notify();
        })
    });
    stage.settle();
    assert!(drawn.borrow().len() < 40, "one that grows costs only what is in view");
    assert!(drawn.borrow().contains(&(ROWS - 1)));
}

fn a_title_is_changed_in_place() {
    let (mut stage, view) = stage(SharedString::from("Tides"), |title, _, cx| {
        let view = cx.entity();
        div().w(px(320.0)).h(px(300.0)).child(
            ConversationHistory::new("history", [ConversationEntry::new("one", title.clone(), 0)]).on_rename(
                move |(_, title), _, cx| {
                    view.update(cx, |view, cx| {
                        view.state = title.clone();
                        cx.notify();
                    })
                },
            ),
        )
    });
    let title = |stage: &mut sokkel_gpui_testkit::Stage| stage.update(|_, cx| view.read(cx).state.clone());
    stage.activate();
    stage.click_right("Tides");
    stage.click("Rename");
    stage.type_text("Harbor tides");
    stage.keys("escape");
    assert_eq!(title(&mut stage), "Tides", "Escape puts it back");
    stage.click_right("Tides");
    stage.click("Rename");
    stage.type_text("Harbor tides");
    stage.keys("enter");
    assert_eq!(title(&mut stage), "Harbor tides", "Enter keeps it");
}

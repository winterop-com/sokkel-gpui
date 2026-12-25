//! What an assistant's answer and the code in it do when pressed, dragged over and scrolled.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Entity, Pixels, ScrollHandle, SharedString, div, point, prelude::*, px};
use gpui_base::TextSelection;
use serde_json::json;
use sokkel_gpui::{
    AssistantReply, Button, ChatFile, ChatMessage, CodeEditor, CodeEditorState, ConfirmCard, ConfirmState, DiffView,
    DragData, LinkedText, MarkPlace, MarkdownView, ReplyLayout, ReplyStage, TextLinkVariant, ToolCall, ToolCalls,
    ToolStatus, col, drop_place, probe,
};
use sokkel_gpui_testkit::Stage;

use crate::{Test, stage};

pub const TESTS: &[Test] = &[
    ("assistant reply: its calls open and fold", calls_open_and_fold),
    ("assistant reply: each folds its own calls", each_reply_folds_its_own),
    ("assistant reply: a held change is answered", a_held_change_is_answered),
    (
        "assistant reply: the app's button reads it aloud",
        the_apps_button_reads,
    ),
    (
        "tool calls: a long result is drawn in part",
        a_long_result_is_drawn_in_part,
    ),
    ("tool calls: they open once one fails", they_open_once_one_fails),
    ("diff view: its lines are copied without their signs", a_diff_is_copied),
    (
        "diff view: a selection runs over what is not drawn",
        a_long_diff_is_copied,
    ),
    ("markdown: the heading read is told", the_heading_read_is_told),
    ("markdown: a formula is copied as it is written", a_formula_is_copied),
    (
        "code editor: a place gone to is in the middle",
        a_place_gone_to_is_in_the_middle,
    ),
    (
        "code editor: a place far along its line is in sight",
        a_place_far_along_its_line_is_in_sight,
    ),
    ("linked text: a link out of the app says so", a_link_out_says_so),
    ("chat message: a file is dragged to a place", a_file_is_dragged),
];

type Heard = Rc<RefCell<Vec<&'static str>>>;

fn copied(stage: &mut Stage) -> String {
    stage.update(TextSelection::selected_text)
}

fn calls() -> [ToolCall; 2] {
    [
        ToolCall::new("run", "runs.get")
            .label("Run failed at validate")
            .args(json!({ "job": "nightly-export" }))
            .duration("0.2s"),
        ToolCall::new("log", "runs.log").result("37 rows rejected"),
    ]
}

fn calls_open_and_fold() {
    for layout in [ReplyLayout::Card, ReplyLayout::Steps] {
        let (mut stage, _) = stage((), move |_, _, _| {
            AssistantReply::new("reply", "It failed.").layout(layout).calls(calls())
        });
        let line = "Run failed at validate 0.2s";
        assert!(!stage.has(line));
        stage.click("Done · 2 tools");
        assert!(stage.has(line) && stage.has("runs.log()"));
        assert!(!stage.has("Copy Arguments"), "{:?}", stage.names());
        let before = stage.find("runs.log()").top();
        stage.click(line);
        assert!(stage.find("runs.log()").top() > before + px(20.0), "its arguments open");
        stage.click(line);
        assert_eq!(stage.find("runs.log()").top(), before);
        stage.click("Done · 2 tools");
        assert!(!stage.has(line));
    }
}

fn each_reply_folds_its_own() {
    let (mut stage, _) = stage((), |_, _, _| {
        let failed = ToolCall::new("log", "runs.log").status(ToolStatus::Failed);
        col()
            .child(AssistantReply::new("one", "").calls([failed]).summary("One"))
            .child(AssistantReply::new("two", "").calls(calls()).summary("Two"))
    });
    assert!(
        !stage.has("Run failed at validate 0.2s"),
        "the other's failure opens nothing here"
    );
    stage.click("Two");
    stage.click("One");
    assert!(stage.has("Run failed at validate 0.2s"));
}

fn a_held_change_is_answered() {
    let heard = Heard::default();
    let hears = heard.clone();
    let (mut stage, view) = stage(
        (ConfirmState::Pending, ReplyStage::Done),
        move |(state, reply), _, _| {
            let tell = |what: &'static str| {
                let heard = hears.clone();
                move |_: &gpui::ClickEvent, _: &mut gpui::Window, _: &mut gpui::App| heard.borrow_mut().push(what)
            };
            let change = ConfirmCard::new("change", "Save nightly-export", "jobs.update")
                .args(json!({ "job": "nightly-export" }))
                .state(*state)
                .on_approve(tell("approve"))
                .on_deny(tell("deny"));
            AssistantReply::new("reply", "It failed.")
                .stage(*reply)
                .held(change)
                .on_retry(tell("retry"))
        },
    );
    stage.click("Try again");
    assert!(heard.borrow().is_empty(), "it waits with the change");
    stage.click("Deny");
    stage.click("Approve");
    assert_eq!(*heard.borrow(), ["deny", "approve"]);
    assert!(stage.has("Approve"), "the app says what became of it");
    stage.heard();
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state.0 = ConfirmState::Approved;
            cx.notify();
        })
    });
    assert!(!stage.has("Approve") && !stage.has("Deny"));
    assert_eq!(stage.heard(), ["Approved"]);
    stage.click("Try again");
    assert_eq!(heard.borrow().last(), Some(&"retry"));
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state = (ConfirmState::Pending, ReplyStage::Streaming);
            cx.notify();
        })
    });
    assert!(!stage.has("Approve"), "nothing is asked before the answer is written");
}

fn the_apps_button_reads() {
    let heard = Heard::default();
    let hears = heard.clone();
    let (mut stage, _) = stage((), move |_, _, _| {
        let heard = hears.clone();
        let button = Button::new("speak", "Read aloud").on_click(move |_, _, _| heard.borrow_mut().push("read"));
        AssistantReply::new("reply", "Two jobs failed.").speak(button)
    });
    assert!(stage.find("Read aloud").left() > stage.find("Copy").right());
    stage.click("Read aloud");
    assert_eq!(*heard.borrow(), ["read"]);
}

fn a_long_result_is_drawn_in_part() {
    let (mut stage, _) = stage((), |_, _, _| {
        let call = ToolCall::new("log", "runs.log").result("row rejected\n".repeat(200_000));
        let list = col().child(ToolCalls::new("calls", [call])).child(probe("under"));
        div().id("area").size_full().overflow_y_scroll().child(list)
    });
    stage.click("runs.log()");
    assert!(stage.find("under").top() < px(12_000.0));
}

fn they_open_once_one_fails() {
    let (mut stage, view) = stage(ToolStatus::Running, |status, _, _| {
        let call = ToolCall::new("log", "runs.log").status(*status);
        ToolCalls::new("calls", [call]).summary(Some("Reading the log".into()))
    });
    assert!(!stage.has("runs.log()"));
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state = ToolStatus::Failed;
            cx.notify();
        })
    });
    stage.settle();
    assert!(stage.has("runs.log()"));
    stage.click("Reading the log");
    assert!(!stage.has("runs.log()"), "and fold again when asked to");
}

fn a_diff_is_copied() {
    let (mut stage, _) = stage((), |_, _, _| {
        DiffView::new(
            "diff",
            "job: tides\n\nretries: 2\nend",
            "job: tides\n\n\tretries: 3\nend",
        )
    });
    stage.drag(point(px(2.0), px(2.0)), point(px(590.0), px(490.0)));
    let words = copied(&mut stage);
    assert_eq!(words, "job: tides\n\nretries: 2\n\tretries: 3\nend");
}

fn a_long_diff_is_copied() {
    let before: String = (0..2_000).map(|nth| format!("line {nth}\n")).collect();
    let after = before.replace("line 900\n", "line nine hundred\n");
    let scroll = ScrollHandle::new();
    let scrolls = scroll.clone();
    let (mut stage, _) = stage((), move |_, _, _| {
        let diff = DiffView::new("diff", before.clone(), after.clone());
        div()
            .id("area")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scrolls)
            .child(diff)
    });
    stage.settle();
    stage.drag(point(px(60.0), px(2.0)), point(px(590.0), px(490.0)));
    let words = copied(&mut stage);
    assert!(words.contains("line 900\nline nine hundred\n"), "{words:?}");
    assert!(!words.contains('+') && !words.contains("unchanged"), "{words:?}");
}

/// A text in an area that scrolls, and the headings told of it.
fn a_read_page(text: String) -> (Stage, ScrollHandle, Rc<RefCell<Vec<SharedString>>>) {
    let (scroll, told) = (ScrollHandle::new(), Rc::<RefCell<Vec<SharedString>>>::default());
    let (scrolls, tells) = (scroll.clone(), told.clone());
    let (mut stage, _) = stage((), move |_, _, _| {
        let tells = tells.clone();
        let page = MarkdownView::new("page", text.clone())
            .scrolls(&scrolls)
            .on_active_heading(2, move |active, _, _| tells.borrow_mut().push(active.clone()));
        div()
            .id("area")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scrolls)
            .child(page)
    });
    stage.settle();
    (stage, scroll, told)
}

fn the_heading_read_is_told() {
    let words = "The tide turns twice a day.\n\n".repeat(20);
    for count in [6, 300] {
        let parts = (0..count).map(|nth| format!("## Harbor {nth}\n\n{words}### Quay {nth}\n\n"));
        let (mut stage, scroll, told) = a_read_page(parts.collect());
        assert_eq!(told.borrow().last().map(|id| id.as_ref()), Some("harbor-0"));
        let to = |stage: &mut Stage, down: Pixels| {
            stage.update(|window, _| {
                scroll.set_offset(point(px(0.0), -down));
                window.refresh();
            });
            stage.settle();
            told.borrow().last().cloned()
        };
        let far = to(&mut stage, px(2_500.0));
        let far = far.expect("a heading is told");
        assert!(["harbor-2", "harbor-3", "harbor-4"].contains(&far.as_ref()), "{far}");
        let before = told.borrow().len();
        to(&mut stage, px(2_502.0));
        assert_eq!(told.borrow().len(), before, "told once as it changes");
        let last = to(&mut stage, px(10_000_000.0));
        assert_eq!(last, Some(format!("harbor-{}", count - 1).into()));
        assert_eq!(to(&mut stage, px(0.0)), Some("harbor-0".into()));
    }
}

fn a_formula_is_copied() {
    let (mut stage, _) = stage((), |_, _, _| {
        MarkdownView::new("page", "Before it\n\n$$\n\\frac{a}{b}\n$$\n\nAfter it")
    });
    stage.drag(point(px(1.0), px(2.0)), point(px(590.0), px(490.0)));
    let words = copied(&mut stage);
    assert!(
        words.starts_with("Before it\n") && words.ends_with("After it"),
        "{words:?}"
    );
    assert!(words.contains("\\frac{a}{b}"), "{words:?}");
}

fn a_place_gone_to_is_in_the_middle() {
    let (mut stage, view) = stage(None::<Entity<CodeEditorState>>, |state, _, _| {
        let field = state
            .iter()
            .map(|state| CodeEditor::new(state, "Steps").fill().search(true));
        div().h(px(400.0)).children(field)
    });
    let state = stage.update(|window, cx| {
        let text: String = (1..=300).map(|nth| format!("step {nth}\n")).collect();
        let state = cx.new(|cx| CodeEditorState::new(text, window, cx));
        // before it was ever drawn
        state.update(cx, |state, cx| state.show(&MarkPlace::Line(150), cx));
        view.update(cx, |view, cx| {
            view.state = Some(state.clone());
            cx.notify();
        });
        state
    });
    stage.settle();
    let caret = |stage: &mut Stage, x: f32, y: f32| {
        stage.press_at(point(px(x), px(y)), 1);
        stage.update(|_, cx| {
            let state = state.read(cx);
            let at = state.selected_range(cx).start;
            state.text(cx)[..at].matches('\n').count() + 1
        })
    };
    assert!((149..=151).contains(&caret(&mut stage, 200.0, 200.0)));
    for (line, y, stands) in [(220, 200.0, 219..=221), (3, 10.0, 1..=1)] {
        stage.update(|_, cx| state.update(cx, |state, cx| assert!(state.show(&MarkPlace::Line(line), cx))));
        stage.settle();
        let at = caret(&mut stage, 200.0, y);
        assert!(stands.contains(&at), "line {line}: {at} at {y}");
    }
}

fn a_place_far_along_its_line_is_in_sight() {
    let long = "word ".repeat(200);
    let text = format!("{}{long}\n{}", "short\n".repeat(149), "short\n".repeat(150));
    let first = 149 * 6;
    let (mut stage, view) = stage(None::<Entity<CodeEditorState>>, |state, _, _| {
        let field = state.iter().map(|state| CodeEditor::new(state, "Words").fill());
        div().h(px(400.0)).children(field)
    });
    let state = stage.update(|window, cx| {
        let state = cx.new(|cx| CodeEditorState::new(text, window, cx));
        view.update(cx, |view, cx| {
            view.state = Some(state.clone());
            cx.notify();
        });
        state
    });
    stage.settle();
    let go = |stage: &mut Stage, place: MarkPlace| {
        stage.update(|_, cx| state.update(cx, |state, cx| assert!(state.show(&place, cx))));
        stage.settle();
        stage.press_at(point(px(300.0), px(200.0)), 1);
        stage.update(|_, cx| state.read(cx).selected_range(cx).start)
    };
    let place = first + 700;
    let seen = go(&mut stage, MarkPlace::Range(place..place + 4));
    assert!(seen.abs_diff(place) < 80, "{} along", seen - first);
    // a line that does not fit is shown from its start
    let seen = go(&mut stage, MarkPlace::Line(150));
    assert!((first..first + 60).contains(&seen), "{seen}");
}

fn a_link_out_says_so() {
    let (mut stage, _) = stage((), |_, _, _| {
        LinkedText::new("words")
            .text("As ")
            .external(
                TextLinkVariant::Inline,
                "the guide",
                "https://records.example.org/guide",
            )
            .text(" says.")
    });
    assert!(stage.has("the guide (opens in a new tab)"), "{:?}", stage.names());
}

fn a_file_is_dragged() {
    let (mut stage, view) = stage(Vec::<SharedString>::new(), |_, _, cx| {
        let shelf = div()
            .id("shelf")
            .relative()
            .w(px(500.0))
            .h(px(100.0))
            .child(drop_place("Shelf", |data| data.kind == "file"))
            .on_drop(cx.listener(|held, data: &DragData, _, _| held.state.push(data.id.clone())));
        let files = ["rows", "note"].map(|id| {
            let file = ChatFile::new(id, format!("{id}.csv")).path(PathBuf::from("/files").join(id));
            match id {
                "rows" => file.drag(DragData::new("file", id, format!("{id}.csv"))),
                _ => file,
            }
        });
        let message = ChatMessage::new("one", "ada", "09:00", MarkdownView::new("text", "The rows.")).files(files);
        col().child(message).child(shelf.child(probe("shelf")))
    });
    let dropped = |stage: &mut Stage| stage.update(|_, cx| view.read(cx).state.len());
    assert!(!stage.has("Drag note.csv"), "no place here takes it");
    let to = stage.find("shelf").center();
    let from = stage.find("Drag rows.csv").center();
    stage.drag(from - point(px(60.0), px(0.0)), to);
    assert_eq!(dropped(&mut stage), 1, "by the card");
    stage.drag(from, to);
    assert_eq!(dropped(&mut stage), 2, "by its grip");
    stage.press_at(point(px(5.0), px(495.0)), 1);
    for _ in 0..12 {
        stage.keys("tab space");
        if stage.update(|_, cx| cx.has_active_drag()) {
            break;
        }
    }
    assert!(stage.update(|_, cx| cx.has_active_drag()), "the keys come to its grip");
    stage.keys("down enter");
    assert_eq!(dropped(&mut stage), 3, "by the keys");
}

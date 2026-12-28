//! Messages and code, whose text comes from someone else.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;

use gpui::{
    Entity, Focusable as _, Font, FontStyle, FontWeight, Modifiers, ScrollHandle, SharedString, TextRun, div, font,
    point, prelude::*, px,
};
use gpui_base::TextSelection;
use sokkel_gpui::{
    CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage, Conversation, ConversationEntry, ConversationHistory,
    LazyColumn, MarkPlace, MarkdownNote, MarkdownView, SharedDocument, col, probe,
};

use crate::{Held, Test, stage};

pub const TESTS: &[Test] = &[
    (
        "a message nested deep is drawn in a small stack",
        a_message_nested_deep_is_drawn,
    ),
    ("the link back from a note is named by the app", note_back_named),
    ("code editor: two edit one document", two_edit_one_document),
    ("code editor: a line is gone to", a_line_is_gone_to),
    (
        "code editor: words in a weight of their own stay under the pointer",
        words_in_a_weight_stay_under_the_pointer,
    ),
    (
        "code editor: a link is followed with the key held, and shows it",
        a_link_is_followed_with_the_key_held,
    ),
    (
        "lazy column: a long conversation draws its end alone",
        a_long_conversation_draws_its_end_alone,
    ),
    (
        "markdown: a long page draws what is in sight alone",
        a_long_page_draws_what_is_in_sight_alone,
    ),
    (
        "markdown: a long page is opened at a place far down",
        a_long_page_is_opened_far_down,
    ),
    (
        "markdown: a selection runs over what is not drawn",
        a_selection_runs_over_what_is_not_drawn,
    ),
    (
        "markdown: a long page keeps what a reader did to it",
        a_long_page_keeps_what_a_reader_did,
    ),
    (
        "markdown: a text that grows long goes on as it was",
        a_text_that_grows_long_goes_on,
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

fn words_in_a_weight_stay_under_the_pointer() {
    // the same letters as Markdown and plain, on lines that wrap
    let words = "# A harbor **strong as stone** and *soft as sand* where the crane stands by the quay until noon";
    let text = format!("{words}\n\n**{words}**\n");
    let places = |language: CodeLanguage| {
        let text = text.clone();
        let (mut stage, view) = stage(None::<Entity<CodeEditorState>>, move |state, _, _| {
            let editor = state
                .as_ref()
                .map(|state| CodeEditor::new(state, "Note").language(language).wrap(true));
            div().w(px(360.0)).children(editor)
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
        let mut places = Vec::new();
        for y in 0..8 {
            for x in 0..6 {
                stage.press_at(point(px(70.0 + x as f32 * 50.0), px(16.0 + y as f32 * 20.0)), 1);
                places.push(stage.update(|_, cx| state.read(cx).selected_range(cx)));
            }
        }
        places
    };
    let plain = places(CodeLanguage::Text);
    assert!(plain.iter().any(|at| at.start > words.len() + 60), "{plain:?}");
    assert_eq!(places(CodeLanguage::Markdown), plain);

    // and they are drawn in a cut of their own, each as wide as the others
    let (mut stage, _) = stage((), |_, _, _| div());
    let shaped = stage.update(|window, _| {
        [400.0, 500.0, 600.0].map(|weight| {
            [FontStyle::Normal, FontStyle::Italic].map(|style| {
                let font = Font {
                    weight: FontWeight(weight),
                    style,
                    ..font("Sokkel Mono All")
                };
                let run = TextRun {
                    len: words.len(),
                    font,
                    ..Default::default()
                };
                let line = window.text_system().shape_line(words.into(), px(13.0), &[run], None);
                (line.width(), line.runs[0].font_id)
            })
        })
    });
    let shaped = shaped.concat();
    assert!(shaped.iter().all(|(width, _)| *width == shaped[0].0), "{shaped:?}");
    let faces: HashSet<_> = shaped.iter().map(|(_, face)| *face).collect();
    assert_eq!(faces.len(), 6);
}

fn a_link_is_followed_with_the_key_held() {
    let heard = |text: String, language: CodeLanguage, links: bool| {
        let (mut stage, view) = stage(None::<Entity<CodeEditorState>>, move |state, _, _| {
            let editor = state.as_ref().map(|state| {
                let editor = CodeEditor::new(state, "Note").language(language).line_numbers(false);
                let editor = if links { editor.links(Vec::new()) } else { editor };
                editor.max_height(px(200.0))
            });
            div().w(px(480.0)).children(editor)
        });
        let followed = Rc::new(RefCell::new(Vec::new()));
        stage.update(|window, cx| {
            let state = cx.new(|cx| CodeEditorState::new(text, window, cx));
            let followed = followed.clone();
            cx.subscribe(&state, move |_, event, _| {
                if let CodeEditorEvent::Follow(link) = event {
                    followed.borrow_mut().push(link.clone());
                }
            })
            .detach();
            view.update(cx, |view, cx| {
                view.state = Some(state);
                cx.notify();
            });
        });
        stage.settle();
        let note = stage.find("Note");
        let on = note.origin + point(px(60.0), px(18.0));
        let below = note.origin + point(px(60.0), px(38.0));
        let held = stage.update(|_, cx| Modifiers::secondary_key(cx));

        // the editor does not have the focus: only the pointer reports the key
        let mut shows = |at, held| {
            stage.move_with(at, held);
            stage.settle();
            stage.has("follow the link")
        };
        let shown = [
            shows(on, Modifiers::default()),
            shows(on, held),
            shows(below, held),
            shows(on, held),
            shows(on, Modifiers::default()),
        ];
        stage.press_at(on, 1);
        assert!(followed.borrow().is_empty(), "a plain press follows nothing");
        stage.press_with(below, held);
        assert!(followed.borrow().is_empty(), "there is no link");
        stage.press_with(on, held);
        let followed = followed.borrow().clone();
        (shown, followed)
    };
    let text = "[[Nightly export#Steps|the export]]\nno link in this line";
    let link = MarkdownNote {
        note: "Nightly export".into(),
        heading: Some("Steps".into()),
    };
    let (shown, followed) = heard(text.into(), CodeLanguage::Markdown, true);
    assert_eq!(shown, [false, true, false, true, false]);
    assert_eq!(followed, [link]);

    let long = format!("{text}\n{}", "a line\n".repeat(150_000));
    for (text, language, links) in [
        (text.to_owned(), CodeLanguage::Markdown, false),
        (text.to_owned(), CodeLanguage::Text, true),
        (long, CodeLanguage::Markdown, true),
    ] {
        assert_eq!(
            heard(text, language, links),
            ([false; 5], Vec::new()),
            "{language:?}, {links}"
        );
    }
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

/// A page in an area that scrolls, `tall` high.
struct Page {
    text: SharedString,
    scroll: ScrollHandle,
    line: Option<usize>,
    reveal: Option<SharedString>,
    parts: usize,
    /// Whether the page is told what scrolls it.
    told: bool,
}

type PageStage = (sokkel_gpui_testkit::Stage, Entity<Held<Page>>);

/// So many harbors, each a heading, its words, a list and a part named by its number.
fn harbors(count: usize) -> String {
    (0..count)
        .map(|nth| {
            let words = "The tide turns twice a day. ".repeat(nth % 9 + 1);
            format!("## Harbor {nth}\n\nWords {nth}. {words}\n\n- quay {nth}\n- crane {nth}\n\n<!-- part:{nth} -->\n\n")
        })
        .collect()
}

fn a_page(text: String, parts: usize) -> PageStage {
    let page = Page {
        text: text.into(),
        scroll: ScrollHandle::new(),
        line: None,
        reveal: None,
        parts,
        told: true,
    };
    let (mut stage, view) = stage(page, |page, _, _| {
        let mut view = MarkdownView::new("page", page.text.clone())
            .line(page.line)
            .reveal(page.reveal.clone());
        if page.told {
            view = view.scrolls(&page.scroll);
        }
        for nth in 0..page.parts {
            view = view.part(nth.to_string(), move |_, _| {
                div().h(px(10.0)).child(probe(format!("part {nth}")))
            });
        }
        let area = div().id("area").size_full().overflow_y_scroll();
        area.track_scroll(&page.scroll).child(view)
    });
    stage.settle();
    (stage, view)
}

fn parts(stage: &mut sokkel_gpui_testkit::Stage) -> Vec<usize> {
    let names = stage.names().into_iter();
    names
        .filter_map(|(name, _)| name.strip_prefix("part ")?.parse().ok())
        .collect()
}

fn change(stage: &mut sokkel_gpui_testkit::Stage, view: &Entity<Held<Page>>, change: impl FnOnce(&mut Page)) {
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            change(&mut view.state);
            cx.notify();
        })
    });
}

fn a_long_page_draws_what_is_in_sight_alone() {
    let (mut stage, view) = a_page(harbors(400), 400);
    assert!(parts(&mut stage).starts_with(&[0]));
    for told in [true, false] {
        change(&mut stage, &view, |page| page.told = told);
        for down in [900.0, 9_000.0, 20_000.0, 8_950.0, 0.0] {
            change(&mut stage, &view, |page| {
                page.scroll.set_offset(point(px(0.0), px(-down)))
            });
            stage.settle();
            let drawn = parts(&mut stage);
            assert!((2..20).contains(&drawn.len()), "{down}: {drawn:?}");
            assert!(drawn.windows(2).all(|pair| pair[0] + 1 == pair[1]), "{drawn:?}");
        }
    }
    // a page with nothing to scroll it is cut by the window
    let (mut stage, _) = crate::stage((), |_, _, _| {
        MarkdownView::new("page", harbors(400)).part("3", |_, _| div().h(px(10.0)).child(probe("part 3")))
    });
    stage.settle();
    assert!(stage.has("part 3"));
}

fn a_long_page_is_opened_far_down() {
    let (mut stage, view) = a_page(harbors(400), 400);
    let near_top = |stage: &mut sokkel_gpui_testkit::Stage, nth: usize| {
        let at = stage.find(&format!("part {nth}"));
        assert!(at.top() > px(0.0) && at.bottom() <= px(500.0), "{nth} at {at:?}");
        at
    };
    change(&mut stage, &view, |page| page.reveal = Some("Harbor 311".into()));
    stage.settle();
    let at = near_top(&mut stage, 311);
    // what is above settles as it is scrolled into sight, and the text goes only as far as it is moved
    for step in 1..60 {
        change(&mut stage, &view, |page| {
            let offset = page.scroll.offset();
            page.scroll.set_offset(offset + point(px(0.0), px(4.0)));
        });
        if let Some((_, now)) = stage.names().into_iter().find(|(name, _)| name == "part 311") {
            let moved = now.top() - at.top() - px(4.0 * step as f32);
            assert!(moved.abs() < px(1.0), "step {step}: {moved:?}");
        }
    }
    // the line of the last harbor's heading
    change(&mut stage, &view, |page| page.line = Some(399 * 9 + 1));
    stage.settle();
    near_top(&mut stage, 399);
    change(&mut stage, &view, |page| page.reveal = Some("harbor-20".into()));
    stage.settle();
    near_top(&mut stage, 20);
}

fn a_selection_runs_over_what_is_not_drawn() {
    let (mut stage, view) = a_page(harbors(400), 400);
    let copied = |stage: &mut sokkel_gpui_testkit::Stage| stage.update(TextSelection::selected_text);
    // on the first heading
    stage.press_at(point(px(30.0), px(12.0)), 1);
    change(&mut stage, &view, |page| page.reveal = Some("Harbor 200".into()));
    stage.settle();
    assert!(!parts(&mut stage).contains(&1));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    let last = stage.find("part 200").origin;
    stage.press_with(last + point(px(40.0), px(-22.0)), shift);
    let words = copied(&mut stage);
    for has in [
        "quay 0",
        "Harbor 1\n",
        "Words 100.",
        "crane 150\nHarbor 151",
        "Words 200.",
    ] {
        assert!(
            words.contains(has),
            "no {has:?} in {:?}",
            &words[..200.min(words.len())]
        );
    }
    assert!(!words.contains("Harbor 201"));
    // and stays when both its ends are out of sight
    change(&mut stage, &view, |page| page.reveal = Some("Harbor 90".into()));
    stage.settle();
    assert_eq!(copied(&mut stage), words);
}

fn a_long_page_keeps_what_a_reader_did() {
    let wide = format!(
        "| {0} | {0} | [the plan](#plan) |\n|:--|:--|:--|\n| 1 | 2 | 3 |",
        "quay".repeat(15)
    );
    let text = format!("> [!note]- Tides\n> Slack water at noon.\n\n{wide}\n\n{}", harbors(200));
    let (mut stage, view) = a_page(text, 200);
    let first = stage.find("part 0").top();
    stage.click("Tides");
    let open = stage.find("part 0").top();
    assert!(open > first + px(10.0), "it opens");
    let plan = |stage: &mut sokkel_gpui_testkit::Stage| stage.find("the plan").left();
    let (before, at) = (plan(&mut stage), stage.find("the plan").center().y);
    stage.scroll(point(px(300.0), at), point(px(-150.0), px(0.0)), Modifiers::default());
    let scrolled = plan(&mut stage);
    assert!(scrolled < before, "the table is moved sideways");
    for (name, to) in [("Harbor 150", 150), ("Harbor 0", 0)] {
        change(&mut stage, &view, |page| page.reveal = Some(name.into()));
        stage.settle();
        assert!(parts(&mut stage).contains(&to));
    }
    change(&mut stage, &view, |page| {
        page.scroll.set_offset(point(px(0.0), px(0.0)))
    });
    stage.settle();
    assert_eq!(stage.find("part 0").top(), open, "and stays open");
    assert_eq!(plan(&mut stage), scrolled);
}

fn a_text_that_grows_long_goes_on() {
    let (mut stage, view) = a_page(harbors(15), 30);
    change(&mut stage, &view, |page| {
        page.scroll.set_offset(point(px(0.0), px(-700.0)))
    });
    stage.settle();
    let shown = parts(&mut stage);
    assert_eq!(shown.len(), 15, "a short text is drawn whole");
    let at = stage.find("part 6");
    for count in 16..=30 {
        change(&mut stage, &view, |page| page.text = harbors(count).into());
        assert_eq!(stage.find("part 6"), at, "{count} harbors");
    }
    stage.settle();
    assert!(parts(&mut stage).len() < 20);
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

fn note_back_named() {
    let (mut stage, _) = stage((), |_, _, _| {
        MarkdownView::new("page", "The pier[^a] is new.\n\n[^a]: Since May.")
            .back_name(|number| format!("Tilbake til {number}").into())
    });
    stage.settle();
    assert!(stage.has("Tilbake til 1"), "{:?}", stage.names());
}

use std::sync::Arc;

use gpui::{App, Entity, Image, ImageFormat, IntoElement, Pixels, Window, div, point, prelude::*, px};
use sokkel_gpui::mentions::MentionPerson;
use sokkel_gpui::{
    ButtonVariant, Composer, ComposerAttachment, ComposerContext, ComposerLayout, ComposerMentions, ComposerState,
    ControlSize, Dictation, DictationProblem, EmojiPicker, IconButton, MessageComposer, MessageComposerAction,
    MessageComposerMode, MessageSchedule, Select, SelectOption, Slider, TextExt, TextRole, col, icons, row, tokens,
};

use crate::{Story, still};

const PIER: &str = include_str!("fixtures/pier-at-dusk.svg");
/// Files on the disk, to drop on a composer.
const ROWS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/stories/chat/fixtures/failed-rows.csv");
const PICTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/stories/chat/fixtures/pier-at-dusk.svg"
);

pub(super) fn pier() -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, PIER.as_bytes().to_vec()))
}

/// A composer's text named `id`, starting with `text`.
fn draft(id: &'static str, text: &'static str, window: &mut Window, cx: &mut App) -> Entity<ComposerState> {
    window.use_keyed_state(id, cx, |window, cx| {
        let mut state = ComposerState::new(window, cx);
        state.set_text(text, window, cx);
        state
    })
}

fn people() -> Vec<MentionPerson> {
    vec![
        MentionPerson::new("ada", "Ada Berg").detail("Owns nightly-export"),
        MentionPerson::new("grace", "Grace Lind").detail("On call this week"),
        MentionPerson::new("linus", "Linus Dahl"),
        MentionPerson::new("margaret", "Margaret Holm").detail("harbor"),
    ]
}

fn model(id: &'static str) -> impl IntoElement {
    let models = [
        SelectOption::new("large", "Tern Large"),
        SelectOption::new("small", "Tern Small"),
    ];
    Select::new(id, "Model", models)
        .value(gpui::SharedString::from("large"))
        .quiet()
        .size(ControlSize::Sm)
}

/// A stand-in for the app's own player.
pub(super) fn player(id: &'static str) -> impl IntoElement {
    row()
        .gap(px(8.0))
        .child(
            IconButton::new((id, 0usize), icons::PLAY.filled(), "Play")
                .variant(ButtonVariant::Default)
                .size(ControlSize::Sm),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Slider::new(id, "Seek").value(12.0).max(42.0)),
        )
}

fn shown(
    caption: &'static str,
    wide: Pixels,
    composer: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let t = tokens(window, cx);
    col()
        .gap(px(6.0))
        .child(
            div()
                .text_role(&t, TextRole::Help)
                .text_color(t.color("muted-foreground"))
                .child(caption),
        )
        .child(div().w(wide).max_w_full().child(composer))
}

fn inline(id: &'static str, text: &'static str, window: &mut Window, cx: &mut App) -> Composer {
    let state = draft(id, text, window, cx);
    let sent = state.clone();
    Composer::new(&state)
        .layout(ComposerLayout::Inline)
        .placeholder("Ask about a run")
        .on_attach(|_, _, _| {})
        .on_send(move |_, window, cx| sent.update(cx, |state, cx| state.clear(window, cx)))
}

fn level(at: usize) -> f32 {
    let at = at as f32;
    ((at * 0.9).sin() * (at * 0.23).cos()).abs()
}

fn reply(id: &'static str, text: &'static str, window: &mut Window, cx: &mut App) -> MessageComposer {
    let state = draft(id, text, window, cx);
    let sent = state.clone();
    MessageComposer::new(&state)
        .placeholder("Message #harbor-ops")
        .hold_files()
        .emoji(EmojiPicker::new("emoji").recent(["\u{1f44d}", "\u{1f389}", "\u{2705}"]))
        .mentions(ComposerMentions::new(people()))
        .on_send(move |_, window, cx| sent.update(cx, |state, cx| state.clear(window, cx)))
}

fn times() -> Vec<MessageSchedule> {
    vec![
        MessageSchedule::new("today", "Later today").detail("16:00"),
        MessageSchedule::new("tomorrow", "Tomorrow").detail("09:00"),
        MessageSchedule::new("monday", "Monday").detail("09:00"),
    ]
}

const DRAFT: &str = "**validate** now reads amounts with the `nb-NO` locale. Of the 37 rows it rejected last night:\n- 35 pass with a decimal comma\n- 2 still carry `n/a` and need a fix at the source";

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Composer", "Layouts", (640.0, 660.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let pill = inline("pill", "", window, cx).tool(model("pill-model"));
                let long = "Explain why nightly-export failed last night, which rows it stopped at, what changed in the supplier feed on October 14, and where the fix belongs.";
                let open = inline("open", long, window, cx)
                    .tool(model("open-model"))
                    .busy(true)
                    .on_stop(|_, _, _| {});
                let state = draft("about", "Move these an hour later", window, cx);
                let about = Composer::new(&state)
                    .context([
                        ComposerContext::new("nightly", "nightly-export").icon(icons::CALENDAR),
                        ComposerContext::new("sync", "sync-inventory"),
                    ])
                    .on_remove_context(|_, _, _| {})
                    .on_attach(|_, _, _| {})
                    .tool(model("about-model"))
                    .tool(
                        IconButton::new("search", icons::GLOBE, "Search the web")
                            .size(ControlSize::Sm)
                            .pressed(true),
                    )
                    .note("Changes apply to the harbor project only.")
                    .on_send(|_, _, _| {});
                let state = draft("shut", "", window, cx);
                let shut = Composer::new(&state)
                    .placeholder("Choose two models first")
                    .on_attach(|_, _, _| {})
                    .disabled(true);
                col()
                    .gap(px(20.0))
                    .child(shown("Inline, one line", wide, pill, window, cx))
                    .child(shown("Inline, opened by a long text, busy", wide, open, window, cx))
                    .child(shown("Stacked, with context, tools and a note", wide, about, window, cx))
                    .child(shown("Disabled", wide, shut, window, cx))
            })
        })
        .act("focused", |s| s.press_at(point(px(200.0), px(63.0)), 1))
        .act("typed", |s| {
            s.activate();
            s.press_at(point(px(200.0), px(63.0)), 1);
            s.type_text("Why did it fail?");
        })
        .act("opened", |s| {
            s.press_at(point(px(200.0), px(63.0)), 1);
            s.type_text("Why did it fail?");
            s.keys("shift-enter");
            s.type_text("And which rows?");
        })
        .act("keyboard", |s| {
            s.press_at(point(px(200.0), px(63.0)), 1);
            s.keys("tab");
        }),
        Story::new("Composer", "Files", (640.0, 560.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let state = draft("kinds", "What changed on the pier since last week?", window, cx);
                let kinds = Composer::new(&state)
                    .attachments([
                        ComposerAttachment::new("picture", "pier-at-dusk.png").image(pier()),
                        ComposerAttachment::new("video", "pier-walk.mp4").video(Some(pier().into()), |_, _| {
                            div().w_full().h(px(360.0)).child(gpui::img(pier()).size_full())
                        }),
                        ComposerAttachment::new("rows", "failed-rows.csv").detail("CSV, 37 lines"),
                        ComposerAttachment::new("note", "standup-note.m4a").audio(player("note")),
                    ])
                    .on_attach(|_, _, _| {})
                    .on_remove(|_, _, _| {})
                    .on_send(|_, _, _| {});
                let state = draft("uploads", "Compare these with last night's run", window, cx);
                let uploads = Composer::new(&state)
                    .attachments([
                        ComposerAttachment::new("picture", "pier-at-dusk.png")
                            .image(pier())
                            .uploading(Some(0.3)),
                        ComposerAttachment::new("rows", "sync-inventory-rows.csv").uploading(Some(0.64)),
                        ComposerAttachment::new("feed", "supplier-feed-of-the-whole-autumn.json").uploading(None),
                    ])
                    .on_attach(|_, _, _| {})
                    .on_cancel(|_, _, _| {})
                    .on_send(|_, _, _| {});
                col()
                    .gap(px(20.0))
                    .child(shown("By kind", wide, kinds, window, cx))
                    .child(shown("Uploading", wide, uploads, window, cx))
            })
        })
        .act("remove", |s| s.hover("Remove failed-rows.csv"))
        .act("over", |s| s.hold_files(&[ROWS], point(px(300.0), px(150.0))))
        .act("video", |s| s.click("Play pier-walk.mp4"))
        .act("keyboard", |s| {
            s.press_at(point(px(400.0), px(150.0)), 1);
            s.keys("shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab");
        }),
        Story::new("Composer", "Dictation", (640.0, 830.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let made = |id: &'static str, text, now: Dictation, window: &mut Window, cx: &mut App| {
                    let state = draft(id, text, window, cx);
                    Composer::new(&state)
                        .dictation(now, |_, _, _| {})
                        .on_attach(|_, _, _| {})
                        .on_send(|_, _, _| {})
                };
                let ready = made("ready", "Why did nightly-export fail?", Dictation::Idle, window, cx);
                let words = Dictation::Recording {
                    seconds: 7.0,
                    heard: Some("so tell me which of the rows were left out of the export and which rows did sync-inventory stop at last night".into()),
                    levels: Vec::new(),
                };
                let words = made("words", "", words, window, cx);
                let voice = Dictation::Recording {
                    seconds: 63.4,
                    heard: None,
                    levels: (0..64).map(level).collect(),
                };
                let voice = made("voice", "", voice, window, cx).layout(ComposerLayout::Inline);
                let reading = made("reading", "", Dictation::Transcribing, window, cx);
                let refused = Dictation::Failed(DictationProblem::Refused);
                let refused = made("refused", "Why did nightly-export fail?", refused, window, cx);
                let missing = Dictation::Failed(DictationProblem::Missing);
                let missing = made("missing", "", missing, window, cx).layout(ComposerLayout::Inline);
                col()
                    .gap(px(14.0))
                    .child(shown("Ready", wide, ready, window, cx))
                    .child(shown("The words heard", wide, words, window, cx))
                    .child(shown("The voice's level, inline", wide, voice, window, cx))
                    .child(shown("Transcribing", wide, reading, window, cx))
                    .child(shown("Failed", wide, refused, window, cx))
                    .child(shown("Failed, inline", wide, missing, window, cx))
            })
        }),
        Story::new("Composer", "Mentions", (640.0, 480.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let state = draft("search", "", window, cx);
                let search = Composer::new(&state)
                    .mentions(ComposerMentions::new([]).search(None, |_, _, _| {}))
                    .on_send(|_, _, _| {});
                let heard = window.use_keyed_state("heard", cx, |_, _| String::new());
                let state = draft("list", "", window, cx);
                let list = Composer::new(&state)
                    .mentions(ComposerMentions::new(people()).on_mentioned_change({
                        let heard = heard.clone();
                        move |ids, _, cx| {
                            heard.update(cx, |heard, cx| {
                                *heard = ids.join(", ");
                                cx.notify();
                            })
                        }
                    }))
                    .on_send(|_, _, _| {});
                let said = format!("Mentioned: {}", heard.read(cx));
                col()
                    .gap(px(20.0))
                    .child(shown("The app's search", wide, search, window, cx))
                    .child(div().h(px(130.0)))
                    .child(shown("People given", wide, list, window, cx))
                    .child(said)
            })
        })
        .act("searching", |s| {
            s.press_at(point(px(200.0), px(70.0)), 1);
            s.type_text("Ask @mar");
        })
        .act("open", |s| {
            s.press_at(point(px(200.0), px(352.0)), 1);
            s.type_text("Ask @");
            s.keys("down");
        })
        .act("empty", |s| {
            s.press_at(point(px(200.0), px(352.0)), 1);
            s.type_text("Ask @zoe");
        })
        .act("picked", |s| {
            s.press_at(point(px(200.0), px(352.0)), 1);
            s.type_text("Ask @");
            s.keys("end enter");
            s.type_text("and @gr");
            s.keys("tab");
        }),
        Story::new("Composer", "Phone", (390.0, 560.0), |_, cx| {
            still(cx, |window, cx| {
                let pill = inline("pill", "", window, cx).dictation(Dictation::Idle, |_, _, _| {});
                let state = draft("stacked", "What do these rows have in common?", window, cx);
                let stacked = Composer::new(&state)
                    .attachments([
                        ComposerAttachment::new("picture", "pier-at-dusk.png").image(pier()),
                        ComposerAttachment::new("rows", "failed-rows.csv").detail("CSV, 37 lines"),
                    ])
                    .context([ComposerContext::new("nightly", "nightly-export").icon(icons::CALENDAR)])
                    .on_remove(|_, _, _| {})
                    .on_remove_context(|_, _, _| {})
                    .on_attach(|_, _, _| {})
                    .tool(model("model"))
                    .dictation(Dictation::Idle, |_, _, _| {})
                    .on_send(|_, _, _| {});
                col().gap(px(24.0)).child(pill).child(stacked)
            })
        })
        .phone(),
        Story::new("Message composer", "Room", (640.0, 640.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let written = reply("draft", DRAFT, window, cx)
                    .schedule(times(), |_, _, _| {})
                    .on_send_later(|_, _, _| {});
                let empty = reply("empty", "", window, cx)
                    .default_formatting(false)
                    .on_send_later(|_, _, _| {});
                let narrow = reply("narrow", "Rerun nightly-export once the feed is back.", window, cx);
                col()
                    .gap(px(20.0))
                    .child(shown("A draft", wide, written, window, cx))
                    .child(shown("Empty, the toolbar hidden", wide, empty, window, cx))
                    .child(shown("Narrow", px(240.0), narrow, window, cx))
            })
        })
        .act("bold", |s| {
            s.activate();
            s.press_at(point(px(150.0), px(104.0)), 2);
            s.click("Bold");
        })
        .act("preview", |s| s.click("Preview"))
        .act("code", |s| s.click("Code block"))
        .act("fenced", |s| {
            s.activate();
            s.press_at(point(px(150.0), px(104.0)), 2);
            s.click("Code block");
            s.click("SQL");
        })
        .act("later", |s| s.click("Schedule for later"))
        .act("emoji", |s| s.click("Emoji"))
        .act("emoji picked", |s| {
            s.press_at(point(px(120.0), px(104.0)), 1);
            s.click("Emoji");
            s.type_text("rocket");
            s.keys("enter");
        })
        .act("more", |s| s.click("More formatting"))
        .act("keyboard", |s| {
            s.press_at(point(px(120.0), px(104.0)), 1);
            s.keys("tab tab");
        }),
        Story::new("Message composer", "Reply", (640.0, 560.0), |_, cx| {
            still(cx, |window, cx| {
                let wide = px(560.0);
                let also = window.use_keyed_state("also", cx, |_, _| true);
                let checked = *also.read(cx);
                let thread = reply("thread", "Merged harbor#412. The next nightly-export run picks it up at 02:00.", window, cx)
                    .also_send("#harbor-ops", checked, move |on, _, cx| {
                        also.update(cx, |also, cx| {
                            *also = *on;
                            cx.notify();
                        })
                    })
                    .action(MessageComposerAction::new("record", icons::MIC, "Record a clip"))
                    .action(MessageComposerAction::new("command", icons::SQUARE_SLASH, "Run a command"))
                    .on_more(|_, _, _| {})
                    .schedule(times(), |_, _, _| {});
                let files = reply("files", "", window, cx).on_files_change(|_, _, _| {});
                let nothing = reply("nothing", "", window, cx).default_mode(MessageComposerMode::Preview);
                col()
                    .gap(px(20.0))
                    .child(shown("A thread's reply", wide, thread, window, cx))
                    .child(shown("Files held", wide, files, window, cx))
                    .child(shown("Previewing nothing", wide, nothing, window, cx))
            })
        })
        .act("mention", |s| {
            s.press_at(point(px(200.0), px(98.0)), 1);
            s.click("Mention someone");
        })
        .act("over", |s| s.hold_files(&[ROWS], point(px(300.0), px(260.0))))
        .act("held", |s| {
            s.hold_files(&[ROWS, PICTURE], point(px(300.0), px(260.0)));
            s.drop_files();
        }),
        Story::new("Message composer", "Phone", (390.0, 420.0), |_, cx| {
            still(cx, |window, cx| {
                let state = "Rerun nightly-export once the feed is back.";
                reply("phone", state, window, cx).schedule(times(), |_, _, _| {})
            })
        })
        .act("more", |s| s.click("More formatting"))
        .phone(),
    ]
}

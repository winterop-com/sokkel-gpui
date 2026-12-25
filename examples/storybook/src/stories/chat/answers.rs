//! A conversation with a model: its answers, what they cost, and the conversations kept.

use gpui::{App, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{
    AnswerColumn, AnswerStage, AssistantReply, Bubble, BubbleTone, ConversationEntry, ConversationHistory, ReplyStage,
    ShowMore, UsageLine, col, icons, row,
};

use crate::stories::data::NOW;
use crate::{Story, still};

const HOUR: i64 = 3_600_000;

const THOUGHT: &str = "The person asks for one function. The amounts may use a **decimal comma**, so the comma \
    cannot part the thousands as well.\n\n1. Strip the spaces.\n2. Swap the comma for a point.";

const ANSWER: &str = "Swap the comma for a point once the spaces are gone:\n\n```python\ndef parse_amount(text: \
    str) -> float:\n    return float(text.replace(\" \", \"\").replace(\",\", \".\"))\n```\n\n`parse_amount(\"12,50\")` \
    gives 12.5. It refuses a text with *both* marks, which is the safer way to fail.";

fn usage() -> UsageLine {
    UsageLine::new(412.0)
        .input(1280.0)
        .first_token(240.0)
        .rate(38.62)
        .latency(11_240.0)
}

fn reply(id: &'static str, text: &'static str) -> AssistantReply {
    AssistantReply::new(id, text)
        .name("tide-7b-instruct")
        .mono_name()
        .mark(icons::BOT)
        .time("14:20")
        .on_retry(|_, _, _| {})
}

fn answered(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    reply("done", ANSWER)
        .reasoning(THOUGHT)
        .feedback(Some(true), |_, _, _| {})
        .versions(1, 3, |_, _, _| {})
        .child(usage())
}

fn stages(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let half = "Swap the comma for a point once the spaces are gone, then read";
    col().w_full().gap(px(16.0)).children([
        reply("waiting", "")
            .stage(ReplyStage::Streaming)
            .thinking("Loading tide-7b-instruct into memory"),
        reply("thinking", "").stage(ReplyStage::Streaming).reasoning(THOUGHT),
        reply("streaming", half)
            .stage(ReplyStage::Streaming)
            .reasoning(THOUGHT)
            .child(UsageLine::new(14.0).input(1280.0).first_token(240.0).live(true)),
        reply("stopped", half).stage(ReplyStage::Stopped),
        reply("failed", half)
            .stage(ReplyStage::Failed)
            .problem(Some("The runner stopped while it wrote.".into()))
            .retry_label("Regenerate"),
    ])
}

fn columns(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let column = |id: &'static str, stage, text: &'static str| {
        let column = AnswerColumn::new(id, id, stage, text)
            .detail(Some("Q4_K_M · 4.1 GB".into()))
            .on_stop(|_, _, _| {})
            .on_retry(|_, _, _| {})
            .on_remove(|_, _, _| {});
        gpui::div().flex_1().min_w_0().h_full().child(column)
    };
    let line = || row().w_full().h(px(300.0)).items_stretch().gap(px(12.0));
    let answer = AnswerColumn::new("reef-8b", "reef-8b", AnswerStage::Done, ANSWER)
        .detail(Some("Q4_K_M · 4.7 GB".into()))
        .reasoning(THOUGHT)
        .usage(usage().note(Some("max tokens".into())))
        .on_retry(|_, _, _| {});
    let failed = AnswerColumn::new("coral-70b", "coral-70b", AnswerStage::Failed, "")
        .problem(Some("It needs 42 GB and 16 GB are free.".into()))
        .on_retry(|_, _, _| {});
    col()
        .w_full()
        .gap(px(12.0))
        .child(line().child(column("kelp-3b", AnswerStage::Waiting, "")).child(column(
            "tide-7b",
            AnswerStage::Streaming,
            "Swap the comma for",
        )))
        .child(
            line()
                .child(gpui::div().flex_1().min_w_0().h_full().child(answer))
                .child(gpui::div().flex_1().min_w_0().h_full().child(failed)),
        )
}

fn history(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let entries = window.use_keyed_state("entries", cx, |_, _| {
        vec![
            ConversationEntry::new("parser", "A parser for decimal commas", NOW - HOUR),
            ConversationEntry::new("digest", "The digest that went out twice", NOW - 2 * HOUR).pinned(true),
            ConversationEntry::new("harbor", "The harbor project's week in short", NOW - 30 * HOUR),
            ConversationEntry::new("tides", "Tide tables for a school class", NOW - 400 * 24 * HOUR),
        ]
    });
    let removed = entries.clone();
    let list = ConversationHistory::new("history", entries.read(cx).clone())
        .current(Some("parser".into()))
        .on_select(|_, _, _| {})
        .on_rename(|_, _, _| {})
        .on_pin(|_, _, _| {})
        .on_delete(move |_, _, cx| removed.update(cx, |entries, _| entries.truncate(1)));
    gpui::div().w(px(320.0)).h(px(300.0)).child(list)
}

fn bubbles(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let tones = [
        (BubbleTone::Primary, "Did the nightly export run?"),
        (
            BubbleTone::Secondary,
            "What cron schedule runs send-digest every weekday at 06:30?",
        ),
        (
            BubbleTone::Muted,
            "It ran at 02:14 and wrote 48,213 rows, a few more than the night before it.",
        ),
        (BubbleTone::Outline, "Thank you."),
        (BubbleTone::Destructive, "Not sent."),
    ];
    col().w_full().gap(px(8.0)).children(tones.map(|(tone, text)| {
        let bubble = Bubble::new(tone).child(text);
        if tone == BubbleTone::Muted {
            bubble
        } else {
            bubble.end()
        }
    }))
}

fn folded(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    const LONG: &str = "Summarize this week for the harbor project: failures, timeouts and anything slow. Say \
        which runs were tried again and whether the second try helped, and end with the one thing to look at first.";
    col().w_full().gap(px(16.0)).children([
        ShowMore::new("well", LONG).well(),
        ShowMore::new("plain", LONG).lines(1),
        ShowMore::new("short", "Short enough to stand whole.").well(),
    ])
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Assistant reply", "Answered", (680.0, 580.0), |_, cx| {
            still(cx, answered)
        })
        .act("thought", |s| s.click("Thought for 33 words")),
        Story::new("Assistant reply", "Stages", (680.0, 1040.0), |_, cx| still(cx, stages)).light_only(),
        Story::new("Answer column", "Stages", (880.0, 660.0), |_, cx| still(cx, columns)),
        Story::new("Conversation history", "History", (360.0, 340.0), |_, cx| {
            still(cx, history)
        })
        .act("rename", |s| {
            s.click_right("A parser for decimal commas");
            s.click("Rename");
        })
        .act("delete", |s| {
            s.click_right("A parser for decimal commas");
            s.click("Delete");
        }),
        Story::new("Bubble", "Tones", (440.0, 330.0), |_, cx| still(cx, bubbles)),
        Story::new("Show more", "Folded", (520.0, 260.0), |_, cx| still(cx, folded)).light_only(),
    ]
}

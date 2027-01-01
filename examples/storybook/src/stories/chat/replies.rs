//! What an assistant did on its way to an answer: the tools it called, the change it holds until a
//! person answers, and the answer read aloud.

use gpui::{App, IntoElement, Window, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{
    AssistantReply, ConfirmCard, ConfirmLook, ConfirmState, ReplyLayout, ReplyStage, ToolCall, ToolCalls, ToolStatus,
    col, icons,
};
use sokkel_gpui_media::{SpeakButton, SpeakState};

use super::composers::recording;
use crate::{Story, shelf, still};

const WHY: &str = "**nightly-export** failed at `validate`: 37 rows of orders-2026-10.csv write their amount with a \
    decimal comma, and the step reads a point alone.\n\nThe rows are whole. Reading the amount by the file's locale \
    lets all of them through.";

const WEEK: &str = "Two jobs failed this week: **nightly-export** on Tuesday and Wednesday, and **sync-inventory** \
    once on Monday.";

fn run() -> ToolCall {
    ToolCall::new("run", "runs.get")
        .label("Run failed at validate")
        .args(json!({ "job": "nightly-export", "run": "latest" }))
        .result(json!({ "state": "failed", "step": "validate" }))
        .duration("0.2s")
}

fn log() -> ToolCall {
    ToolCall::new("log", "runs.log").args(json!({ "run": "run_01JCF8Q2", "step": "validate" }))
}

fn sample() -> ToolCall {
    ToolCall::new("sample", "files.sample").args(json!({ "file": "orders-2026-10.csv", "rows": [112, 340] }))
}

fn done() -> [ToolCall; 3] {
    [
        run(),
        log()
            .label("37 rows rejected")
            .result("37 rows rejected")
            .duration("0.4s"),
        sample()
            .label("2 rows sampled")
            .result(json!({ "rows": 2 }))
            .duration("0.3s"),
    ]
}

fn running() -> [ToolCall; 3] {
    [
        run(),
        log().label("Reading validation log").status(ToolStatus::Running),
        sample().label("Sampling rejected rows").status(ToolStatus::Pending),
    ]
}

fn broken() -> [ToolCall; 2] {
    let failed = log()
        .label("Could not read validation log")
        .result("log store timed out after 30s")
        .status(ToolStatus::Failed)
        .duration("30s");
    [run(), failed]
}

fn change() -> Value {
    json!({ "job": "nightly-export", "step": "transform", "set": { "amount": "parse_decimal" } })
}

fn held(id: &'static str, state: ConfirmState) -> ConfirmCard {
    ConfirmCard::new(
        id,
        "Add the locale-aware parse to nightly-export and save it",
        "jobs.update",
    )
    .args(change())
    .state(state)
    .on_approve(|_, _, _| {})
    .on_deny(|_, _, _| {})
}

fn reply(id: &'static str, text: &'static str) -> AssistantReply {
    AssistantReply::new(id, text)
        .name("Tidevann assistant")
        .mark(icons::BOT)
        .time("14:20")
        .on_retry(|_, _, _| {})
}

fn full(layout: ReplyLayout) -> AssistantReply {
    reply("full", WHY)
        .layout(layout)
        .calls(done())
        .summary("Investigation complete · 3 tools")
        .held(held("change", ConfirmState::Pending).details())
        .feedback(None, |_, _, _| {})
        .facts("3 tools, 4.1s")
}

fn stages(layout: ReplyLayout) -> impl IntoElement {
    col().w_full().gap(px(24.0)).children([
        reply("running", "")
            .layout(layout)
            .stage(ReplyStage::Streaming)
            .calls(running())
            .summary("Investigating · reading the validation log"),
        reply("broken", "")
            .layout(layout)
            .stage(ReplyStage::Failed)
            .calls(broken())
            .summary("Investigation incomplete · 1 tool failed")
            .problem(Some(
                "The model stopped answering after 30 seconds. Nothing was changed.".into(),
            ))
            .technical(Some(
                "upstream closed the stream: 504 gateway timeout (request req_01JCF9A1)".into(),
            )),
        reply("answered", WHY)
            .layout(layout)
            .calls(done())
            .held(held("approved", ConfirmState::Approved)),
    ])
}

fn aloud(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let pressed = |id: &'static str, state| {
        let button = SpeakButton::new("speak", state).labeled().on_press(|_, _, _| {});
        reply(id, WEEK).speak(button)
    };
    col().w_full().gap(px(24.0)).children([
        pressed("idle", SpeakState::Idle),
        pressed("playing", SpeakState::Playing),
        reply("read", WEEK).child(
            gpui::div()
                .max_w(px(384.0))
                .child(recording("reading", "Read aloud").card()),
        ),
    ])
}

fn calls(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let bare = [
        ToolCall::new("run", "runs.get")
            .args(json!({ "job": "nightly-export", "run": "latest", "steps": ["fetch", "validate"], "deep": true }))
            .result(json!({ "state": "failed" }))
            .duration("0.2s"),
        log().status(ToolStatus::Running),
        sample().status(ToolStatus::Pending),
    ];
    col()
        .w_full()
        .gap(px(16.0))
        .child(shelf("By the call", window, cx))
        .child(ToolCalls::new("bare", bare))
        .child(shelf("In words", window, cx))
        .child(ToolCalls::new("words", broken()))
        .child(shelf("Behind one line", window, cx))
        .child(ToolCalls::new("folded", done()).summary(Some("Investigation complete · 3 tools".into())))
}

fn looks(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    col()
        .w_full()
        .gap(px(16.0))
        .child(shelf("In a conversation", window, cx))
        .child(held("warning", ConfirmState::Pending))
        .child(held("denied", ConfirmState::Denied))
        .child(shelf("A card of its own", window, cx))
        .child(held("card", ConfirmState::Pending).look(ConfirmLook::Card).details())
        .child(held("expired", ConfirmState::Expired).look(ConfirmLook::Card).details())
        .child(shelf("In a card", window, cx))
        .child(held("section", ConfirmState::Pending).look(ConfirmLook::Section))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Assistant reply", "Held", (680.0, 720.0), |_, cx| {
            still(cx, |_, _| full(ReplyLayout::Card))
        })
        .act("opened", |s| {
            s.click("Investigation complete · 3 tools");
            s.click("View change");
        }),
        Story::new("Assistant reply", "Steps", (680.0, 500.0), |_, cx| {
            still(cx, |_, _| full(ReplyLayout::Steps))
        }),
        Story::new("Assistant reply", "Calling", (680.0, 1160.0), |_, cx| {
            still(cx, |_, _| stages(ReplyLayout::Card))
        })
        .light_only(),
        Story::new("Assistant reply", "Calling in steps", (680.0, 1250.0), |_, cx| {
            still(cx, |_, _| stages(ReplyLayout::Steps))
        })
        .light_only(),
        Story::new("Assistant reply", "Aloud", (680.0, 640.0), |_, cx| still(cx, aloud)).light_only(),
        Story::new("Tool calls", "Kinds", (560.0, 480.0), |_, cx| still(cx, calls)).act("opened", |s| {
            s.click("runs.get(job: \"nightly-export\", run: \"latest\", steps: [2], \u{2026}) 0.2s");
        }),
        Story::new("Confirm card", "Looks", (560.0, 860.0), |_, cx| still(cx, looks)),
    ]
}

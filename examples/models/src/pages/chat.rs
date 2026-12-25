//! The chat: conversations beside the one open, its answers streaming in, and the composer with
//! its files.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AssistantReply, AttachmentList, Bubble, BubbleTone, Button, Columns, Composer, ComposerLayout, ControlSize,
    Conversation, ConversationEntry, ConversationHistory, Empty, IconButton, Item, ItemVariant, LazyColumn, PageState,
    PaneHeader, PickedEmoji, ReactionChips, ReplyStage, Sheet, SplitNarrow, SplitPane, SplitSide, UsageLine, Zone, col,
    icons, tokens, zone,
};

use super::model_select;
use crate::app::{Hand, Models};
use crate::attach::{self, TAKES};
use crate::data::format::{clock, day};
use crate::data::model::{
    AssistantMessage, Conversation as Talk, Feedback, Message, ReplyState, Usage, UserMessage, Version,
};
use crate::engine::{Phase, chat_key, usage_of};

/// How wide a conversation's messages run.
const MEASURE: gpui::Pixels = px(768.0);

const SUGGESTIONS: [(&str, &str); 4] = [
    (
        "Write a parser",
        "Write a Python function to parse amounts that may use a decimal comma, like 12,50.",
    ),
    (
        "Explain a slowdown",
        "Explain why a bigger model writes slower than a small one.",
    ),
    (
        "A cron schedule",
        "What cron schedule runs send-digest every weekday at 06:30?",
    ),
    (
        "Summarize a week",
        "Summarize this week for the harbor project: failures, timeouts and anything slow.",
    ),
];

/// An answer's usage as its line says it.
pub fn usage_line(usage: &Usage, live: bool) -> UsageLine {
    UsageLine::new(usage.output)
        .input(usage.input)
        .first_token(usage.first_token)
        .rate(usage.rate)
        .latency(usage.latency)
        .note(usage.note.clone().map(Into::into))
        .live(live)
}

/// A question as the person sent it: the files with it, the text in a bubble, and the reactions
/// given to it.
fn question(app: &Models, talk: &str, message: &UserMessage, hand: &Hand) -> AnyElement {
    let react = |act: fn(&mut Models, &str, &str, &str, &str)| {
        let (talk, message) = (talk.to_owned(), message.id.clone());
        move |app: &mut Models, emoji: &str, name: &str| act(app, &talk, &message, emoji, name)
    };
    let give = react(|app, talk, message, emoji, name| app.engine.react(talk, message, emoji, name));
    let again = react(|app, talk, message, emoji, name| app.engine.react(talk, message, emoji, name));
    let files = message
        .attachments
        .iter()
        .map(|file| attach::sent(file, app.chat.pasted.get(&file.id)));
    let bubble = Bubble::new(BubbleTone::Secondary)
        .end()
        .child(SharedString::from(message.text.clone()));
    let reactions = message.reactions.clone().unwrap_or_default();
    col()
        .w_full()
        .items_end()
        .gap(px(8.0))
        .when(!message.attachments.is_empty(), |el| {
            el.child(AttachmentList::new("files", files).size(ControlSize::Sm))
        })
        .when(!message.text.is_empty(), |el| el.child(bubble))
        .child(
            ReactionChips::new("reactions", reactions)
                .on_toggle(hand.hear(move |app, id: &SharedString, _, _| again(app, id, id)))
                .on_react(hand.hear(move |app, picked: &PickedEmoji, _, _| give(app, &picked.emoji, &picked.name))),
        )
        .into_any_element()
}

/// An answer: from what is being written while it streams, else from what the conversation kept.
fn reply(app: &Models, talk: &str, message: &AssistantMessage, hand: &Hand, zone: &Zone) -> AssistantReply {
    let engine = &app.engine;
    let version: &Version = &message.versions[message.at];
    let live = engine.live_of(&chat_key(talk, &message.id, message.at));
    let name = engine
        .name_of(live.map_or(&version.model, |live| &live.model))
        .to_owned();
    let stage = match live.map(|live| live.phase) {
        Some(Phase::Done) => ReplyStage::Done,
        Some(Phase::Stopped) => ReplyStage::Stopped,
        Some(Phase::Failed) => ReplyStage::Failed,
        Some(_) => ReplyStage::Streaming,
        None => match version.state {
            ReplyState::Streaming => ReplyStage::Streaming,
            ReplyState::Done => ReplyStage::Done,
            ReplyState::Stopped => ReplyStage::Stopped,
            ReplyState::Failed => ReplyStage::Failed,
        },
    };
    let thinking = match live.map(|live| live.phase) {
        Some(Phase::Loading) => format!("Loading {name} into memory"),
        Some(Phase::Waiting) => "Reading the prompt".to_owned(),
        _ => "Thinking".to_owned(),
    };
    let (text, reasoning, problem) = match live {
        Some(live) => (&live.text, Some(&live.reasoning), live.problem.as_ref()),
        None => (&version.text, version.reasoning.as_ref(), version.problem.as_ref()),
    };
    let usage = match live.filter(|live| live.first.is_some()) {
        Some(live) => Some(usage_of(live, engine.now())),
        None => version.usage.clone(),
    };
    let ids = || (talk.to_owned(), message.id.clone());
    let (retry, judge, turn) = (ids(), ids(), ids());
    let mut reply = AssistantReply::new("reply", text.clone())
        .mark(icons::BOT)
        .name(name)
        .mono_name()
        .time(clock(version.time, zone))
        .time_title(format!("{} {}", day(version.time, zone), clock(version.time, zone)))
        .stage(stage)
        .thinking(thinking)
        .problem(problem.cloned().map(Into::into))
        .retry_label("Regenerate")
        .on_retry(hand.press(move |app, window, cx| {
            app.run(window, cx, |engine| engine.regenerate(&retry.0, &retry.1));
        }))
        .feedback(
            version.feedback.map(|given| given == Feedback::Good),
            hand.hear(move |app, good: &Option<bool>, _, _| {
                let given = good.map(|good| if good { Feedback::Good } else { Feedback::Bad });
                app.engine.give_feedback(&judge.0, &judge.1, given);
            }),
        );
    if let Some(reasoning) = reasoning.filter(|reasoning| !reasoning.is_empty()) {
        reply = reply.reasoning(reasoning.clone());
    }
    if message.versions.len() > 1 {
        reply = reply.versions(
            message.at,
            message.versions.len(),
            hand.hear(move |app, at: &usize, _, _| app.engine.show_version(&turn.0, &turn.1, *at)),
        );
    }
    reply.children(usage.map(|usage| usage_line(&usage, stage == ReplyStage::Streaming)))
}

/// Every message of the conversation, a row each, so that only those in view are drawn while an
/// answer streams.
fn messages(talk: &Talk, hand: &Hand, zone: Zone) -> LazyColumn {
    let (id, hand, last) = (talk.id.clone(), hand.clone(), talk.messages.len() - 1);
    let keys = talk.messages.iter().map(|message| message.id().to_owned().into());
    LazyColumn::new(("messages", 0_usize), keys.collect::<Vec<_>>(), move |nth, _, cx| {
        let drawn = hand.read(cx, |app| {
            let message = app.engine.conversations.get(&id)?.messages.get(nth)?;
            Some(match message {
                Message::User(asked) => question(app, &id, asked, &hand),
                Message::Assistant(answer) => reply(app, &id, answer, &hand, &zone).into_any_element(),
            })
        });
        div()
            .w_full()
            .max_w(MEASURE)
            .mx_auto()
            .px(px(16.0))
            .pt(px(24.0))
            .when(nth == last, |el| el.pb(px(24.0)))
            .children(drawn.flatten())
    })
}

/// A conversation not yet begun: the model it talks to, and four things to ask.
fn start(name: Option<&str>, hand: &Hand) -> Empty {
    let asks = SUGGESTIONS.map(|(title, prompt)| {
        Item::new(title, title)
            .description(prompt)
            .variant(ItemVariant::Outline)
            .small()
            .on_click(hand.press(move |app, window, cx| app.send(prompt, window, cx)))
    });
    Empty::new("start", format!("Ask {}", name.unwrap_or("a model")))
        .icon(icons::BOT)
        .description("It runs on this machine; nothing you write leaves it.")
        .action(
            div()
                .w(px(576.0))
                .max_w_full()
                .child(Columns::fitting("asks", 2, px(160.0)).gap(px(8.0)).children(asks)),
        )
}

fn history(app: &Models, current: &str, hand: &Hand) -> ConversationHistory {
    let entries = app
        .engine
        .conversations
        .rows()
        .iter()
        .map(|talk| ConversationEntry::new(talk.id.clone(), talk.title.clone(), talk.time).pinned(talk.pinned));
    let opens = hand.clone();
    ConversationHistory::new("history", entries.collect::<Vec<_>>())
        .current(Some(current.to_owned().into()))
        .unframed()
        .on_select(move |id, window, cx| opens.go(format!("chat/{id}"))(window, cx))
        .on_rename(hand.hear(|app, (id, title): &(SharedString, SharedString), _, _| {
            app.engine.rename_conversation(id, title);
        }))
        .on_pin(hand.hear(|app, (id, pinned): &(SharedString, bool), _, _| {
            app.engine.pin_conversation(id, *pinned);
        }))
        .on_delete(hand.hear(|app, id: &SharedString, window, cx| app.delete_conversation(id, window, cx)))
}

fn new_chat(id: &'static str, hand: &Hand) -> IconButton {
    IconButton::new(id, icons::MESSAGE_SQUARE_PLUS, "New chat")
        .on_click(hand.press(|app, window, cx| app.chat_like_this(window, cx)))
}

fn composer(app: &Models, talk: &Talk, hand: &Hand) -> impl IntoElement + use<> {
    let engine = &app.engine;
    let busy = engine.writing(&format!("chat:{}:", talk.id));
    let ask = match engine.model(&talk.model) {
        Some(model) => format!("Ask {}", model.name),
        None => "Pick a model to ask".to_owned(),
    };
    let (chosen, stopped) = (talk.id.clone(), talk.id.clone());
    let model = model_select(
        "model",
        "Model",
        &talk.model,
        engine.models.rows(),
        hand.hear(move |app, model: &SharedString, _, _| app.engine.set_model(&chosen, model)),
    )
    .quiet();
    let composer = Composer::new(&app.chat.composer)
        .layout(ComposerLayout::Inline)
        .placeholder(ask)
        .busy(busy)
        .attachments(app.chat.files.iter().map(attach::File::shown).collect::<Vec<_>>())
        .accept(TAKES)
        .tool(model)
        .on_change(hand.hear(|app, text: &SharedString, _, _| {
            app.desk.drafts.insert(app.chat.writes_to.clone(), text.to_string());
        }))
        .on_send(hand.hear(|app, text: &SharedString, window, cx| app.send(text, window, cx)))
        .on_stop(hand.press(move |app, window, cx| {
            app.run(window, cx, |engine| engine.stop_conversation(&stopped));
        }))
        .on_attach(hand.hear(|app, files: &[sokkel_gpui::files::BroughtFile], window, cx| {
            app.attach(files, window, cx);
        }))
        .on_remove(hand.hear(|app, id: &SharedString, _, _| app.chat.files.retain(|file| file.id != *id)));
    div().w_full().max_w(MEASURE).mx_auto().child(composer)
}

pub fn draw(
    app: &mut Models,
    id: Option<&str>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Models>,
) -> AnyElement {
    let Some(id) = id else {
        // a bare address opens the latest conversation, or starts one
        let open = hand.act(|app, window, cx| app.open_latest(window, cx));
        window.defer(cx, open);
        return PageState::loading("opening").into_any_element();
    };
    let Some(talk) = app.engine.conversations.get(id).cloned() else {
        return PageState::empty("gone", "This conversation is gone. Pick another, or start a new one.")
            .into_any_element();
    };
    app.write_to(&talk.id, window, cx);
    let phone = tokens(window, cx).phone;
    let beside = app.desk.history && !phone;
    let label = match (phone, beside) {
        (true, _) => "Conversations",
        (_, true) => "Hide conversations",
        _ => "Show conversations",
    };
    let toggle = IconButton::new("toggle", icons::HISTORY, label)
        .pressed(beside)
        .on_click(hand.press(move |app, _, _| match phone {
            true => app.chat.sheet = true,
            false => app.desk.history = !app.desk.history,
        }));
    let header = PaneHeader::new()
        .title(talk.title.clone())
        .start(toggle)
        .action(new_chat("new", hand));
    let conversation = Conversation::new(SharedString::from(talk.id.clone()))
        .header(header)
        .composer(composer(app, &talk, hand));
    let model = app.engine.model(&talk.model).map(|model| model.name.as_str());
    let conversation = match talk.messages.is_empty() {
        true => conversation.child(start(model, hand)),
        false => conversation.child(messages(&talk, hand, zone(cx))),
    };
    if !beside {
        return conversation.into_any_element();
    }
    SplitPane::new("split", history(app, &talk.id, hand), conversation)
        .share(app.desk.history_share)
        .limits(0.18, 0.4)
        .narrow(SplitNarrow::Only(SplitSide::Second))
        .on_share_change(hand.hear(|app, share: &f32, _, _| app.desk.history_share = *share))
        .into_any_element()
}

/// A phone's sheet of conversations.
pub fn sheet(app: &Models, talk: &str, hand: &Hand) -> Option<Sheet> {
    let fresh = Button::new("new", "New chat")
        .outline()
        .icon(icons::MESSAGE_SQUARE_PLUS)
        .on_click(hand.press(|app, window, cx| app.chat_like_this(window, cx)));
    app.chat.sheet.then(|| {
        Sheet::new(
            "conversations",
            "Conversations",
            hand.act(|app, _, _| app.chat.sheet = false),
        )
        .left()
        .child(div().flex_1().min_h_0().child(history(app, talk, hand)))
        .child(div().flex_none().px(px(16.0)).pb(px(16.0)).child(fresh))
    })
}

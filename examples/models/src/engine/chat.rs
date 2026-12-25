//! What the chat and the comparison do, as the web's `engine/chat.ts` does it: a message sent and
//! answered, an answer asked for again or stopped, a conversation started, and one prompt sent to
//! several models at once.

use sokkel_gpui::toggle_reaction;

use super::Engine;
use super::generate::{Ask, title_of, tokens};
use super::stream::{Keeper, Live, Phase, usage_of};
use crate::data::format::bytes;
use crate::data::model::{
    AssistantMessage, Attachment, ColumnState, CompareColumn, Comparison, Conversation, Feedback, Level, LogSource,
    Message, Model, ReplyState, Sampling, UserMessage, Version,
};

/// What a conversation is called until its first message names it.
pub const NEW_CHAT: &str = "New chat";

/// The key an answer streams under: its conversation, its message and its version.
pub fn chat_key(conversation: &str, message: &str, version: usize) -> String {
    format!("chat:{conversation}:{message}:{version}")
}

/// The key a comparison's column streams under.
pub fn compare_key(comparison: &str, column: usize) -> String {
    format!("cmp:{comparison}:{column}")
}

/// Tokens of the conversation before message `up_to`, as the model reads them again.
fn history_of(messages: &[Message], up_to: usize) -> f64 {
    let read = |one: &Message| match one {
        Message::User(user) => tokens(&user.text) + 4.0,
        Message::Assistant(reply) => tokens(&reply.versions[reply.at].text) + 4.0,
    };
    messages[..up_to].iter().map(read).sum()
}

fn blank_version(model: &str, time: i64) -> Version {
    Version {
        text: String::new(),
        reasoning: None,
        model: model.to_owned(),
        state: ReplyState::Streaming,
        usage: None,
        time,
        problem: None,
        feedback: None,
    }
}

impl Engine {
    /// Changes one answer of a conversation.
    fn change_reply(&mut self, conversation: &str, message: &str, change: impl FnOnce(&mut AssistantMessage)) {
        let change = |one: &mut Conversation| {
            let reply = one.messages.iter_mut().find_map(|one| match one {
                Message::Assistant(reply) if reply.id == message => Some(reply),
                _ => None,
            });
            if let Some(reply) = reply {
                change(reply);
            }
        };
        self.conversations.update(conversation, change).ok();
    }

    fn touch(&mut self, conversation: &str) {
        let now = self.now;
        self.conversations.update(conversation, |one| one.time = now).ok();
    }

    /// Puts an ended answer where it belongs.
    pub(super) fn keep(&mut self, keeper: &Keeper, ended: &Live) {
        let usage = ended.first.map(|_| usage_of(ended, self.now));
        match keeper {
            Keeper::Message {
                conversation,
                message,
                at,
            } => {
                self.change_reply(conversation, message, |one| {
                    if let Some(version) = one.versions.get_mut(*at) {
                        version.text.clone_from(&ended.text);
                        version.reasoning = Some(ended.reasoning.clone());
                        version.usage = usage;
                        version.problem.clone_from(&ended.problem);
                        version.state = match ended.phase {
                            Phase::Done => ReplyState::Done,
                            Phase::Failed => ReplyState::Failed,
                            _ => ReplyState::Stopped,
                        };
                    }
                });
                self.touch(conversation);
            }
            Keeper::Column { comparison, index } => {
                self.change_column(comparison, *index, |column| {
                    column.text.clone_from(&ended.text);
                    column.reasoning = Some(ended.reasoning.clone());
                    column.usage = usage;
                    column.problem.clone_from(&ended.problem);
                    column.state = match ended.phase {
                        Phase::Done => ColumnState::Done,
                        Phase::Failed => ColumnState::Failed,
                        _ => ColumnState::Stopped,
                    };
                });
            }
        }
    }

    /// An answer that fails before it is asked, its model gone.
    fn refuse(&mut self, keeper: &Keeper, model: &str, problem: &str) {
        let mut live = Live::new(model, self.now);
        live.phase = Phase::Failed;
        live.ended = Some(self.now);
        live.problem = Some(problem.to_owned());
        self.keep(keeper, &live);
    }

    pub fn rename_conversation(&mut self, id: &str, title: &str) {
        self.conversations
            .update(id, |one| title.clone_into(&mut one.title))
            .ok();
    }

    pub fn pin_conversation(&mut self, id: &str, pinned: bool) {
        self.conversations.update(id, |one| one.pinned = pinned).ok();
    }

    /// Has a conversation go on with another model.
    pub fn set_model(&mut self, id: &str, model: &str) {
        self.conversations
            .update(id, |one| model.clone_into(&mut one.model))
            .ok();
    }

    /// Changes how a conversation's model answers from here on.
    pub fn set_settings(&mut self, id: &str, change: impl FnOnce(&mut Sampling)) {
        self.conversations.update(id, |one| change(&mut one.settings)).ok();
    }

    /// Shows another version of an answer asked for more than once.
    pub fn show_version(&mut self, conversation: &str, message: &str, at: usize) {
        self.change_reply(conversation, message, |one| one.at = at);
    }

    /// Keeps the feedback given on the version of an answer shown.
    pub fn give_feedback(&mut self, conversation: &str, message: &str, feedback: Option<Feedback>) {
        self.change_reply(conversation, message, |one| {
            let at = one.at;
            one.versions[at].feedback = feedback;
        });
    }

    /// Gives or takes back the person's reaction `emoji` on one of their questions.
    pub fn react(&mut self, conversation: &str, message: &str, emoji: &str, name: &str) {
        let react = |one: &mut Conversation| {
            for one in &mut one.messages {
                if let Message::User(user) = one
                    && user.id == message
                {
                    let given = user.reactions.as_deref().unwrap_or_default();
                    user.reactions = Some(toggle_reaction(given, emoji, name));
                }
            }
        };
        self.conversations.update(conversation, react).ok();
    }

    /// Starts a conversation with a model, its settings from the model's defaults.
    pub fn start_conversation(&mut self, model: &Model) -> String {
        let now = self.now;
        let made = self.conversations.create(|id| Conversation {
            id,
            title: NEW_CHAT.to_owned(),
            model: model.id.clone(),
            time: now,
            pinned: false,
            messages: Vec::new(),
            settings: model.defaults.clone(),
        });
        made.map(|one| one.id).unwrap_or_default()
    }

    /// Sends a message in a conversation and has its model answer it.
    pub fn send(&mut self, conversation: &str, text: &str, attachments: Vec<Attachment>) {
        let Some(talk) = self.conversations.get(conversation).cloned() else {
            return;
        };
        let now = self.now;
        let user = UserMessage {
            id: self.ids.next("m", now),
            text: text.to_owned(),
            time: now,
            attachments: attachments.clone(),
            reactions: None,
        };
        let reply = self.ids.next("m", now);
        let versions = vec![blank_version(&talk.model, now)];
        let answer = AssistantMessage {
            id: reply.clone(),
            versions,
            at: 0,
        };
        let add = |one: &mut Conversation| {
            if one.messages.is_empty() && one.title == NEW_CHAT {
                one.title = title_of(text);
            }
            one.time = now;
            one.messages.extend([Message::User(user), Message::Assistant(answer)]);
        };
        self.conversations.update(conversation, add).ok();
        let keeper = Keeper::Message {
            conversation: conversation.to_owned(),
            message: reply.clone(),
            at: 0,
        };
        let Some(model) = self.model(&talk.model).cloned() else {
            let gone = "This model is no longer in the library. Pick another one for the conversation.";
            return self.refuse(&keeper, &talk.model, gone);
        };
        let ask = Ask {
            prompt: text.to_owned(),
            model,
            settings: talk.settings.clone(),
            attachments,
            history: history_of(&talk.messages, talk.messages.len()),
            attempt: 0,
        };
        self.answer(chat_key(conversation, &reply, 0), ask, keeper);
    }

    /// Asks for another version of an answer, from the conversation's model as it is now.
    pub fn regenerate(&mut self, conversation: &str, message: &str) {
        let Some(talk) = self.conversations.get(conversation).cloned() else {
            return;
        };
        let asked = talk.messages.windows(2).enumerate().find_map(|(at, pair)| match pair {
            [Message::User(question), Message::Assistant(reply)] if reply.id == message => {
                Some((at, question, reply.versions.len()))
            }
            _ => None,
        });
        let Some((before, question, at)) = asked else {
            return;
        };
        let version = blank_version(&talk.model, self.now);
        self.change_reply(conversation, message, |one| {
            one.versions.push(version);
            one.at = at;
        });
        self.touch(conversation);
        let keeper = Keeper::Message {
            conversation: conversation.to_owned(),
            message: message.to_owned(),
            at,
        };
        let Some(model) = self.model(&talk.model).cloned() else {
            return self.refuse(&keeper, &talk.model, "This model is no longer in the library.");
        };
        let ask = Ask {
            prompt: question.text.clone(),
            model,
            settings: talk.settings.clone(),
            attachments: question.attachments.clone(),
            history: history_of(&talk.messages, before),
            attempt: at as i64,
        };
        self.answer(chat_key(conversation, message, at), ask, keeper);
    }

    /// Stops whatever the conversation's model is writing.
    pub fn stop_conversation(&mut self, conversation: &str) {
        self.stop_all(&format!("chat:{conversation}:"));
    }

    fn stop_all(&mut self, prefix: &str) {
        let keys = self.live.iter().map(|(key, _)| key);
        for key in keys.filter(|key| key.starts_with(prefix)).cloned().collect::<Vec<_>>() {
            self.stop_answer(&key);
        }
    }

    fn change_column(&mut self, comparison: &str, index: usize, change: impl FnOnce(&mut CompareColumn)) {
        let change = |one: &mut Comparison| {
            if let Some(column) = one.columns.get_mut(index) {
                change(column);
            }
        };
        self.comparisons.update(comparison, change).ok();
    }

    fn run_column(&mut self, comparison: &Comparison, index: usize, attempt: i64) {
        let column = &comparison.columns[index];
        let keeper = Keeper::Column {
            comparison: comparison.id.clone(),
            index,
        };
        let Some(model) = self.model(&column.model).cloned() else {
            return self.refuse(&keeper, &column.model, "This model is no longer in the library.");
        };
        let ask = Ask {
            prompt: comparison.prompt.clone(),
            model,
            settings: Sampling {
                temperature: comparison.temperature,
                top_p: 0.9,
                max_tokens: comparison.max_tokens,
                system: String::new(),
            },
            attachments: Vec::new(),
            history: 0.0,
            attempt,
        };
        self.answer(compare_key(&comparison.id, index), ask, keeper);
    }

    /// Sends one prompt to every model named, side by side, and keeps it as a comparison, whose id
    /// it gives.
    pub fn compare(&mut self, prompt: &str, models: &[String], temperature: f64, max_tokens: f64) -> String {
        let now = self.now;
        let columns = models.iter().map(|model| CompareColumn {
            model: model.clone(),
            state: ColumnState::Waiting,
            text: String::new(),
            reasoning: None,
            usage: None,
            problem: None,
        });
        let made = self.comparisons.create(|id| Comparison {
            id,
            prompt: prompt.to_owned(),
            time: now,
            temperature,
            max_tokens,
            columns: columns.collect(),
        });
        let Ok(made) = made else {
            return String::new();
        };
        for index in 0..made.columns.len() {
            self.run_column(&made, index, 0);
        }
        made.id
    }

    /// Asks one column's model again.
    pub fn rerun_column(&mut self, comparison: &str, index: usize) {
        self.change_column(comparison, index, |column| {
            column.state = ColumnState::Waiting;
            column.text.clear();
            column.reasoning = Some(String::new());
            column.usage = None;
            column.problem = None;
        });
        if let Some(comparison) = self.comparisons.get(comparison).cloned() {
            self.run_column(&comparison, index, self.now % 97);
        }
    }

    pub fn stop_column(&mut self, comparison: &str, index: usize) {
        self.stop_answer(&compare_key(comparison, index));
    }

    /// Takes a column out of a comparison.
    pub fn remove_column(&mut self, comparison: &str, index: usize) {
        self.stop_column(comparison, index);
        let take = |one: &mut Comparison| {
            one.columns.remove(index);
        };
        self.comparisons.update(comparison, take).ok();
    }

    pub fn stop_comparison(&mut self, comparison: &str) {
        self.stop_all(&format!("cmp:{comparison}:"));
    }

    /// Answers the last start cut off are kept as stopped.
    pub(super) fn settle_answers(&mut self) {
        let cut_off = |one: &Conversation| {
            one.messages.iter().any(|one| match one {
                Message::Assistant(reply) => reply.versions.iter().any(|one| one.state == ReplyState::Streaming),
                Message::User(_) => false,
            })
        };
        for mut one in self.conversations.rows().to_vec().into_iter().filter(cut_off) {
            for message in &mut one.messages {
                if let Message::Assistant(reply) = message {
                    let cut_off = reply
                        .versions
                        .iter_mut()
                        .filter(|one| one.state == ReplyState::Streaming);
                    cut_off.for_each(|one| one.state = ReplyState::Stopped);
                }
            }
            self.conversations.upsert(one).ok();
        }
        let going = |one: &CompareColumn| matches!(one.state, ColumnState::Waiting | ColumnState::Streaming);
        for mut one in self.comparisons.rows().to_vec() {
            if one.columns.iter().any(going) {
                let cut_off = one.columns.iter_mut().filter(|one| going(one));
                cut_off.for_each(|one| one.state = ColumnState::Stopped);
                self.comparisons.upsert(one).ok();
            }
        }
    }

    /// Takes a model off the disk, out of memory first.
    pub fn delete_models(&mut self, gone: &[Model]) {
        for model in gone {
            self.unload(&model.id, "as it was deleted");
            self.models.remove(&model.id).ok();
            let said = format!("deleted {} {}, freeing {}", model.name, model.quant, bytes(model.size));
            self.log(Level::Info, LogSource::Library, said);
        }
        // the default model moves on if it went
        if gone.iter().any(|model| model.id == self.prefs.default_model)
            && let Some(next) = self.models.rows().first()
        {
            self.prefs.default_model.clone_from(&next.id);
        }
    }
}

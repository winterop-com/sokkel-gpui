//! The app's state: the workspace, who is around, what is open beside the page, and what is being
//! written where.

use std::collections::HashMap;

use gpui::{App, Context, Entity, SharedString, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{EmojiMemory, InputEvent, InputState, SearchChosen, now, zone};
use tidevann_shared::{Demo, Frame};

use crate::compose::Draft;
use crate::live::{Call, Live};
use crate::model::{self, Channel, Message, Person, Talks, person_of};
use crate::teammates::{Pace, Teammates};
use crate::words::Clock;

pub type Hand = tidevann_shared::Hand<Chat>;

/// How long a message landed on stays marked.
const MARKED: i64 = 4000;

/// How the chat behaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub pace: Pace,
    /// The composer's formatting toolbar starts shown.
    pub formatting: bool,
    /// A conversation says who is typing in it.
    pub typing: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            pace: Pace::default(),
            formatting: true,
            typing: true,
        }
    }
}

/// What is kept for the next start; none of the talk while it is as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    talks: model::Kept,
    last: Option<String>,
    threads_read: i64,
    emoji: (Vec<String>, usize),
}

/// One view of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Messages,
    Files,
    Pins,
}

impl View {
    pub const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::Messages, "messages", "Messages"),
        (Self::Files, "files", "Files"),
        (Self::Pins, "pins", "Pins"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(view, ..)| *view == self)
            .map_or("", |one| one.1)
    }
}

/// What the address names.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A conversation in one of its views, and the message whose thread is open beside it.
    Talk {
        id: String,
        view: View,
        thread: Option<String>,
    },
    Threads,
    Saved,
    People,
    Profile(&'static Person),
    Search,
    Call,
    Missing,
}

/// Where a message is shown, so an edit opens in place there only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Talk,
    Thread,
    Pins,
}

/// The question a dialog over the page asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Remove(String),
    NewChannel,
    Topic(String),
}

pub struct Chat {
    pub frame: Frame,
    pub talks: Talks,
    pub live: Live,
    pub prefs: Prefs,
    teammates: Teammates,
    /// The conversation opened last, where the app starts.
    pub last: String,
    /// When the threads were last looked at, and as they opened: what was new then stays marked.
    pub threads_read: i64,
    pub threads_since: i64,
    /// The conversation on the page, and its read mark as it opened, so the line where the new messages begin
    /// stays put.
    opened: Option<String>,
    pub read_at_open: i64,
    /// A message marked unread keeps the conversation unread until it is left.
    held: bool,
    /// The panel holds the channel's details beside a thread, and which of them shows.
    pub details: bool,
    pub panel_tab: SharedString,
    /// What the panel held when it was hidden: it stays hidden until it holds something else.
    hidden_with: Option<String>,
    pub editing: Option<(String, Shown)>,
    pub asked: Option<Asked>,
    /// What is being written, by conversation or thread.
    pub drafts: HashMap<String, Draft>,
    pub find: Entity<InputState>,
    pub chosen: SearchChosen,
    emoji: (Vec<String>, usize),
    titled: usize,
}

impl Demo for Chat {
    const NAME: &'static str = "chat";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "steel", "contrast"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = now(cx);
        let find = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&find, |app, find, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                app.frame.path = vec!["search".to_owned(), find.read(cx).value().to_string()];
                cx.notify();
            }
        })
        .detach();
        Self {
            frame: Frame::new("conversations", window, cx),
            talks: Talks::seeded(now),
            live: Live::default(),
            prefs: Prefs::default(),
            teammates: Teammates::new(now as u64),
            last: "harbor".to_owned(),
            threads_read: 0,
            threads_since: 0,
            opened: None,
            read_at_open: 0,
            held: false,
            details: false,
            panel_tab: "thread".into(),
            hidden_with: None,
            editing: None,
            asked: None,
            drafts: HashMap::new(),
            find,
            chosen: SearchChosen::default(),
            emoji: (Vec::new(), 0),
            titled: 0,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            talks: self.talks.kept(),
            last: Some(self.last.clone()),
            threads_read: self.threads_read,
            emoji: self.emoji.clone(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.talks.restore(kept.talks);
        self.last = kept.last.unwrap_or_else(|| self.last.clone());
        self.threads_read = kept.threads_read;
        let (recent, tone) = kept.emoji.clone();
        self.emoji = kept.emoji;
        cx.set_global(EmojiMemory {
            recent: recent.into_iter().map(SharedString::from).collect(),
            tone,
        });
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pass(cx);
        if let Some(memory) = cx.try_global::<EmojiMemory>() {
            let recent = memory.recent.iter().map(SharedString::to_string).collect();
            self.emoji = (recent, memory.tone);
        }
        let unread = self.unread();
        if self.titled != unread {
            self.titled = unread;
            let title = match unread {
                0 => "Chat".to_owned(),
                _ => format!("({unread}) Chat"),
            };
            window.set_window_title(&title);
        }
    }

    fn go(&mut self, path: &str) {
        let thread = self.thread_id();
        let was = self.frame.page().to_owned();
        self.frame.go(path);
        if self.frame.settings.is_some() {
            return;
        }
        if self.thread_id().is_some() && self.thread_id() != thread {
            self.panel_tab = "thread".into();
        }
        if self.frame.page() != was {
            self.threads_since = self.threads_read;
            self.chosen = SearchChosen::default();
        }
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let fresh = Prefs::default();
        match section {
            "conversations" => {
                (self.prefs.formatting, self.prefs.typing) = (fresh.formatting, fresh.typing);
            }
            "teammates" => self.prefs.pace = fresh.pace,
            _ => {}
        }
    }
}

impl Chat {
    pub fn clock(&self, cx: &App) -> Clock {
        Clock {
            now: now(cx),
            zone: zone(cx),
        }
    }

    /// What the address names; its first page is the conversation opened last.
    pub fn place(&self) -> Place {
        let path: Vec<&str> = self.frame.path.iter().map(String::as_str).collect();
        let talk = |id: &str, view, thread: Option<&str>| match self.talks.channels.get(id) {
            Some(_) => Place::Talk {
                id: id.to_owned(),
                view,
                thread: thread.map(str::to_owned),
            },
            None => Place::Missing,
        };
        match path[..] {
            [] | ["c"] => talk(&self.last, View::Messages, None),
            ["c", id] => talk(id, View::Messages, None),
            ["c", id, "files", ..] => talk(id, View::Files, None),
            ["c", id, "pins", ..] => talk(id, View::Pins, None),
            ["c", id, "thread", parent, ..] => talk(id, View::Messages, Some(parent)),
            ["c", id, "thread"] => talk(id, View::Messages, None),
            ["threads", ..] => Place::Threads,
            ["saved", ..] => Place::Saved,
            ["people"] => Place::People,
            ["people", id, ..] => person_of(id).map_or(Place::Missing, Place::Profile),
            ["search", ..] => Place::Search,
            ["call", ..] => Place::Call,
            _ => Place::Missing,
        }
    }

    fn open_id(&self) -> Option<String> {
        match self.place() {
            Place::Talk { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The open conversation.
    pub fn open(&self) -> Option<&Channel> {
        self.talks.channels.get(&self.open_id()?)
    }

    fn thread_id(&self) -> Option<String> {
        match self.place() {
            Place::Talk { thread, .. } => thread,
            _ => None,
        }
    }

    /// The message whose thread is open beside its conversation.
    pub fn thread(&self) -> Option<&Message> {
        self.talks.messages.get(&self.thread_id()?)
    }

    /// Follows the page to what it shows now: another conversation is opened anew, and what is on the
    /// page is read.
    pub fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open().map(|one| (one.id.clone(), one.read));
        if self.opened.as_ref() != open.as_ref().map(|(id, _)| id) {
            self.held = false;
            self.opened = open.as_ref().map(|(id, _)| id.clone());
            if let Some((id, read)) = open {
                (self.last, self.read_at_open) = (id, read);
            }
        }
        match self.place() {
            Place::Talk {
                id,
                view: View::Messages,
                ..
            } if !self.held => {
                let latest = self.talks.column(&id).last().map_or(0, |message| message.at);
                if self.talks.channels.get(&id).is_some_and(|one| one.read < latest) {
                    self.talks.change_channel(&id, |one| one.read = latest);
                }
            }
            Place::Threads => {
                let threads = self.talks.my_threads();
                let latest = threads.first().map_or(0, |thread| thread.latest());
                self.threads_read = self.threads_read.max(latest);
            }
            Place::Search => {
                let query = SharedString::from(self.frame.path[1..].join("/"));
                if self.find.read(cx).value() != query {
                    self.find.update(cx, |find, cx| find.set_value(query, window, cx));
                }
            }
            _ => {}
        }
    }

    /// Sets a conversation's read mark just before a message.
    pub fn mark_unread(&mut self, message: &Message) {
        self.held = true;
        self.talks
            .change_channel(&message.channel, |one| one.read = message.at - 1);
    }

    /// How many messages wait in the conversations that are not muted.
    fn unread(&self) -> usize {
        let loud = self.talks.channels.rows().iter().filter(|one| !one.muted);
        loud.map(|one| self.talks.unread(one).messages).sum()
    }

    /// Lets time go by: the teammates do what is due, and a landed message loses its mark.
    pub fn pass(&mut self, cx: &mut Context<Self>) {
        let now = now(cx);
        let mut moved = self
            .teammates
            .turn(now, self.prefs.pace, &mut self.talks, &mut self.live);
        if self.live.landed.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.live.landed = None;
            moved = true;
        }
        // a call's length and the times on the page move with the clock too
        if moved || self.live.call.is_some() || now / 1000 % 30 == 0 {
            cx.notify();
        }
    }

    /// Posts a message of the reader's, which the teammates may answer.
    pub fn post(&mut self, message: Message) {
        let id = self.talks.post(message);
        if let Some(message) = self.talks.messages.get(&id) {
            self.teammates.answer(message, &self.talks);
        }
    }

    /// Opens a message where it was said, in its thread when it is a reply, and marks it.
    pub fn land(&mut self, id: &str, cx: &App) {
        let Some(message) = self.talks.messages.get(id) else {
            return;
        };
        let path = match &message.parent {
            Some(parent) => format!("c/{}/thread/{parent}", message.channel),
            None => format!("c/{}", message.channel),
        };
        self.live.landed = Some((id.to_owned(), now(cx) + MARKED));
        self.go(&path);
    }

    /// Goes to the call in a conversation, which starts where the reader is on none; on another, it
    /// stays where it is.
    pub fn call(&mut self, channel: &str, cx: &App) {
        if self.live.call.is_none() {
            let call = Call {
                channel: channel.to_owned(),
                started: now(cx),
                ..Call::default()
            };
            self.teammates.called(&call, &self.talks);
            self.live.call = Some(call);
        }
        if self.on_call(channel) {
            self.go("call");
        }
    }

    pub fn on_call(&self, channel: &str) -> bool {
        self.live.call.as_ref().is_some_and(|call| call.channel == channel)
    }

    /// Ends the reader's call and says in its conversation who was on it and for how long.
    pub fn leave_call(&mut self, cx: &App) {
        if let Some(call) = self.live.call.take() {
            let farewell = call.farewell(now(cx));
            self.go(&format!("c/{}", call.channel));
            self.post(farewell);
        }
    }

    /// Goes to the search page with a query.
    pub fn search(&mut self, query: &str) {
        self.go("search");
        self.frame.path.push(query.trim().to_owned());
    }

    /// What the side panel holds: the open conversation, its open thread and its details.
    fn holds(&self) -> String {
        let id = |id: Option<String>| id.unwrap_or_default();
        format!("{}:{}:{}", id(self.open_id()), id(self.thread_id()), self.details)
    }

    pub fn panel_open(&self) -> bool {
        self.hidden_with.as_deref() != Some(self.holds().as_str())
    }

    /// Hiding the panel keeps what it holds, so it can be shown again; something new in it shows it.
    pub fn show_panel(&mut self, open: bool) {
        self.hidden_with = (!open).then(|| self.holds());
    }

    pub fn show_details(&mut self) {
        self.details = true;
        self.panel_tab = "details".into();
        self.hidden_with = None;
    }
}

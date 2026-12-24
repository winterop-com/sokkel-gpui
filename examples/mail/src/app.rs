//! The app's state: the mail, what the list shows of it, the conversation open beside it, and what
//! stands open over the page.

use gpui::{App, Context, Entity, SharedString, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{InputEvent, InputState, TextareaState, now, zone};
use tidevann_shared::{Demo, Frame};

use crate::compose::Composer;
use crate::menus::Picking;
use crate::model::{Draft, Filters, MailFile, Mailbox, Pane, Prefs, Thread, View};
use crate::post::{self, Post};
use crate::words::Clock;

pub type Hand = tidevann_shared::Hand<Mail>;

/// What is kept for the next start; no mail while it is as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    post: Option<post::Kept>,
    shares: Shares,
}

/// The list's part of the page beside what is read and over it, once the reader dragged the rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shares {
    pub right: Option<f32>,
    pub below: Option<f32>,
}

pub struct Mail {
    pub frame: Frame,
    pub post: Post,
    pub prefs: Prefs,
    pub shares: Shares,
    pub query: Entity<InputState>,
    pub filters: Filters,
    /// The ids ticked in the list, those the view does not show among them.
    pub checked: Vec<String>,
    /// The question before the trash is emptied stands.
    pub emptying: bool,
    pub picking: Option<Picking>,
    /// The letters of the open conversation that are not folded, by their ids.
    pub unfolded: Vec<String>,
    /// A letter's file shown whole.
    pub shown: Option<MailFile>,
    pub composer: Option<Composer>,
    pub signature: Entity<TextareaState>,
}

impl Demo for Mail {
    const NAME: &'static str = "mail";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "steel", "contrast"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Prefs::default();
        let signature = cx.new(|cx| TextareaState::new(window, cx).default_value(prefs.signature.clone()));
        cx.subscribe(&signature, |app, signature, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                app.prefs.signature = signature.read(cx).value().to_string();
                cx.notify();
            }
        })
        .detach();
        Self {
            frame: Frame::new("reading", window, cx),
            post: Post::seeded(now(cx)),
            prefs,
            shares: Shares::default(),
            query: Frame::input(window, cx),
            filters: Filters::default(),
            checked: Vec::new(),
            emptying: false,
            picking: None,
            unfolded: Vec::new(),
            shown: None,
            composer: None,
            signature,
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
            post: self.post.kept(),
            shares: self.shares,
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        (self.prefs, self.shares) = (kept.prefs, kept.shares);
        if let Some(post) = kept.post {
            self.post.restore(post);
        }
    }

    fn tick(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        // the times on the page move with the clock too
        if self.post.turn(now) || now / 1000 % 5 == 0 {
            self.read_open();
            cx.notify();
        }
    }

    fn go(&mut self, path: &str) {
        let before = self.view();
        let open = self.open_id().map(str::to_owned);
        self.frame.go(path);
        if self.frame.settings.is_some() {
            return;
        }
        if self.view() != before {
            self.checked.clear();
        }
        if self.open_id() != open.as_deref() {
            let last = self.open_thread().map(|thread| thread.last().id.clone());
            self.unfolded = last.into_iter().collect();
        }
        self.read_open();
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let fresh = Prefs::default();
        let prefs = &mut self.prefs;
        match section {
            "reading" => {
                (prefs.compact, prefs.pane, prefs.mark_read) = (fresh.compact, fresh.pane, fresh.mark_read);
            }
            "writing" => (prefs.signature, prefs.undo) = (fresh.signature, fresh.undo),
            _ => {}
        }
    }
}

impl Mail {
    pub fn clock(&self, cx: &App) -> Clock {
        Clock {
            now: now(cx),
            zone: zone(cx),
        }
    }

    pub fn view(&self) -> Option<View> {
        View::at(&self.frame.path).map(|(view, _)| view)
    }

    pub fn open_id(&self) -> Option<&str> {
        View::at(&self.frame.path).and_then(|(_, open)| open)
    }

    pub fn open_thread(&self) -> Option<&Thread> {
        self.post.threads.get(self.open_id()?)
    }

    /// Marks the open conversation read, as the settings ask.
    pub fn read_open(&mut self) {
        let unread = self
            .open_thread()
            .filter(|thread| thread.unread)
            .map(|thread| thread.id.clone());
        if let Some(id) = unread.filter(|_| self.prefs.mark_read) {
            self.post.change(&[id], |thread| thread.unread = false);
        }
    }

    /// Goes to a conversation in the view shown, or back to the view alone.
    pub fn open(&mut self, id: Option<&str>) {
        if let Some(view) = self.view() {
            self.go(&view.path(id));
        }
    }

    /// The filters that work in a view; the drafts have none, and a label is not asked for twice.
    pub fn filters_in(&self, view: &View) -> Filters {
        match view {
            View::Mailbox(Mailbox::Drafts) => Filters::default(),
            View::Mailbox(_) => self.filters.clone(),
            View::Label(_) => Filters {
                labels: Vec::new(),
                ..self.filters.clone()
            },
        }
    }

    /// The conversations a view lists, in its order.
    pub fn listed(&self, view: &View, cx: &App) -> Vec<&Thread> {
        let (now, query) = (now(cx), self.query.read(cx).value());
        let filters = self.filters_in(view);
        let threads = self.post.threads.rows().iter();
        let mut rows: Vec<&Thread> = threads
            .filter(|thread| thread.in_view(view, now) && filters.keep(thread, &query))
            .collect();
        match view.is(Mailbox::Snoozed) {
            true => rows.sort_by_key(|thread| thread.snoozed_until),
            false => rows.sort_by_key(|thread| std::cmp::Reverse(thread.at)),
        }
        rows
    }

    /// The drafts listed, the last changed first; one on its way out is not.
    pub fn drafts(&self, cx: &App) -> Vec<&Draft> {
        let term = self.query.read(cx).value().trim().to_lowercase();
        let found = |draft: &&Draft| {
            let to = draft.to.iter().map(|one| one.address.as_str()).collect::<Vec<_>>();
            let words = format!("{} {} {}", draft.subject, draft.body, to.join(" "));
            draft.send_at.is_none() && words.to_lowercase().contains(&term)
        };
        let mut rows: Vec<&Draft> = self.post.drafts.rows().iter().filter(found).collect();
        rows.sort_by_key(|draft| std::cmp::Reverse(draft.at));
        rows
    }

    /// The ids of what the view shows, in its order.
    pub fn shown_ids(&self, cx: &App) -> Vec<String> {
        match self.view() {
            None => Vec::new(),
            Some(View::Mailbox(Mailbox::Drafts)) => self.drafts(cx).iter().map(|draft| draft.id.clone()).collect(),
            Some(view) => self.listed(&view, cx).iter().map(|thread| thread.id.clone()).collect(),
        }
    }

    /// The ids ticked among those shown.
    pub fn selected(&self, cx: &App) -> Vec<String> {
        let shown = self.shown_ids(cx);
        self.checked.iter().filter(|id| shown.contains(id)).cloned().collect()
    }

    /// What the keys work on: the selection, or the open conversation.
    pub fn targets(&self, cx: &App) -> Vec<String> {
        match self.selected(cx) {
            none if none.is_empty() => self.open_thread().map(|thread| thread.id.clone()).into_iter().collect(),
            selected => selected,
        }
    }

    pub fn check(&mut self, id: &str, on: bool) {
        self.checked.retain(|one| one != id);
        if on {
            self.checked.push(id.to_owned());
        }
    }

    /// Goes `by` rows down the list from the open conversation, no further than its ends.
    pub fn step(&mut self, by: isize, cx: &App) {
        let ids = self.shown_ids(cx);
        let at = ids.iter().position(|id| Some(id.as_str()) == self.open_id());
        let to = at.map_or(0, |at| at.saturating_add_signed(by).min(ids.len().saturating_sub(1)));
        self.open(ids.get(to).map(String::as_str));
    }

    /// Where the reader goes once the open conversation leaves the list: the next one in it, the one
    /// before the last, or the list alone. Asked before it leaves.
    pub fn after_open(&self, cx: &App) -> Option<String> {
        let mut ids = self.shown_ids(cx);
        let at = ids.iter().position(|id| Some(id.as_str()) == self.open_id());
        let next = match at {
            Some(at) if at + 1 < ids.len() => at + 1,
            Some(at) => at.checked_sub(1)?,
            None => 0,
        };
        (next < ids.len()).then(|| ids.swap_remove(next))
    }

    /// Does something to the open conversation that takes it out of the list, and goes on to the next.
    pub fn leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &[String], &mut Window, &mut Context<Self>),
    ) {
        let Some(id) = self.open_thread().map(|thread| thread.id.clone()) else {
            return;
        };
        let next = self.after_open(cx);
        act(self, &[id], window, cx);
        self.open(next.as_deref());
    }

    /// Does something to what the keys work on, lets the selection go, and goes on where the open
    /// conversation was among them.
    pub fn leave_all(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &[String], &mut Window, &mut Context<Self>),
    ) {
        let targets = self.targets(cx);
        let open = self.open_id().is_some_and(|open| targets.iter().any(|id| id == open));
        let next = self.after_open(cx);
        act(self, &targets, window, cx);
        self.checked.clear();
        if open {
            self.open(next.as_deref());
        }
    }

    /// The signature's editor, following what the settings are put back to.
    pub fn signature(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        let kept = SharedString::from(self.prefs.signature.clone());
        if self.signature.read(cx).value() != kept {
            self.signature.update(cx, |text, cx| text.set_value(kept, window, cx));
        }
        self.signature.clone()
    }

    /// The list's share of the page, for where a conversation is read.
    pub fn share(&mut self) -> &mut Option<f32> {
        match self.prefs.pane {
            Pane::Below => &mut self.shares.below,
            _ => &mut self.shares.right,
        }
    }
}

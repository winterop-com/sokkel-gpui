//! What the reader does to conversations, each said in a toast and most of them undone from it.

use gpui::{Context, Window};
use sokkel_gpui::Toast;

use crate::app::{Hand, Mail};
use crate::model::{Folder, Thread};
use crate::words::counted;

impl Mail {
    /// Says what was done, with an undo that puts the conversations back where they were.
    fn said(&self, what: String, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let before: Vec<(String, Folder, Option<i64>)> = self
            .chosen(ids)
            .map(|thread| (thread.id.clone(), thread.folder, thread.snoozed_until))
            .collect();
        let undo = Hand::new(cx).press(move |app, _, _| {
            for (id, folder, until) in &before {
                app.post.change(std::slice::from_ref(id), |thread| {
                    (thread.folder, thread.snoozed_until) = (*folder, *until);
                });
            }
        });
        Toast::new(format!("{} {what}", counted(ids.len(), "conversation")))
            .action("Undo", undo)
            .show(window, cx);
    }

    /// The conversations with these ids.
    pub fn chosen<'a>(&'a self, ids: &'a [String]) -> impl Iterator<Item = &'a Thread> {
        self.post
            .threads
            .rows()
            .iter()
            .filter(|thread| ids.contains(&thread.id))
    }

    pub fn move_to(&mut self, ids: &[String], folder: Folder, window: &mut Window, cx: &mut Context<Self>) {
        let what = match folder {
            Folder::Inbox => "moved to the inbox",
            Folder::Archive => "archived",
            Folder::Trash => "moved to the trash",
            Folder::Sent => "moved",
        };
        self.said(what.to_owned(), ids, window, cx);
        self.post
            .change(ids, |thread| (thread.folder, thread.snoozed_until) = (folder, None));
    }

    /// Deletes conversations for good, from the trash.
    pub fn destroy(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        for id in ids {
            self.post.threads.remove(id).ok();
        }
        Toast::new(format!("{} deleted forever", counted(ids.len(), "conversation"))).show(window, cx);
    }

    /// Moves conversations to the trash, or out of it for good.
    pub fn delete(&mut self, ids: &[String], forever: bool, window: &mut Window, cx: &mut Context<Self>) {
        match forever {
            true => self.destroy(ids, window, cx),
            false => self.move_to(ids, Folder::Trash, window, cx),
        }
    }

    pub fn set_unread(&mut self, ids: &[String], unread: bool) {
        self.post.change(ids, |thread| thread.unread = unread);
        self.read_open();
    }

    pub fn set_starred(&mut self, ids: &[String], starred: bool) {
        self.post.change(ids, |thread| thread.starred = starred);
    }

    /// Whether every one of these wears the label.
    pub fn all_wear(&self, ids: &[String], label: &str) -> bool {
        let mut chosen = self.chosen(ids).peekable();
        chosen.peek().is_some() && chosen.all(|thread| thread.labels.iter().any(|one| one == label))
    }

    /// Puts a label on every one, or takes it off when they all wear it.
    pub fn toggle_label(&mut self, ids: &[String], label: &str) {
        let off = self.all_wear(ids, label);
        self.post.change(ids, |thread| {
            thread.labels.retain(|one| one != label);
            if !off {
                thread.labels.push(label.to_owned());
            }
        });
    }

    pub fn add_label(&mut self, ids: &[String], label: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.post.change(ids, |thread| {
            if !thread.labels.iter().any(|one| one == label) {
                thread.labels.push(label.to_owned());
            }
        });
        Toast::new(format!("{} labeled {label}", counted(ids.len(), "conversation"))).show(window, cx);
    }

    /// Out of the inbox until a moment.
    pub fn snooze(&mut self, ids: &[String], until: i64, window: &mut Window, cx: &mut Context<Self>) {
        let what = format!("snoozed until {}", self.clock(cx).ahead(until));
        self.said(what, ids, window, cx);
        self.post.change(ids, |thread| {
            thread.snoozed_until = Some(until);
            if thread.folder == Folder::Trash {
                thread.folder = Folder::Inbox;
            }
        });
    }

    pub fn unsnooze(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        self.post.change(ids, |thread| thread.snoozed_until = None);
        let words = format!("{} back in the inbox", counted(ids.len(), "conversation"));
        Toast::new(words).show(window, cx);
    }

    /// Throws away the drafts with these ids.
    pub fn discard(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        for id in ids {
            self.post.drafts.remove(id).ok();
        }
        Toast::new(format!("{} discarded", counted(ids.len(), "draft"))).show(window, cx);
    }
}

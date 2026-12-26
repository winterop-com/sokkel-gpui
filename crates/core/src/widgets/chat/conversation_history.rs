//! Conversation history (sokkel-ui `ConversationHistory`): the list of conversations beside a chat.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, Focusable as _, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{Enter, Escape};

use super::writing::Hear;
use crate::dates::{hour_minute, medium_day, short_day};
use crate::{
    Cell, Column, ColumnAlign, ConfirmDialog, ControlSize, DialogConfirm, Fielded, InputEvent, InputState, RowAction,
    Table, TableGroup, TextExt, TextField, TextRole, Weight, Zone, icons, locale, now, phrase, tokens, word, zone,
};

/// One conversation of a [`ConversationHistory`].
#[derive(Clone, Debug, PartialEq)]
pub struct ConversationEntry {
    id: SharedString,
    title: SharedString,
    time: i64,
    pinned: bool,
}

impl ConversationEntry {
    /// `time` is the time of the last activity, in milliseconds since the epoch.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, time: i64) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            time,
            pinned: false,
        }
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    fn group(&self, now: i64, zone: &Zone) -> &'static str {
        if self.pinned {
            "pinned"
        } else if zone.day_at(self.time) >= zone.day_at(now) {
            "today"
        } else {
            "earlier"
        }
    }
}

/// The time a conversation shows: the hour today, the day this year, the date before.
fn time_words(time: i64, now: i64, locale: &str, zone: &Zone) -> String {
    let (day, today) = (zone.day_at(time), zone.day_at(now));
    if day >= today {
        hour_minute(time, locale, zone)
    } else if day.ymd().0 == today.ymd().0 {
        short_day(day, locale)
    } else {
        medium_day(day, locale)
    }
}

/// What is asked of one conversation.
#[derive(Default)]
struct Asked {
    renaming: Option<SharedString>,
    deleting: Option<SharedString>,
}

/// The conversations with the newest first, below Pinned, Today and Earlier. The current one has a mark. The menu of a
/// conversation renames it in its place, pins it, and deletes it after the user confirms in a dialog. The pin is also a
/// button on its row. The list fills the height of its container.
///
/// An action shows only if the app gives its function: rename, pin or delete.
#[derive(IntoElement)]
pub struct ConversationHistory {
    id: ElementId,
    entries: Vec<ConversationEntry>,
    current: Option<SharedString>,
    framed: bool,
    select: Option<Hear<SharedString>>,
    rename: Option<Hear<(SharedString, SharedString)>>,
    pin: Option<Hear<(SharedString, bool)>>,
    delete: Option<Hear<SharedString>>,
}

impl ConversationHistory {
    pub fn new(id: impl Into<ElementId>, entries: impl IntoIterator<Item = ConversationEntry>) -> Self {
        Self {
            id: id.into(),
            entries: entries.into_iter().collect(),
            current: None,
            framed: true,
            select: None,
            rename: None,
            pin: None,
            delete: None,
        }
    }

    /// The conversation that shows in the chat.
    pub fn current(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.current = id.into();
        self
    }

    /// Makes the list a column at the edge of a window. It has a vertical line at its end in place of a box around it.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }

    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// Adds Rename. Called with the conversation and its new title.
    pub fn on_rename(
        mut self,
        rename: impl Fn(&(SharedString, SharedString), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.rename = Some(Rc::new(rename));
        self
    }

    /// Adds Pin and Unpin. Called with the conversation, and with true to pin it.
    pub fn on_pin(mut self, pin: impl Fn(&(SharedString, bool), &mut Window, &mut App) + 'static) -> Self {
        self.pin = Some(Rc::new(pin));
        self
    }

    /// Adds Delete. Called after the user confirms in the dialog.
    pub fn on_delete(mut self, delete: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.delete = Some(Rc::new(delete));
        self
    }
}

fn actions(
    entry: &ConversationEntry,
    asked: &Entity<Asked>,
    renames: bool,
    pin: Option<&Hear<(SharedString, bool)>>,
    deletes: bool,
    words: &Words,
) -> Vec<RowAction> {
    let mut list = Vec::new();
    if let Some(pin) = pin.cloned() {
        let (label, icon) = if entry.pinned {
            (&words.unpin, icons::PIN_OFF)
        } else {
            (&words.pin, icons::PIN)
        };
        let next = (entry.id.clone(), !entry.pinned);
        list.push(
            RowAction::new(label.clone(), move |window, cx| pin(&next, window, cx))
                .icon(icon)
                .inline(),
        );
    }
    let ask = |set: fn(&mut Asked, SharedString)| {
        let (asked, id) = (asked.clone(), entry.id.clone());
        move |_: &mut Window, cx: &mut App| {
            asked.update(cx, |asked, cx| {
                set(asked, id.clone());
                cx.notify();
            })
        }
    };
    if renames {
        let act = ask(|asked, id| asked.renaming = Some(id));
        list.push(RowAction::new(words.rename.clone(), act).icon(icons::PENCIL_LINE));
    }
    if deletes {
        let act = ask(|asked, id| asked.deleting = Some(id));
        let delete = RowAction::new(words.delete.clone(), act)
            .icon(icons::TRASH_2)
            .destructive();
        list.push(if list.is_empty() { delete } else { delete.apart() });
    }
    list
}

/// What the rows' menus say, read once for them all.
struct Words {
    pin: SharedString,
    unpin: SharedString,
    rename: SharedString,
    delete: SharedString,
}

impl RenderOnce for ConversationHistory {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let asked = window.use_keyed_state((self.id.clone(), "asked"), cx, |_, _| Asked::default());
        let say = |id: &str| word(cx, &format!("conversationHistory.{id}"));
        let words = Words {
            pin: say("pin"),
            unpin: say("unpin"),
            rename: say("rename"),
            delete: say("delete"),
        };
        let (now, zone) = (now(cx), zone(cx));
        let mut entries = self.entries;
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.time));

        let doomed = asked.read(cx).deleting.clone();
        let doomed = doomed.and_then(|id| entries.iter().find(|entry| entry.id == id).cloned());
        let confirm = self.delete.clone().zip(doomed).map(|(delete, entry)| {
            let forget = |asked: &Entity<Asked>, cx: &mut App| {
                asked.update(cx, |asked, cx| {
                    asked.deleting = None;
                    cx.notify();
                })
            };
            let (done, closed) = (asked.clone(), asked.clone());
            let question = phrase(
                cx,
                "conversationHistory.deleteQuestion",
                &[("title", entry.title.clone().into())],
            );
            let act = DialogConfirm::new(say("delete"), move |_, window, cx| {
                forget(&done, cx);
                delete(&entry.id, window, cx);
            });
            ConfirmDialog::new((self.id.clone(), "delete"), question, act.destructive())
                .detail(say("deleteDetail"))
                .on_close(move |_, _, cx| forget(&closed, cx))
        });

        let title = {
            let (asked, rename, current) = (asked.clone(), self.rename.clone(), self.current.clone());
            Column::drawn("title", say("title"), move |entry: &ConversationEntry, window, cx| {
                if let Some(rename) = rename.clone()
                    && asked.read(cx).renaming.as_ref() == Some(&entry.id)
                {
                    return Cell::element(Rename {
                        entry: entry.clone(),
                        asked: asked.clone(),
                        rename,
                    });
                }
                let t = tokens(window, cx);
                let marked = current.as_ref() == Some(&entry.id);
                Cell::element(
                    div()
                        .min_w_0()
                        .truncate()
                        .when(marked, |title| title.weight(&t, Weight::Medium))
                        .child(entry.title.clone()),
                )
            })
            .share(px(0.0), 1.0)
        };
        let time = {
            let zone = zone.clone();
            Column::drawn("time", "", move |entry: &ConversationEntry, window, cx| {
                let t = tokens(window, cx);
                Cell::element(
                    div()
                        .text_role(&t, TextRole::Xs)
                        .text_color(t.color("muted-foreground"))
                        .child(time_words(entry.time, now, locale(cx), &zone)),
                )
            })
            .content()
            .align(ColumnAlign::End)
        };
        let mut table = Table::new(
            self.id.clone(),
            say("title"),
            entries,
            |entry| entry.id.clone(),
            [title, time],
        )
        .list()
        .named(|entry| entry.title.clone())
        .no_heads()
        .stack_below(None)
        .min_width(None)
        .fixed_columns()
        .fill()
        .group_by(move |entry| entry.group(now, &zone))
        .groups(["pinned", "today", "earlier"].map(|group| TableGroup::new(group, say(group))))
        .opened(self.current)
        .empty(say("empty"));
        if !self.framed {
            table = table.unframed();
        }
        if let Some(select) = self.select {
            let asked = asked.clone();
            table = table.on_open(move |entry, window, cx| {
                if asked.read(cx).renaming.as_ref() != Some(&entry.id) {
                    select(&entry.id, window, cx);
                }
            });
        }
        let (renames, pin, deletes) = (self.rename.is_some(), self.pin, self.delete.is_some());
        if renames || pin.is_some() || deletes {
            table = table
                .actions(move |entry| actions(entry, &asked, renames, pin.as_ref(), deletes, &words))
                .actions_on_hover();
        }
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .when(!self.framed, |column| {
                column.border_r_1().border_color(t.color("border-strong"))
            })
            .child(table)
            .children(confirm)
    }
}

/// The title being changed in place: Enter or leaving it keeps it, Escape puts it back.
#[derive(IntoElement)]
struct Rename {
    entry: ConversationEntry,
    asked: Entity<Asked>,
    rename: Hear<(SharedString, SharedString)>,
}

struct Draft {
    input: Entity<InputState>,
    _heard: Subscription,
}

impl RenderOnce for Rename {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::from((ElementId::from("rename"), self.entry.id.clone()));
        let close = {
            let asked = self.asked.clone();
            move |cx: &mut App| {
                asked.update(cx, |asked, cx| {
                    let open = asked.renaming.take().is_some();
                    cx.notify();
                    open
                })
            }
        };
        let title = self.entry.title.clone();
        let (close, entry, rename) = (Rc::new(close), self.entry, self.rename);
        let keep = {
            let close = close.clone();
            Rc::new(move |input: &Entity<InputState>, window: &mut Window, cx: &mut App| {
                let title = input.read(cx).value().trim().to_owned();
                // Enter closes it, and the blur that follows has nothing more to keep
                if close(cx) && !title.is_empty() && title != entry.title.as_ref() {
                    rename(&(entry.id.clone(), title.into()), window, cx);
                }
            })
        };
        let left = keep.clone();
        let draft = window.use_keyed_state(id, cx, move |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
            input.update(cx, |input, cx| {
                input.select_all(window, cx);
                input.focus_handle(cx).focus(window, cx);
            });
            let heard = cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                if matches!(event, InputEvent::Blur) {
                    left(input, window, cx);
                }
            });
            Draft { input, _heard: heard }
        });
        let input = draft.read(cx).input.clone();
        let typed = input.clone();
        div()
            .id("rename")
            .w_full()
            .capture_action(move |_: &Enter, window, cx| {
                cx.stop_propagation();
                keep(&typed, window, cx);
            })
            .capture_action(move |_: &Escape, _, cx| {
                cx.stop_propagation();
                close(cx);
            })
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                TextField::new(&input, word(cx, "conversationHistory.title"))
                    .hide_label()
                    .size(ControlSize::Sm),
            )
    }
}

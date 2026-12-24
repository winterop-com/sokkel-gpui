//! What stands around the pages: the rail with the mailboxes and the labels, which take dropped
//! conversations, the trail, the palette and the window's keys.

use gpui::{Context, IntoElement, Render, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, Crumb, DragData, Icon, IconButton, NotFound, PaletteCommand, PaletteFilter,
    PaletteGroup, Rail, RailEntry, RailGroup, Shell, ShellPage, Shortcut, Tokens, TopBar, icons, listen,
    place_commands, tokens,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, Mail};
use crate::model::{DraftMode, Folder, LABELS, ME, Mailbox, Thread, View};
use crate::pages::{self, CONVERSATION};
use crate::{compose, menus, settings};

fn icon(mailbox: Mailbox) -> Icon {
    match mailbox {
        Mailbox::Inbox => icons::INBOX,
        Mailbox::Starred => icons::STAR,
        Mailbox::Snoozed => icons::CLOCK,
        Mailbox::Sent => icons::SEND,
        Mailbox::Drafts => icons::FILE,
        Mailbox::Archive => icons::ARCHIVE,
        Mailbox::Trash => icons::TRASH_2,
    }
}

/// An entry that does something to the conversations let go on it: the whole selection where the one
/// dragged is in it.
fn takes(
    entry: RailEntry,
    hand: &Hand,
    act: impl Fn(&mut Mail, &[String], &mut Window, &mut Context<Mail>) + 'static,
) -> RailEntry {
    entry.on_drop(
        |drag| drag.kind == CONVERSATION,
        hand.hear(move |app, drag: &DragData, window, cx| {
            let selected = app.selected(cx);
            let ids = match selected.iter().any(|id| *id == drag.id) {
                true => selected,
                false => vec![drag.id.to_string()],
            };
            act(app, &ids, window, cx);
        }),
    )
}

impl Mail {
    fn places(&self, hand: &Hand, t: &Tokens, cx: &Context<Self>) -> [RailGroup; 3] {
        let now = self.clock(cx).now;
        let threads = self.post.threads.rows();
        let unread = |keep: &dyn Fn(&Thread) -> bool| {
            let waiting = |thread: &&Thread| {
                thread.unread && thread.folder != Folder::Trash && !thread.snoozed(now) && keep(thread)
            };
            threads.iter().filter(waiting).count()
        };
        let shown = self.view();
        let entry = |view: View, icon: Icon, count: usize| {
            let go = hand.go(view.path(None));
            let entry = RailEntry::new(view.path(None), view.name().to_owned())
                .icon(icon)
                .active(shown.as_ref() == Some(&view))
                .on_go(move |_, window, cx| go(window, cx));
            if count > 0 { entry.count(count) } else { entry }
        };
        let mailboxes = Mailbox::ALL.map(|mailbox| {
            let count = match mailbox {
                Mailbox::Inbox => unread(&|thread| thread.folder == Folder::Inbox),
                Mailbox::Drafts => {
                    let drafts = self.post.drafts.rows().iter();
                    drafts.filter(|draft| draft.send_at.is_none()).count()
                }
                Mailbox::Snoozed => {
                    let asleep = |thread: &&Thread| thread.snoozed(now) && thread.folder != Folder::Trash;
                    threads.iter().filter(asleep).count()
                }
                _ => 0,
            };
            let entry = entry(View::Mailbox(mailbox), icon(mailbox), count);
            let folder = match mailbox {
                Mailbox::Starred => return takes(entry, hand, |app, ids, _, _| app.set_starred(ids, true)),
                Mailbox::Inbox => Folder::Inbox,
                Mailbox::Archive => Folder::Archive,
                Mailbox::Trash => Folder::Trash,
                _ => return entry,
            };
            takes(entry, hand, move |app, ids, window, cx| {
                app.move_to(ids, folder, window, cx);
            })
        });
        let labels = LABELS.map(|(label, color)| {
            let count = unread(&|thread| thread.labels.iter().any(|one| one == label));
            let entry = entry(View::Label(label.to_owned()), icons::CIRCLE, count).dot(t.color(color));
            takes(entry, hand, move |app, ids, window, cx| {
                app.add_label(ids, label, window, cx)
            })
        });
        let go = hand.go("settings");
        let settings = RailEntry::new("settings", "Settings")
            .icon(icons::SETTINGS)
            .description("Reading, writing, look")
            .on_go(move |_, window, cx| go(window, cx));
        [
            RailGroup::new("mailboxes", mailboxes),
            RailGroup::new("labels", labels).title("Labels"),
            RailGroup::new("system", [settings]),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &Context<Self>) -> Vec<PaletteGroup> {
        let compose = hand.act(|app, window, cx| app.compose_new(window, cx));
        let keys = hand.act(|app, _, _| app.frame.shortcuts = true);
        let own = [
            PaletteCommand::new("compose", "New message", compose).icon(icons::SQUARE_PEN),
            PaletteCommand::new("shortcuts", "Keyboard shortcuts", keys).icon(icons::KEYBOARD),
        ];
        let places = place_commands(places, cx).into_iter();
        [PaletteGroup::new("Mail", own).rank(1)]
            .into_iter()
            .chain(places.map(|group| group.title("Go to")))
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn keys(&self, hand: &Hand, cx: &Context<Self>) -> Vec<Shortcut> {
        let key = |keys: &str, label: &str, group: &'static str, act| {
            let act: fn(&mut Mail, &mut Window, &mut Context<Mail>) = act;
            Shortcut::new(keys, hand.act(act)).label(label.to_owned()).group(group)
        };
        let mut keys = vec![key("c", "New message", "Writing", |app, window, cx| {
            app.compose_new(window, cx);
        })];
        let going = [
            ("g i", Mailbox::Inbox),
            ("g s", Mailbox::Starred),
            ("g t", Mailbox::Sent),
            ("g d", Mailbox::Drafts),
            ("g a", Mailbox::Archive),
        ];
        keys.extend(going.map(|(keys, mailbox)| {
            Shortcut::new(keys, hand.go(mailbox.id()))
                .label(format!("Go to {}", mailbox.name()))
                .group("Going")
        }));
        let Some(view) = self.view().filter(|view| !view.is(Mailbox::Drafts)) else {
            return keys;
        };
        let list = "Conversations";
        keys.extend([
            key("j", "Open the next conversation", list, |app, _, cx| app.step(1, cx)),
            key("k", "Open the previous conversation", list, |app, _, cx| {
                app.step(-1, cx)
            }),
            key("u", "Back to the list", list, |app, _, _| app.open(None)),
        ]);
        if self.open_thread().is_some() {
            keys.push(key("x", "Select the open conversation", list, |app, _, _| {
                if let Some(id) = app.open_id().map(str::to_owned) {
                    let on = app.checked.contains(&id);
                    app.check(&id, !on);
                }
            }));
        }
        if !self.targets(cx).is_empty() {
            let trash = view.is(Mailbox::Trash);
            let delete = hand.act(move |app, window, cx| {
                app.leave_all(window, cx, |app, ids, window, cx| app.delete(ids, trash, window, cx));
            });
            keys.extend([
                key("e", "Archive", "Actions", |app, window, cx| {
                    app.leave_all(window, cx, |app, ids, window, cx| {
                        app.move_to(ids, Folder::Archive, window, cx);
                    });
                }),
                Shortcut::new("#", delete).label("Delete").group("Actions"),
                key("s", "Star or remove the star", "Actions", |app, _, cx| {
                    let ids = app.targets(cx);
                    let starred = app.chosen(&ids).all(|thread| thread.starred);
                    app.set_starred(&ids, !starred);
                }),
                key("shift-u", "Mark as unread", "Actions", |app, _, cx| {
                    let ids = app.targets(cx);
                    if app.selected(cx).is_empty() {
                        app.open(None);
                    }
                    app.set_unread(&ids, true);
                }),
                key("shift-i", "Mark as read", "Actions", |app, _, cx| {
                    let ids = app.targets(cx);
                    app.set_unread(&ids, false);
                }),
            ]);
        }
        if self.open_thread().is_some() {
            keys.extend([
                key("r", "Reply", "Writing", |app, window, cx| {
                    app.compose_from(DraftMode::Reply, window, cx);
                }),
                key("a", "Reply all", "Writing", |app, window, cx| {
                    app.compose_from(DraftMode::All, window, cx);
                }),
                key("f", "Forward", "Writing", |app, window, cx| {
                    app.compose_from(DraftMode::Forward, window, cx);
                }),
            ]);
        }
        keys
    }

    fn top(&self, hand: &Hand, t: &Tokens) -> TopBar {
        let crumb = |label: String, path: String| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let view = self.view();
        let place = view.map(|view| crumb(view.name().to_owned(), view.path(None)));
        let trail = [crumb("Mail".to_owned(), "inbox".to_owned())].into_iter().chain(place);
        let compose = hand.press(|app, window, cx| app.compose_new(window, cx));
        let compose = match t.phone {
            true => IconButton::new("compose", icons::SQUARE_PEN, "New message")
                .variant(ButtonVariant::Default)
                .on_click(compose)
                .into_any_element(),
            false => Button::new("compose", "New message")
                .size(ControlSize::Sm)
                .icon(icons::SQUARE_PEN)
                .on_click(compose)
                .into_any_element(),
        };
        TopBar::new("top").trail(trail).action(compose)
    }
}

impl Render for Mail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let t = tokens(window, cx);
        listen("keys", self.keys(&hand, cx), window, cx);
        let places = self.places(&hand, &t, cx);
        let commands = self.commands(&places, &hand, cx);
        let page = match self.view() {
            Some(view) => div()
                .size_full()
                .child(pages::draw(self, &view, &hand, window, cx))
                .into_any_element(),
            None => {
                let home = hand.press(|app, _, _| app.go("inbox"));
                ShellPage::new()
                    .child(NotFound::new("missing", self.frame.path.join("/")).on_home(home))
                    .into_any_element()
            }
        };
        let (home, account) = (hand.go("inbox"), hand.clone());
        let rail = Rail::new("rail", "Mail", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| {
                account_menu(room, "ada", &account)
                    .location(ME)
                    .on_shortcuts(account.act(|app, _, _| app.frame.shortcuts = true))
            });
        let shell = Shell::new("mail")
            .rail(rail)
            .top(self.top(&hand, &t))
            .route(self.frame.path.join("/"))
            .shortcuts_open(self.frame.shortcuts)
            .on_shortcuts_open_change(hand.hear(|app, open: &bool, _, _| app.frame.shortcuts = *open))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        let settings = self
            .frame
            .settings
            .clone()
            .map(|section| settings::draw(self, section, &hand, window, cx));
        div()
            .size_full()
            .child(shell.child(page))
            .children(settings)
            .children(pages::shown(self, &hand))
            .children(pages::emptying(self, &hand, cx))
            .children(menus::picker(self, &hand, cx))
            .children(compose::draw(self, &hand, window, cx))
            .children(reset_question(&self.frame, &hand))
    }
}

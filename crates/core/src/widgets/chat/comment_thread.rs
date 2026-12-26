//! Comments under a post or a video (sokkel-ui `CommentThread`). Each comment shows its author, its likes and its
//! replies, which fold below it. A field to write a comment is also here.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, Focusable as _, SharedString, Subscription, Window, div, prelude::*, px,
    relative,
};
use gpui_base::input::{Enter, Escape};

use super::writing::Hear;
use crate::widgets::RELAXED;
use crate::{
    Align, AvatarSize, Button, ControlSize, Fielded as _, IconButton, InputEvent, KindColor, Menu, MenuItem,
    PersonAvatar, Place, Reaction, ReactionBar, ReactionChips, ReactionPopover, Side, TextExt as _, TextField,
    TextRole, TextareaState, Weight, col, icons, phrase, row, tokens, word,
};

/// A field to write a comment, beside the writer's picture. The field grows with the text. Its buttons show after the
/// user types something. With `on_cancel`, they always show, as in the field for a reply.
#[derive(IntoElement)]
pub struct CommentComposer {
    id: ElementId,
    author: PersonAvatar,
    small: bool,
    takes_focus: bool,
    placeholder: Option<SharedString>,
    submit_words: Option<SharedString>,
    submit: Option<Hear<SharedString>>,
    cancel: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl CommentComposer {
    /// `author` is the picture of the person who writes.
    pub fn new(id: impl Into<ElementId>, author: PersonAvatar) -> Self {
        Self {
            id: id.into(),
            author,
            small: false,
            takes_focus: false,
            placeholder: None,
            submit_words: None,
            submit: None,
            cancel: None,
        }
    }

    /// The small size, for a field below the comment that it answers.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Puts the caret in the field when it shows.
    pub fn takes_focus(mut self) -> Self {
        self.takes_focus = true;
        self
    }

    /// The text in the empty field, which is also its name for a screen reader.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The words on the send button.
    pub fn submit_words(mut self, words: impl Into<SharedString>) -> Self {
        self.submit_words = Some(words.into());
        self
    }

    /// Called with the text, which is never empty. The field then becomes empty. Enter with Command or Control also
    /// sends.
    pub fn on_submit(mut self, submit: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.submit = Some(Rc::new(submit));
        self
    }

    /// Called on Escape and Cancel, for a field that the user opened. Without it, Cancel empties the field.
    pub fn on_cancel(mut self, cancel: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }
}

struct Draft {
    area: Entity<TextareaState>,
    _heard: Subscription,
}

impl RenderOnce for CommentComposer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let takes_focus = self.takes_focus;
        let draft = window.use_keyed_state((self.id.clone(), "draft"), cx, |window, cx| {
            let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 9));
            if takes_focus {
                // at once: the button that opened it may be drawn no more
                area.focus_handle(cx).focus(window, cx);
            }
            Draft {
                _heard: cx.subscribe(&area, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
                area,
            }
        });
        let area = draft.read(cx).area.clone();
        let text = area.read(cx).value();
        let written = !text.trim().is_empty();
        let placeholder = self
            .placeholder
            .unwrap_or_else(|| word(cx, "commentComposer.placeholder"));
        let empties = {
            let (area, draft) = (area.clone(), draft.clone());
            move |window: &mut Window, cx: &mut App| {
                area.update(cx, |area, cx| area.set_value("", window, cx));
                // a text set by hand tells no change
                draft.update(cx, |_, cx| cx.notify());
            }
        };
        let send = {
            let (area, submit, empties) = (area.clone(), self.submit, empties.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let text = area.read(cx).value();
                if text.trim().is_empty() {
                    return;
                }
                empties(window, cx);
                if let Some(submit) = &submit {
                    submit(&text, window, cx);
                }
            })
        };
        let opened = self.cancel.is_some();
        let cancel = {
            let cancel = self.cancel;
            Rc::new(move |window: &mut Window, cx: &mut App| {
                empties(window, cx);
                if let Some(cancel) = &cancel {
                    cancel(window, cx);
                }
            })
        };
        let (entered, escaped) = (send.clone(), cancel.clone());
        let field = div()
            .w_full()
            .capture_action(move |key: &Enter, window, cx| {
                if key.secondary {
                    cx.stop_propagation();
                    entered(window, cx);
                }
            })
            .when(opened, |field| {
                field.capture_action(move |_: &Escape, window, cx| {
                    cx.stop_propagation();
                    escaped(window, cx);
                })
            })
            .child(
                TextField::area(&area, placeholder.clone())
                    .hide_label()
                    .placeholder(placeholder)
                    .rows(1)
                    .max_rows(9),
            );
        let buttons = (opened || !text.is_empty()).then(|| {
            let send_words = self.submit_words.unwrap_or_else(|| word(cx, "commentComposer.submit"));
            row()
                .flex_wrap()
                .justify_end()
                .gap(px(8.0))
                .child(
                    Button::new("cancel", word(cx, "commentComposer.cancel"))
                        .ghost()
                        .size(ControlSize::Sm)
                        .on_click(move |_, window, cx| cancel(window, cx)),
                )
                .child(
                    Button::new("submit", send_words)
                        .size(ControlSize::Sm)
                        .disabled(!written)
                        .on_click(move |_, window, cx| send(window, cx)),
                )
        });
        row()
            .id(self.id)
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(12.0))
            .child(face(self.author, self.small))
            .child(col().flex_1().min_w_0().gap(px(8.0)).child(field).children(buttons))
    }
}

fn face(person: PersonAvatar, small: bool) -> PersonAvatar {
    person.size(if small { AvatarSize::Sm } else { AvatarSize::Md })
}

/// One comment under a post or a video, and the replies to it, to any depth.
pub struct ThreadComment {
    id: SharedString,
    author: SharedString,
    color: Option<KindColor>,
    body: SharedString,
    time: Option<AnyElement>,
    likes: Option<SharedString>,
    liked: bool,
    disliked: bool,
    pinned: bool,
    creator: bool,
    edited: bool,
    reactions: Vec<Reaction>,
    replies: Vec<ThreadComment>,
}

impl ThreadComment {
    pub fn new(id: impl Into<SharedString>, author: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            author: author.into(),
            color: None,
            body: body.into(),
            time: None,
            likes: None,
            liked: false,
            disliked: false,
            pinned: false,
            creator: false,
            edited: false,
            reactions: Vec::new(),
            replies: Vec::new(),
        }
    }

    pub fn color(mut self, color: impl Into<Option<KindColor>>) -> Self {
        self.color = color.into();
        self
    }

    /// The time of the comment: words, or a [`crate::RelativeTime`].
    pub fn time(mut self, time: impl IntoElement) -> Self {
        self.time = Some(time.into_any_element());
        self
    }

    /// The number of people who like the comment, as the app writes it: "1.2K".
    pub fn likes(mut self, likes: impl Into<Option<SharedString>>) -> Self {
        self.likes = likes.into();
        self
    }

    pub fn liked(mut self, liked: bool) -> Self {
        self.liked = liked;
        self
    }

    pub fn disliked(mut self, disliked: bool) -> Self {
        self.disliked = disliked;
        self
    }

    /// The owner of the thread keeps the comment at the top. A line above the comment shows this.
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// The comment is by the owner of the post or the video. A mark beside the name shows this.
    pub fn creator(mut self, creator: bool) -> Self {
        self.creator = creator;
        self
    }

    pub fn edited(mut self, edited: bool) -> Self {
        self.edited = edited;
        self
    }

    /// The reactions to the comment. They show if the thread has `on_reaction`.
    pub fn reactions(mut self, reactions: impl IntoIterator<Item = Reaction>) -> Self {
        self.reactions = reactions.into_iter().collect();
        self
    }

    pub fn replies(mut self, replies: impl IntoIterator<Item = ThreadComment>) -> Self {
        self.replies = replies.into_iter().collect();
        self
    }
}

type Answer = Rc<dyn Fn(&SharedString, &SharedString, &mut Window, &mut App)>;
type React = Rc<dyn Fn(&SharedString, &str, &str, &mut Window, &mut App)>;
type Items = Rc<dyn Fn(&SharedString, &App) -> Vec<MenuItem>>;

/// What every comment of a thread shares.
#[derive(Clone, Default)]
struct Shared {
    viewer: Option<(SharedString, Option<KindColor>)>,
    pinned_by: Option<SharedString>,
    open: Vec<SharedString>,
    like: Option<Hear<SharedString>>,
    dislike: Option<Hear<SharedString>>,
    reply: Option<Answer>,
    react: Option<React>,
    menu: Option<Items>,
}

/// The comments under a post or a video, in the given order. The app keeps the comments. It gets the id of the comment
/// with each like, reply or reaction, and then gives the changed thread back.
#[derive(IntoElement)]
pub struct CommentThread {
    id: ElementId,
    comments: Vec<ThreadComment>,
    shared: Shared,
}

impl CommentThread {
    pub fn new(id: impl Into<ElementId>, comments: impl IntoIterator<Item = ThreadComment>) -> Self {
        Self {
            id: id.into(),
            comments: comments.into_iter().collect(),
            shared: Shared::default(),
        }
    }

    /// The person who replies, shown beside the field for a reply.
    pub fn viewer(mut self, name: impl Into<SharedString>, color: impl Into<Option<KindColor>>) -> Self {
        self.shared.viewer = Some((name.into(), color.into()));
        self
    }

    /// The owner of the thread, whose name shows above a pinned comment.
    pub fn pinned_by(mut self, name: impl Into<SharedString>) -> Self {
        self.shared.pinned_by = Some(name.into());
        self
    }

    /// The comments whose replies are open at the start.
    pub fn open_replies(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.shared.open = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_like(mut self, like: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.shared.like = Some(Rc::new(like));
        self
    }

    pub fn on_dislike(mut self, dislike: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.shared.dislike = Some(Rc::new(dislike));
        self
    }

    /// Adds Reply, which opens a field below a comment. Called with the id of the comment and the text of the reply.
    pub fn on_reply(mut self, reply: impl Fn(&SharedString, &SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.shared.reply = Some(Rc::new(reply));
        self
    }

    /// Adds the reactions. Called with the id of the comment, the emoji that the user adds or removes, and its name.
    /// [`crate::toggle_reaction`] applies the change.
    pub fn on_reaction(mut self, react: impl Fn(&SharedString, &str, &str, &mut Window, &mut App) + 'static) -> Self {
        self.shared.react = Some(Rc::new(react));
        self
    }

    /// The entries of a comment's menu. A comment without entries has no menu.
    pub fn menu(mut self, items: impl Fn(&SharedString, &App) -> Vec<MenuItem> + 'static) -> Self {
        self.shared.menu = Some(Rc::new(items));
        self
    }
}

impl RenderOnce for CommentThread {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let shared = self.shared;
        let items = self.comments.into_iter().map(move |comment| CommentItem {
            comment,
            reply: false,
            shared: shared.clone(),
        });
        col().id(self.id).w_full().min_w_0().gap(px(24.0)).children(items)
    }
}

#[derive(IntoElement)]
struct CommentItem {
    comment: ThreadComment,
    reply: bool,
    shared: Shared,
}

impl RenderOnce for CommentItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.comment.id.clone(), |window| self.drawn(window, cx))
    }
}

impl CommentItem {
    fn drawn(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let Self { comment, reply, shared } = self;
        let id = comment.id;
        let starts = shared.open.contains(&id);
        let open = window.use_keyed_state("open", cx, |_, _| starts);
        let replying = window.use_keyed_state("replying", cx, |_, _| false);
        let muted = t.color("muted-foreground");
        let items = shared.menu.as_ref().map(|menu| menu(&id, cx)).unwrap_or_default();

        let person = PersonAvatar::new(comment.author.clone());
        let person = match comment.color {
            Some(color) => person.color(color),
            None => person,
        };
        let pinned = comment.pinned.then(|| {
            let words = match &shared.pinned_by {
                Some(by) => phrase(cx, "commentThread.pinned", &[("by", by.into())]),
                None => phrase(cx, "commentThread.pinned", &[("by", "undefined".into())]),
            };
            row()
                .gap(px(4.0))
                .text_role(&t, TextRole::Xs)
                .text_color(muted)
                .child(icons::PIN.size(px(12.0)))
                .child(words)
        });
        let said = row()
            .min_w_0()
            .flex_wrap()
            .gap_x(px(6.0))
            .text_role(&t, TextRole::Xs)
            .text_color(muted)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .weight(&t, Weight::Medium)
                    .text_color(t.color("foreground"))
                    .child(comment.author),
            )
            .when(comment.creator, |line| {
                line.child(
                    div()
                        .px(px(4.0))
                        .rounded(t.radius("mini"))
                        .bg(t.color("muted"))
                        .child(word(cx, "commentThread.creator")),
                )
            })
            .children(comment.time)
            .when(comment.edited, |line| line.child(word(cx, "commentThread.edited")));
        let body = div()
            .w_full()
            .text_role(&t, TextRole::Sm)
            .line_height(relative(RELAXED))
            .child(comment.body);

        let tells = |hear: &Option<Hear<SharedString>>| {
            let (hear, id) = (hear.clone(), id.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(hear) = &hear {
                    hear(&id, window, cx);
                }
            }
        };
        let (like_words, dislike_words) = (word(cx, "commentThread.like"), word(cx, "commentThread.dislike"));
        let ink = if comment.liked { t.color("primary-ink") } else { muted };
        let thumb = if comment.liked {
            icons::THUMBS_UP.filled()
        } else {
            icons::THUMBS_UP
        };
        let like = match comment.likes {
            Some(likes) => Button::new("like", likes.clone())
                .named(format!("{like_words}: {likes}"))
                .ghost()
                .size(ControlSize::Xs)
                .icon(thumb)
                .ink(ink)
                .pressed(comment.liked)
                .on_click(tells(&shared.like))
                .into_any_element(),
            None => IconButton::new("like", thumb, like_words)
                .size(ControlSize::Xs)
                .ink(ink)
                .pressed(comment.liked)
                .on_click(tells(&shared.like))
                .into_any_element(),
        };
        let thumb = if comment.disliked {
            icons::THUMBS_DOWN.filled()
        } else {
            icons::THUMBS_DOWN
        };
        let dislike = IconButton::new("dislike", thumb, dislike_words)
            .size(ControlSize::Xs)
            .pressed(comment.disliked)
            .on_click(tells(&shared.dislike));
        let react = shared.react.clone().map(|react| {
            let id = id.clone();
            let mine = comment
                .reactions
                .iter()
                .filter(|one| one.mine)
                .map(|one| one.id.clone());
            let bar = ReactionBar::new("reactions")
                .selected(mine)
                .on_react(move |picked, window, cx| react(&id, &picked.emoji, &picked.name, window, cx));
            let words = word(cx, "commentThread.react");
            ReactionPopover::new(bar)
                .place(Place::new(Side::Top, Align::Start))
                .trigger(move |handle, _, cx| {
                    IconButton::new("react", icons::SMILE_PLUS, words)
                        .size(ControlSize::Xs)
                        .menu(handle.is_open(cx))
                        .on_click(handle.toggles())
                })
        });
        let chips = shared
            .react
            .clone()
            .filter(|_| !comment.reactions.is_empty())
            .map(|react| {
                let (id, given) = (id.clone(), comment.reactions.clone());
                let chips = ReactionChips::new("given", comment.reactions).on_toggle(move |emoji, window, cx| {
                    let name = given
                        .iter()
                        .find(|one| one.id == *emoji)
                        .map_or(emoji, |one| &one.label);
                    react(&id, emoji, name, window, cx);
                });
                div().mt(px(4.0)).child(chips)
            });
        let answers = shared.reply.is_some().then(|| {
            let replying = replying.clone();
            Button::new("reply", word(cx, "commentThread.reply"))
                .ghost()
                .size(ControlSize::Xs)
                .ink(muted)
                .on_click(move |_, _, cx| {
                    replying.update(cx, |replying, cx| {
                        *replying = true;
                        cx.notify();
                    })
                })
        });
        let acts = row()
            .ml(px(-8.0))
            .gap(px(2.0))
            .child(like)
            .child(dislike)
            .children(react)
            .children(answers);
        let writing = shared.reply.clone().filter(|_| *replying.read(cx)).map(|tell| {
            let (name, color) = shared.viewer.clone().unwrap_or_default();
            let viewer = PersonAvatar::new(name);
            let viewer = match color {
                Some(color) => viewer.color(color),
                None => viewer,
            };
            let words = word(cx, "commentThread.reply");
            let (id, open, sent, left) = (id.clone(), open.clone(), replying.clone(), replying.clone());
            let shut = |replying: &Entity<bool>, cx: &mut App| {
                replying.update(cx, |replying, cx| {
                    *replying = false;
                    cx.notify();
                })
            };
            div().mt(px(4.0)).child(
                CommentComposer::new("answer", viewer)
                    .small()
                    .takes_focus()
                    .placeholder(words.clone())
                    .submit_words(words)
                    .on_submit(move |text, window, cx| {
                        shut(&sent, cx);
                        open.update(cx, |open, _| *open = true);
                        tell(&id, text, window, cx);
                    })
                    .on_cancel(move |_, cx| shut(&left, cx)),
            )
        });
        let shown = *open.read(cx);
        let count = comment.replies.len();
        let turn = (count > 0).then(|| {
            let words = match shown {
                true => word(cx, "commentThread.hideReplies"),
                false => phrase(cx, "commentThread.replies", &[("count", count.into())]),
            };
            row().ml(px(-8.0)).child(
                Button::new("replies", words)
                    .ghost()
                    .size(ControlSize::Xs)
                    .ink(t.color("primary-ink"))
                    .on_click(move |_, _, cx| {
                        open.update(cx, |open, cx| {
                            *open = !shown;
                            cx.notify();
                        })
                    }),
            )
        });
        let replies = (shown && count > 0).then(|| {
            let shared = shared.clone();
            col()
                .mt(px(8.0))
                .gap(px(16.0))
                .children(comment.replies.into_iter().map(move |comment| CommentItem {
                    comment,
                    reply: true,
                    shared: shared.clone(),
                }))
        });
        let menu = (!items.is_empty()).then(|| {
            let words = word(cx, "commentThread.actions");
            Menu::new("menu", items)
                .align(Align::End)
                .min_width(px(160.0))
                .trigger(move |menu, _, cx| {
                    IconButton::new("menu", icons::ELLIPSIS, words)
                        .size(ControlSize::Sm)
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
        });
        row()
            .id(id)
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(12.0))
            .child(face(person, reply))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .children(pinned)
                    .child(said)
                    .child(body)
                    .children(chips)
                    .child(acts)
                    .children(writing)
                    .children(turn)
                    .children(replies),
            )
            .children(menu)
            .into_any_element()
    }
}

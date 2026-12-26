//! Conversation, its start and a thread (sokkel-ui `Conversation`, `ConversationStart`, `ThreadView`): the columns for
//! the messages of a team chat.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::ChatTyping;
use crate::within::within;
use crate::{Icon, TextExt, TextRole, col, row, scroll_area, scroll_state, tokens};

/// Whether a conversation follows its latest message: what brings another into view lets it go.
#[derive(Clone)]
pub(super) struct Follows(pub Rc<Cell<bool>>);

#[derive(Default)]
struct Ends {
    follows: Rc<Cell<bool>>,
    reach: gpui::Pixels,
}

/// The header at the top, the messages that scroll below it, then the line that shows who writes and the composer at
/// the bottom. The conversation opens at its latest message. It stays there when more messages arrive, until the user
/// scrolls up. The column fills the height of its container.
#[derive(IntoElement)]
pub struct Conversation {
    id: ElementId,
    header: Option<AnyElement>,
    typing: Option<SharedString>,
    composer: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Conversation {
    /// A conversation with another id starts at its own latest message.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            typing: None,
            composer: None,
            children: Vec::new(),
        }
    }

    /// The head of the conversation, such as a [`crate::ChannelHeader`].
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// Who writes now, below the messages.
    pub fn typing(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.typing = words.into();
        self
    }

    /// The box at the bottom, such as a [`crate::MessageComposer`].
    pub fn composer(mut self, composer: impl IntoElement) -> Self {
        self.composer = Some(composer.into_any_element());
        self
    }
}

impl ParentElement for Conversation {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Conversation {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let area = ElementId::from((self.id.clone(), "messages"));
        let scroll = scroll_state(area.clone(), window, cx);
        let ends = window.use_keyed_state((self.id.clone(), "ends"), cx, |_, _| Ends {
            follows: Rc::new(Cell::new(true)),
            reach: px(0.0),
        });
        let follows = ends.update(cx, |ends, _| {
            let reach = scroll.max_offset().y;
            // more has come under it, which is not the reader leaving the end
            let grew = (ends.reach - reach).abs() > px(0.5);
            let end = reach + scroll.offset().y < px(8.0);
            ends.reach = reach;
            ends.follows.set(end || (grew && ends.follows.get()));
            ends.follows.clone()
        });
        if follows.get() {
            scroll.scroll_to_bottom();
        }
        let children = self.children;
        let messages = scroll_area(area, window, cx, |area| {
            area.child(
                // a short conversation stands at the foot
                col()
                    .flex_none()
                    .min_h_full()
                    .justify_end()
                    .pt(px(4.0))
                    .pb(px(12.0))
                    .child(col().flex_none().w_full().children(children)),
            )
        });
        let gap = match (self.typing, self.composer.is_some()) {
            (Some(typing), _) => Some(ChatTyping::new(typing).into_any_element()),
            (None, true) => Some(div().flex_none().h(px(8.0)).into_any_element()),
            (None, false) => None,
        };
        col()
            .id(self.id)
            .size_full()
            .min_h_0()
            .min_w_0()
            .children(self.header)
            .child(within(Follows(follows), messages.flex_1()))
            .children(gap)
            .children(self.composer.map(|composer| {
                div()
                    .flex_none()
                    .w_full()
                    .px(t.density("chat-inset"))
                    .pb(px(16.0))
                    .child(composer)
            }))
    }
}

/// The start of a conversation, at the top of its messages. It has a large picture of the person, or the channel's icon
/// on a tile. Then come its name, a line that describes it, and the buttons for the first steps.
#[derive(IntoElement)]
pub struct ConversationStart {
    title: SharedString,
    picture: Option<AnyElement>,
    icon: Option<Icon>,
    words: Option<AnyElement>,
    actions: Vec<AnyElement>,
}

impl ConversationStart {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            picture: None,
            icon: None,
            words: None,
            actions: Vec::new(),
        }
    }

    /// The person's picture, such as a [`crate::PersonAvatar`] at `Xl`.
    pub fn picture(mut self, picture: impl IntoElement) -> Self {
        self.picture = Some(picture.into_any_element());
        self
    }

    /// The channel's icon, on a tile, if there is no picture.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The description of the conversation, below its name.
    pub fn words(mut self, words: impl IntoElement) -> Self {
        self.words = Some(words.into_any_element());
        self
    }

    /// One more button for a first step: add people, set a topic.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for ConversationStart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let tile = self.icon.filter(|_| self.picture.is_none()).map(|icon| {
            row()
                .flex_none()
                .justify_center()
                .size(px(64.0))
                .rounded(t.length("radius-xl"))
                .bg(t.color_at("primary", 0.15))
                .child(icon.size(px(28.0)).ink(t.color("primary-ink")))
        });
        col()
            .w_full()
            .max_w(px(512.0))
            .items_start()
            .gap(px(12.0))
            .px(t.density("chat-inset"))
            .pt(px(24.0))
            .pb(px(16.0))
            .children(self.picture)
            .children(tile)
            .child(
                col()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .text_role(&t, TextRole::PageTitle)
                            .child(self.title),
                    )
                    .children(self.words.map(|words| {
                        div()
                            .text_role(&t, TextRole::Sm)
                            .text_color(t.color("muted-foreground"))
                            .child(words)
                    })),
            )
            .when(!self.actions.is_empty(), |el| {
                el.child(row().flex_wrap().gap(px(8.0)).children(self.actions))
            })
    }
}

/// The first message of a thread, its replies directly below, and the reply box after the last one. They are in one
/// column, which a side panel scrolls.
#[derive(IntoElement)]
pub struct ThreadView {
    parent: AnyElement,
    typing: Option<SharedString>,
    composer: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl ThreadView {
    /// `parent` is the first message of the thread. The children are the replies, with the oldest first.
    pub fn new(parent: impl IntoElement) -> Self {
        Self {
            parent: parent.into_any_element(),
            typing: None,
            composer: None,
            children: Vec::new(),
        }
    }

    /// Who writes a reply now.
    pub fn typing(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.typing = words.into();
        self
    }

    /// The reply box, such as a [`crate::MessageComposer`].
    pub fn composer(mut self, composer: impl IntoElement) -> Self {
        self.composer = Some(composer.into_any_element());
        self
    }
}

impl ParentElement for ThreadView {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for ThreadView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let under = px(if self.typing.is_some() { 4.0 } else { 12.0 });
        col()
            .flex_none()
            .w_full()
            .min_w_0()
            .pt(px(4.0))
            .pb(px(16.0))
            .child(self.parent)
            .children(self.children)
            .children(
                self.typing
                    .map(|typing| div().flex_none().pt(px(8.0)).child(ChatTyping::new(typing))),
            )
            .children(
                self.composer
                    .map(|composer| div().flex_none().px(t.density("chat-inset")).pt(under).child(composer)),
            )
    }
}

//! Channel header (sokkel-ui `ChannelHeader`): the head of a conversation in a team chat.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, ImageSource, Pixels, Role, SharedString, Window, div, prelude::*, px,
};

use crate::parts::{own_width, pressable};
use crate::widgets::button::Click;
use crate::widgets::values::Change;
use crate::{
    AvatarSize, ControlSize, Icon, PaintExt, PersonAvatar, Presence, Tabs, TextExt, TextRole, Weight, col,
    focus_outline, icons, phrase, ring, row, tokens, word,
};

/// A person by name. They show as their picture if there is one, or as their initials on their color.
#[derive(Clone)]
pub struct ChatPerson {
    pub(super) name: SharedString,
    pub(super) image: Option<ImageSource>,
}

impl ChatPerson {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            image: None,
        }
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    /// Their square face, 20 across.
    pub(super) fn face(self) -> PersonAvatar {
        PersonAvatar::new(self.name)
            .image(self.image)
            .size(AvatarSize::Xs)
            .square()
    }
}

/// The head of a channel. It shows `#` and the channel's name, with the muted topic after it. Then it shows the members
/// as a stack of avatars with their number, and the icon actions of the header.
///
/// The name keeps its width. The topic becomes shorter first, and a narrow header leaves it out. `tabs` adds a row of
/// views below.
#[derive(IntoElement)]
pub struct ChannelHeader {
    id: ElementId,
    name: SharedString,
    topic: Option<SharedString>,
    private: bool,
    person: Option<(ChatPerson, Option<Presence>)>,
    details: Option<Click>,
    members: Vec<ChatPerson>,
    count: Option<usize>,
    opens_members: Option<Click>,
    actions: Vec<AnyElement>,
    tabs: Vec<(SharedString, SharedString, Option<Icon>)>,
    tab: Option<SharedString>,
    change: Option<Change<SharedString>>,
}

impl ChannelHeader {
    /// The head of a channel, with its name without the `#`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            topic: None,
            private: false,
            person: None,
            details: None,
            members: Vec::new(),
            count: None,
            opens_members: None,
            actions: Vec::new(),
            tabs: Vec::new(),
            tab: None,
            change: None,
        }
    }

    /// The head of a conversation with one person. The person's picture and their presence replace the `#`.
    pub fn direct(id: impl Into<ElementId>, person: ChatPerson, presence: impl Into<Option<Presence>>) -> Self {
        let mut header = Self::new(id, person.name.clone());
        header.person = Some((person, presence.into()));
        header
    }

    pub fn topic(mut self, topic: impl Into<Option<SharedString>>) -> Self {
        self.topic = topic.into();
        self
    }

    /// A channel that only its members see, with a lock as its mark.
    pub fn private(mut self, private: bool) -> Self {
        self.private = private;
        self
    }

    /// Makes the name a button that opens the details of the channel or the person.
    pub fn on_details(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.details = Some(Rc::new(open));
        self
    }

    /// Some of the members, and the number of all members. The first three show.
    pub fn members(mut self, some: impl IntoIterator<Item = ChatPerson>, count: usize) -> Self {
        self.members = some.into_iter().take(3).collect();
        self.count = Some(count);
        self
    }

    pub fn on_members(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.opens_members = Some(Rc::new(open));
        self
    }

    /// One more control at the end, such as an [`crate::IconButton`] or a menu.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The views of the conversation, each with its id, its words and its icon, and the current view.
    pub fn tabs<I: Into<SharedString>, L: Into<SharedString>>(
        mut self,
        tabs: impl IntoIterator<Item = (I, L, Option<Icon>)>,
        shown: impl Into<SharedString>,
    ) -> Self {
        let tabs = tabs.into_iter();
        self.tabs = tabs.map(|(id, label, icon)| (id.into(), label.into(), icon)).collect();
        self.tab = Some(shown.into());
        self
    }

    pub fn on_tab(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The header's width a topic is shown from, and the members' faces.
const TOPIC: Pixels = px(576.0);
const FACES: Pixels = px(448.0);

impl RenderOnce for ChannelHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl ChannelHeader {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let inset = t.density("chat-inset");
        let (width, ruler) = own_width("header", window, cx);
        let width = width.unwrap_or(px(800.0));

        let mark = match self.person {
            Some((person, presence)) => PersonAvatar::new(person.name)
                .image(person.image)
                .size(AvatarSize::Sm)
                .square()
                .presence(presence)
                .into_any_element(),
            None => {
                let (icon, name) = match self.private {
                    true => (icons::LOCK, "channelHeader.private"),
                    false => (icons::HASH, "channelHeader.channel"),
                };
                div()
                    .id("mark")
                    .flex_none()
                    .role(Role::Image)
                    .aria_label(word(cx, name))
                    .child(icon.size(px(16.0)).ink(muted))
                    .into_any_element()
            }
        };
        let title = row()
            .min_w_0()
            .gap(px(6.0))
            .child(mark)
            .child(div().min_w_0().truncate().child(self.name.clone()))
            .when(self.details.is_some(), |el| {
                el.child(icons::CHEVRON_DOWN.size(px(14.0)).ink(muted))
            });
        let title = match self.details {
            Some(open) => {
                let name = phrase(cx, "channelHeader.details", &[("name", (&self.name).into())]);
                let (face, focus) = pressable("details", name, window, cx);
                let hover = t.color("hover");
                let radius = t.length("radius-md");
                face.flex()
                    .min_w_0()
                    .ml(px(-6.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(radius)
                    .hover(|el| el.bg(hover))
                    .child(title)
                    .when(focus.visible, |el| el.child(ring(focus_outline(&t), radius, px(0.0))))
                    .on_click(move |event, window, cx| open(event, window, cx))
                    .into_any_element()
            }
            None => title.into_any_element(),
        };
        let heading = row()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(self.name)
            .min_w_0()
            .text_role(&t, TextRole::DetailTitle)
            .child(title);

        let members = self.count.map(|count| {
            let name = phrase(cx, "channelHeader.members", &[("count", count.into())]);
            let (face, focus) = pressable("members", name, window, cx);
            let radius = ControlSize::Sm.radius(&t);
            let (rest, hover) = (
                t.paint("button.outline.rest.container"),
                t.paint("button.outline.hover.container"),
            );
            let ground = t.color("background");
            let faces = !self.members.is_empty() && width >= FACES;
            let people = self.members.into_iter().enumerate().map(|(at, person)| {
                div()
                    .relative()
                    .flex_none()
                    .when(at > 0, |el| el.ml(px(-4.0)))
                    .child(
                        div()
                            .absolute()
                            .inset(px(-2.0))
                            .rounded(t.length("radius-md") + px(2.0))
                            .bg(ground),
                    )
                    .child(person.face())
            });
            let open = self.opens_members;
            face.flex()
                .items_center()
                .gap(px(6.0))
                .h(t.target(ControlSize::Sm.height(&t)))
                .mr(px(4.0))
                .px(px(6.0))
                .rounded(radius)
                .border_1()
                .paint(rest)
                .hover(|el| el.paint(hover))
                .map(|el| match faces {
                    true => el.child(row().children(people)),
                    false => el.child(icons::USERS.size(px(14.0))),
                })
                .child(
                    div()
                        .text_role(&t, TextRole::Xs)
                        .weight(&t, Weight::Medium)
                        .tabular()
                        .child(count.to_string()),
                )
                .when(focus.visible, |el| el.child(ring(focus_outline(&t), radius, px(1.0))))
                .on_click(move |event, window, cx| {
                    if let Some(open) = &open {
                        open(event, window, cx);
                    }
                })
        });

        let bar = row()
            .h(t.length("spacing-shell-top"))
            .min_w_0()
            .gap(px(12.0))
            .px(inset)
            .child(heading)
            .children(self.topic.filter(|_| width >= TOPIC).map(|topic| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Sm)
                    .text_color(muted)
                    .child(topic)
            }))
            .child(
                row()
                    .flex_none()
                    .ml_auto()
                    .gap(px(4.0))
                    .children(members)
                    .children(self.actions),
            );
        let tabs = self.tab.filter(|_| !self.tabs.is_empty()).map(|shown| {
            let named = self.tabs.iter().map(|(id, label, _)| (id.clone(), label.clone()));
            let mut tabs = Tabs::new("views", word(cx, "channelHeader.tabs"), named, shown).under_header(inset);
            for (id, _, icon) in &self.tabs {
                if let Some(icon) = icon {
                    tabs = tabs.icon(id.clone(), *icon);
                }
            }
            if let Some(change) = self.change {
                tabs = tabs.on_change(move |id, window, cx| change(id, window, cx));
            }
            tabs
        });
        col()
            .id(self.id)
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .border_b_1()
            .border_color(t.color("border"))
            .bg(t.color("background"))
            .child(ruler)
            .child(bar)
            .children(tabs)
    }
}

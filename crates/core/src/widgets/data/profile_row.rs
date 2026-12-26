//! Profile row (sokkel-ui `ProfileRow`): the person that a page is about, in one line.

use gpui::{AnyElement, App, ClickEvent, ElementId, ImageSource, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::button::Click;
use crate::{
    AvatarSize, KindColor, PersonAvatar, Presence, TextExt, TextRole, Weight, col, focus_outline, pressable, ring, row,
    tokens,
};

/// The person's picture, their name above a short fact, an action beside them, and more actions at the end of the row.
/// Content that does not fit on the line goes below it.
#[derive(IntoElement)]
pub struct ProfileRow {
    id: ElementId,
    name: SharedString,
    detail: Option<SharedString>,
    image: Option<ImageSource>,
    color: Option<KindColor>,
    presence: Option<Presence>,
    large: bool,
    open: Option<Click>,
    action: Option<AnyElement>,
    actions: Option<AnyElement>,
}

impl ProfileRow {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: None,
            image: None,
            color: None,
            presence: None,
            large: false,
            open: None,
            action: None,
            actions: None,
        }
    }

    /// The short fact below the name.
    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    /// Whether the person is present, as a dot at the corner of the picture.
    pub fn presence(mut self, presence: impl Into<Option<Presence>>) -> Self {
        self.presence = presence.into();
        self
    }

    /// For the head of the page about the person: a large picture, and the name as the title of the page.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Opens the person's own page, on a press on the picture or the name.
    pub fn on_open(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(std::rc::Rc::new(open));
        self
    }

    /// An action beside the name: Follow, Message.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Actions at the end of the row.
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }
}

impl RenderOnce for ProfileRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let gap = px(if self.large { 16.0 } else { 12.0 });
        let size = if self.large { AvatarSize::Xl } else { AvatarSize::Lg };
        let group = SharedString::from(format!("profile/{}", self.id));
        let opens = self.open.is_some();
        let mut picture = PersonAvatar::new(self.name.clone())
            .image(self.image)
            .presence(self.presence)
            .size(size);
        if let Some(color) = self.color {
            picture = picture.color(color);
        }
        let name = div()
            .id("name")
            .truncate()
            .map(|el| match self.large {
                true => el.role(Role::Heading).aria_level(1).text_role(&t, TextRole::PageTitle),
                false => el.text_role(&t, TextRole::Sm).weight(&t, Weight::Medium),
            })
            .when(opens, |el| el.group_hover(group.clone(), |el| el.underline()))
            .child(self.name.clone());
        let words = col().min_w_0().child(name).children(self.detail.map(|detail| {
            let role = if self.large { TextRole::Help } else { TextRole::Xs };
            div()
                .truncate()
                .text_role(&t, role)
                .text_color(t.color("muted-foreground"))
                .child(detail)
        }));
        let who = row().min_w_0().gap(gap).child(picture).child(words);
        let who = match self.open {
            Some(open) => {
                let (face, focus) = pressable((self.id.clone(), "open"), self.name, window, cx);
                face.group(group)
                    .min_w_0()
                    .child(who)
                    .when(focus.visible, |el| {
                        el.child(ring(focus_outline(&t), t.radius("mini"), px(0.0)))
                    })
                    .on_click(move |event, window, cx| open(event, window, cx))
                    .into_any_element()
            }
            None => who.into_any_element(),
        };
        row()
            .id(self.id)
            .w_full()
            .min_w_0()
            .flex_wrap()
            .justify_between()
            .gap_x(px(16.0))
            .gap_y(px(12.0))
            .child(
                row()
                    .min_w_0()
                    .flex_wrap()
                    .gap(gap)
                    .child(who)
                    .children(self.action.map(|action| row().flex_none().ml(px(4.0)).child(action))),
            )
            .children(
                self.actions
                    .map(|actions| row().flex_wrap().gap(px(8.0)).child(actions)),
            )
    }
}

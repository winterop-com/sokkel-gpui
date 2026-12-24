//! The channel a video comes from: its picture and name, how many follow it, and Follow.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, ImageSource, Pixels, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::parts::{own_width, pressable};
use sokkel_gpui::{
    AvatarSize, Button, ButtonVariant, ControlSize, KindColor, PersonAvatar, TextExt, TextRole, Weight, col,
    focus_outline, icons, phrase, ring, row, tokens, word,
};

use crate::media_actions::MediaActions;

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Follow = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// The width from which what the viewer does stands beside the channel.
const BESIDE_FROM: Pixels = px(672.0);

/// The viewer's own actions stand at the line's end where
/// there is room and on a line of their own under it where there is not.
#[derive(IntoElement)]
pub struct ChannelRow {
    id: ElementId,
    name: SharedString,
    image: Option<ImageSource>,
    color: Option<KindColor>,
    followers: Option<f64>,
    detail: Option<SharedString>,
    following: bool,
    large: bool,
    actions: Option<MediaActions>,
    open: Option<Press>,
    follow: Option<Follow>,
}

impl ChannelRow {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            image: None,
            color: None,
            followers: None,
            detail: None,
            following: false,
            large: false,
            actions: None,
            open: None,
            follow: None,
        }
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    /// The color behind its initials; one after its name without.
    pub fn color(mut self, color: impl Into<Option<KindColor>>) -> Self {
        self.color = color.into();
        self
    }

    /// How many follow it, written short under the name.
    pub fn followers(mut self, count: impl Into<Option<f64>>) -> Self {
        self.followers = count.into();
        self
    }

    /// The line under the name in the count's place.
    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn following(mut self, following: bool) -> Self {
        self.following = following;
        self
    }

    /// As the head of the channel's own page: a large picture, the name as the page's title.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// What the viewer does with what plays.
    pub fn actions(mut self, actions: MediaActions) -> Self {
        self.actions = Some(actions);
        self
    }

    /// Its picture and its name open its page.
    pub fn on_open(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Draws Follow, which hears whether the viewer follows it now.
    pub fn on_follow(mut self, follow: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.follow = Some(Rc::new(follow));
        self
    }
}

impl RenderOnce for ChannelRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let beside = width.map_or(!t.phone, |width| width >= BESIDE_FROM);
        let gap = px(if self.large { 16.0 } else { 12.0 });
        let detail = self.detail.or_else(|| {
            self.followers
                .map(|count| phrase(cx, "channelRow.followers", &[("count", count.into())]))
        });
        let side = if self.large { AvatarSize::Xl } else { AvatarSize::Lg };
        let avatar = PersonAvatar::new(self.name.clone()).image(self.image).size(side);
        let avatar = match self.color {
            Some(color) => avatar.color(color),
            None => avatar,
        };
        let group = SharedString::from(format!("channel/{:?}", self.id));
        let opens = self.open.is_some();
        let name = div()
            .truncate()
            .map(|name| match self.large {
                true => name.text_role(&t, TextRole::PageTitle),
                false => name.text_role(&t, TextRole::Sm).weight(&t, Weight::Medium),
            })
            .when(opens, |name| name.group_hover(group.clone(), |name| name.underline()))
            .child(self.name.clone());
        let words = col().min_w_0().child(name).children(detail.map(|detail| {
            div()
                .truncate()
                .text_role(&t, if self.large { TextRole::Help } else { TextRole::Xs })
                .text_color(t.color("muted-foreground"))
                .child(detail)
        }));
        let who = row().min_w_0().gap(gap).child(avatar).child(words);
        let who = match self.open {
            None => who.into_any_element(),
            Some(open) => {
                let (face, own) = pressable((self.id.clone(), "open"), self.name.clone(), window, cx);
                face.group(group)
                    .min_w_0()
                    .child(who)
                    .when(own.visible, |face| {
                        face.child(ring(focus_outline(&t), t.radius("mini"), px(0.0)))
                    })
                    .on_click(move |event, window, cx| open(event, window, cx))
                    .into_any_element()
            }
        };
        let following = self.following;
        let button = self.follow.map(|follow| {
            let said = if following {
                "channelRow.following"
            } else {
                "channelRow.follow"
            };
            let button = Button::new((self.id.clone(), "follow"), word(cx, said))
                .variant(match following {
                    true => ButtonVariant::Secondary,
                    false => ButtonVariant::Default,
                })
                .size(if self.large { ControlSize::Md } else { ControlSize::Sm })
                .icon(following.then_some(icons::CHECK))
                .pressed(following)
                .on_click(move |_, window, cx| follow(&!following, window, cx));
            div().flex_none().ml(px(4.0)).child(button)
        });
        // Follow goes under the name rather than cut it short
        let channel = row()
            .min_w_0()
            .flex_wrap()
            .gap_x(gap)
            .gap_y(px(12.0))
            .child(who)
            .children(button);
        let actions = self.actions.map(|actions| match beside {
            true => div().flex().flex_1().min_w_0().child(actions.at_end()),
            false => div().flex().w_full().child(actions),
        });
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .map(|line| match beside {
                true => line.flex_row().items_center().gap(px(24.0)),
                false => line.flex_col().gap(px(12.0)),
            })
            .child(ruler)
            .child(channel)
            .children(actions)
    }
}

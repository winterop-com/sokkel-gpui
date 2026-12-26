//! Call tile (sokkel-design `parts/call-tile`): one person on a call.

use gpui::{
    AnyElement, App, ImageSource, ObjectFit, Role, SharedString, Window, container_query, div, img, prelude::*, px,
};

use crate::{Icon, KindColor, PaintExt, PersonAvatar, TextExt, TextRole, icons, row, tokens, word};

/// A tile as wide as its container, at 16:9. The person's video is an image that the app passes again for each frame.
#[derive(IntoElement)]
pub struct CallTile {
    name: SharedString,
    image: Option<ImageSource>,
    color: Option<KindColor>,
    muted: bool,
    hand_raised: bool,
    speaking: bool,
    video: Option<ImageSource>,
}

impl CallTile {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            image: None,
            color: None,
            muted: false,
            hand_raised: false,
            speaking: false,
            video: None,
        }
    }

    /// The person's picture, which shows while there is no video. Without it, their initials show.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// The person's color. The background of the tile is a light tint of it.
    pub fn color(mut self, color: impl Into<Option<KindColor>>) -> Self {
        self.color = color.into();
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub fn hand_raised(mut self, raised: bool) -> Self {
        self.hand_raised = raised;
        self
    }

    pub fn speaking(mut self, speaking: bool) -> Self {
        self.speaking = speaking;
        self
    }

    /// The current frame of the person's video. It fills the tile in place of the picture.
    pub fn video(mut self, frame: impl Into<ImageSource>) -> Self {
        self.video = Some(frame.into());
        self
    }
}

impl RenderOnce for CallTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let radius = t.radius("surface");
        let ground = match self.color {
            Some(color) => format!("call-tile.{}.rest.container", color.key()),
            None => "call-tile.plain.rest.container".into(),
        };
        let speaking = t.paint("call-tile.base.speaking.speaking").ring;
        let inside: AnyElement = match self.video {
            Some(frame) => img(frame)
                .absolute()
                .inset_0()
                .size_full()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => {
                let (name, image, color) = (self.name.clone(), self.image, self.color);
                let (least, most) = (t.role(TextRole::Page).size, t.role(TextRole::Display).size);
                container_query(move |tile, _, _| {
                    let width = tile.width.as_f32();
                    let side = px((width * 0.16).clamp(64.0, 160.0));
                    let letters = px((width * 0.05).clamp(least, most));
                    let mut picture = PersonAvatar::new(name).image(image).fit(side, letters);
                    if let Some(color) = color {
                        picture = picture.color(color);
                    }
                    row().size_full().justify_center().child(picture)
                })
                .into_any_element()
            }
        };
        let mark = |icon: Icon, id: &'static str, cx: &App| {
            div()
                .id(id)
                .flex_none()
                .role(Role::Image)
                .aria_label(word(cx, &format!("callTile.{id}")))
                .child(icon.size(px(14.0)))
        };
        let muted = self.muted.then(|| mark(icons::MIC_OFF, "muted", cx));
        let raised = self.hand_raised.then(|| mark(icons::HAND, "handRaised", cx));
        div()
            .relative()
            .w_full()
            .min_w_0()
            .aspect_ratio(16.0 / 9.0)
            .rounded(radius)
            .paint(t.paint(&ground))
            .child(div().absolute().inset_0().child(inside))
            .children(speaking.filter(|_| self.speaking).map(|(color, width)| {
                div()
                    .id("speaking")
                    .role(Role::Image)
                    .aria_label(word(cx, "callTile.speaking"))
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .border(width)
                    .border_color(color)
            }))
            .child(
                div()
                    .absolute()
                    .left(px(8.0))
                    .right(px(8.0))
                    .bottom(px(8.0))
                    .flex()
                    .child(
                        row()
                            .min_w_0()
                            .gap(px(4.0))
                            .px(px(6.0))
                            .rounded(t.radius("control"))
                            .text_role(&t, TextRole::Help)
                            .paint(t.paint("call-tile.base.rest.name"))
                            .children(muted)
                            .children(raised)
                            .child(div().min_w_0().truncate().child(self.name)),
                    ),
            )
    }
}

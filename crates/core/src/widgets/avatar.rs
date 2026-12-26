//! A person as a badge with their picture, or with their initials on a light tint of their color, after sokkel-ui's
//! `PersonAvatar`. A letter, a comment, a card and a call show a person with it.

use gpui::{App, Hsla, ImageSource, ObjectFit, Pixels, Role, SharedString, Window, div, img, prelude::*, px};

use crate::{KindColor, TextExt, TextRole, Weight, kind_of, tokens, word};

/// Whether a person is present: here, away, or not signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Active,
    Away,
    Offline,
}

/// A small dot that shows whether a person is present. It is filled while the person is active, and a hollow ring
/// otherwise.
#[derive(IntoElement)]
pub struct PresenceDot {
    presence: Presence,
    side: f32,
    edge: f32,
    ground: Option<Hsla>,
}

impl PresenceDot {
    pub fn new(presence: Presence) -> Self {
        Self {
            presence,
            side: 8.0,
            edge: 2.0,
            ground: None,
        }
    }

    /// The background behind the dot. It makes a ring around the dot, so that the dot looks cut out. The default is the
    /// page's background.
    pub fn ground(mut self, ground: Hsla) -> Self {
        self.ground = Some(ground);
        self
    }

    fn drawn(mut self, side: f32, edge: f32) -> Self {
        self.side = side;
        self.edge = edge;
        self
    }
}

impl RenderOnce for PresenceDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ground = self.ground.unwrap_or(t.color("background"));
        let (name, color) = match self.presence {
            Presence::Active => ("active", "good"),
            Presence::Away => ("away", "muted-foreground"),
            Presence::Offline => ("offline", "faint"),
        };
        let color = t.color(color);
        let (side, edge, cut) = (t.px(self.side), t.px(self.edge), t.px(2.0));
        div()
            .id("presence")
            .role(Role::Image)
            .aria_label(word(cx, &format!("personAvatar.presence.{name}")))
            .relative()
            .flex_none()
            .size(side)
            .rounded_full()
            .border(edge)
            .border_color(color)
            .bg(if self.presence == Presence::Active {
                color
            } else {
                ground
            })
            .child(
                div()
                    .absolute()
                    .inset(-(cut + edge))
                    .rounded_full()
                    .border(cut)
                    .border_color(ground),
            )
    }
}

/// The size: 16, 20, 24, 32, 36, 64 or 96 across.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarSize {
    Xxs,
    Xs,
    #[default]
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
}

struct Fit {
    side: f32,
    role: TextRole,
    letters: usize,
    /// The presence dot: its size, how far it stands out, its edge.
    dot: (f32, f32, f32),
}

impl AvatarSize {
    fn fit(self) -> Fit {
        let fit = |side, role, letters, dot| Fit {
            side,
            role,
            letters,
            dot,
        };
        match self {
            Self::Xxs => fit(16.0, TextRole::TwoXs, 1, (6.0, 3.0, 1.0)),
            Self::Xs => fit(20.0, TextRole::TwoXs, 1, (8.0, 2.0, 2.0)),
            Self::Sm => fit(24.0, TextRole::Xs, 2, (8.0, 2.0, 2.0)),
            Self::Md => fit(32.0, TextRole::Sm, 2, (10.0, 2.0, 2.0)),
            Self::Lg => fit(36.0, TextRole::Sm, 2, (10.0, 2.0, 2.0)),
            Self::Xl => fit(64.0, TextRole::Page, 2, (14.0, 4.0, 3.0)),
            Self::Xxl => fit(96.0, TextRole::DetailTitle, 2, (16.0, 4.0, 3.0)),
        }
    }

    pub fn side(self) -> Pixels {
        px(self.fit().side)
    }
}

/// The first letters of the first `count` words of a name, or of the part of an address before its `@`.
pub fn initials(name: &str, count: usize) -> String {
    name.split('@')
        .next()
        .unwrap_or_default()
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-'))
        .filter_map(|part| part.chars().next())
        // a remark after a name, as in "Ada (me)", is no part of it
        .filter(|letter| !letter.is_ascii_punctuation())
        .take(count)
        .collect::<String>()
        .to_uppercase()
}

#[derive(IntoElement)]
pub struct PersonAvatar {
    name: SharedString,
    label: Option<SharedString>,
    initials: Option<SharedString>,
    color: Option<KindColor>,
    image: Option<ImageSource>,
    size: AvatarSize,
    fit: Option<(Pixels, Pixels)>,
    square: bool,
    presence: Option<Presence>,
    ground: Option<Hsla>,
}

impl PersonAvatar {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            label: None,
            initials: None,
            color: None,
            image: None,
            size: AvatarSize::default(),
            fit: None,
            square: false,
            presence: None,
            ground: None,
        }
    }

    /// The name for a screen reader, if it is not the person's name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// One or two letters that replace the first letters of the name.
    pub fn initials(mut self, letters: impl Into<SharedString>) -> Self {
        self.initials = Some(letters.into());
        self
    }

    /// The color of the avatar. Without it, the color comes from the name.
    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    /// The person's picture. It replaces the initials after it loads.
    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    pub fn size(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// Any size across, with letters of any size, for a picture that grows with its place.
    pub fn fit(mut self, side: Pixels, letters: Pixels) -> Self {
        self.size = AvatarSize::Xxl;
        self.fit = Some((side, letters));
        self
    }

    /// A rounded square, as for the authors in a message list.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Adds a dot at the corner that shows whether the person is present.
    pub fn presence(mut self, presence: impl Into<Option<Presence>>) -> Self {
        self.presence = presence.into();
        self
    }

    /// The background behind the avatar, which makes the ring around the presence dot. The default is the page's
    /// background.
    pub fn ground(mut self, ground: Hsla) -> Self {
        self.ground = Some(ground);
        self
    }
}

impl RenderOnce for PersonAvatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let fit = self.size.fit();
        let side = self.fit.map_or(t.px(fit.side), |(side, _)| side);
        let radius = match (self.square, self.size) {
            (false, _) => side / 2.0,
            (true, AvatarSize::Xl | AvatarSize::Xxl) => t.length("radius-xl"),
            (true, _) => t.length("radius-md"),
        };
        let kind = self.color.unwrap_or_else(|| kind_of(&self.name));
        let letters = match self.initials {
            Some(given) => given.chars().take(fit.letters).collect(),
            None => initials(&self.name, fit.letters),
        };
        div()
            .id("avatar")
            .role(Role::Image)
            .aria_label(self.label.unwrap_or(self.name))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(radius)
            .bg(t.color_at(&format!("kind-{}", kind.key()), 0.15))
            .text_role(&t, fit.role)
            .when_some(self.fit, |face, (_, letters)| {
                face.text_size(letters).line_height(letters)
            })
            .weight(&t, Weight::Medium)
            .text_color(kind.ink(&t))
            .child(letters)
            .children(self.image.map(|image| {
                img(image)
                    .absolute()
                    .inset_0()
                    .size(side)
                    .rounded(radius)
                    .object_fit(ObjectFit::Cover)
            }))
            .children(self.presence.map(|presence| {
                let (dot, out, edge) = fit.dot;
                let mut mark = PresenceDot::new(presence).drawn(dot, edge);
                mark.ground = self.ground;
                div().absolute().right(t.px(-out)).bottom(t.px(-out)).child(mark)
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_are_the_first_letters_of_a_name() {
        assert_eq!(initials("Ada Berg", 2), "AB");
        assert_eq!(initials("grace.lind@tidevann.example", 2), "GL");
        assert_eq!(initials("linus", 2), "L");
        assert_eq!(initials("margaret holm", 1), "M");
        assert_eq!(initials("Ada (me)", 2), "A");
        assert_eq!(initials("", 2), "");
    }
}

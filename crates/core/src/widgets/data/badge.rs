//! Badge (sokkel-design `parts/badge`): a short value as a chip. Its variant shows its importance, or it has one of the
//! kind colors.

use std::rc::Rc;

use gpui::{App, ElementId, Hsla, Role, SharedString, Window, prelude::*, px};

use super::press;
use crate::{Icon, PaintExt, TextExt, TextRole, dot, focus, focus_outline, open_link, ring, row, tokens};

/// The colors for a label, a calendar or a person. Each one comes from the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KindColor {
    Blue,
    Violet,
    Green,
    Pink,
    Teal,
    Jade,
}

impl KindColor {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Violet,
        Self::Green,
        Self::Pink,
        Self::Teal,
        Self::Jade,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Violet => "violet",
            Self::Green => "green",
            Self::Pink => "pink",
            Self::Teal => "teal",
            Self::Jade => "jade",
        }
    }

    /// The color as a solid fill: a dot, a swatch or the edge of an event.
    pub fn fill(self, t: &crate::Tokens) -> gpui::Hsla {
        t.color(&format!("kind-{}", self.key()))
    }

    /// The color for words on a neutral background.
    pub fn ink(self, t: &crate::Tokens) -> gpui::Hsla {
        t.color(&format!("kind-{}-ink", self.key()))
    }
}

/// A color that comes from a name. The same person or label always gets the same color.
pub fn kind_of(name: &str) -> KindColor {
    let mut units = [0; 2];
    let hash = name.chars().fold(0u32, |hash, c| {
        hash.wrapping_mul(31).wrapping_add(c.encode_utf16(&mut units)[0] as u32)
    });
    KindColor::ALL[hash as usize % KindColor::ALL.len()]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeVariant {
    #[default]
    Default,
    Secondary,
    Destructive,
    Outline,
    Ghost,
    Link,
}

impl BadgeVariant {
    fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Secondary => "secondary",
            Self::Destructive => "destructive",
            Self::Outline => "outline",
            Self::Ghost => "ghost",
            Self::Link => "link",
        }
    }
}

#[derive(IntoElement)]
pub struct Badge {
    id: ElementId,
    label: SharedString,
    variant: BadgeVariant,
    kind: Option<KindColor>,
    icon: Option<Icon>,
    icon_end: Option<Icon>,
    dot: Option<Hsla>,
    href: Option<SharedString>,
    mono: bool,
}

impl Badge {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: BadgeVariant::default(),
            kind: None,
            icon: None,
            icon_end: None,
            dot: None,
            href: None,
            mono: false,
        }
    }

    /// Shows the text in the code face, for a key such as the key of a format.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn variant(mut self, variant: BadgeVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The color of a category, in place of the color of the variant. [`kind_of`] gives one from a name.
    pub fn kind(mut self, kind: KindColor) -> Self {
        self.kind = Some(kind);
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn icon_end(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon_end = icon.into();
        self
    }

    /// A small dot before the words, such as the label's own color.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    /// Makes the badge a link that Tab reaches.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let look = match self.kind {
            Some(kind) => format!("kind-{}", kind.key()),
            None => self.variant.key().to_owned(),
        };
        let paint = |state: &str| t.try_paint(&format!("badge.{look}.{state}.container"));
        let rest = paint("rest").unwrap_or_default();
        let link = self.href.is_some();
        let hover = paint("hover").or(link.then(|| crate::Paint {
            ground: rest.ground.map(|ground| ground.opacity(0.8)),
            ..rest
        }));
        let underlined = self.variant == BadgeVariant::Link && self.kind.is_none();
        let badge = row()
            .relative()
            .flex_none()
            .h(t.px(20.0))
            .px(t.px(5.0))
            .gap(t.px(4.0))
            .border_1()
            .border_color(gpui::transparent_black())
            .corner(&t, "chip")
            .map(|badge| match self.mono {
                true => badge.code_role(&t, TextRole::Badge),
                false => badge.text_role(&t, TextRole::Badge),
            })
            .whitespace_nowrap()
            .paint(rest)
            .when_some(hover, |b, hover| {
                b.hover(|b| if underlined { b.underline() } else { b.paint(hover) })
            })
            .children(self.dot.map(|color| dot(t.px(6.0), color)))
            .children(self.icon.map(|icon| icon.size(t.px(12.0))))
            .child(self.label.clone())
            .children(self.icon_end.map(|icon| icon.size(t.px(12.0))));
        let Some(href) = self.href else {
            return badge.into_any_element();
        };
        let focus = focus(self.id.clone(), window, cx);
        let outline = paint("focus")
            .and_then(|p| p.outline)
            .unwrap_or_else(|| focus_outline(&t));
        let follow =
            Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| open_link(&href, window, cx));
        press(badge, self.id, Role::Link, self.label, &focus, follow)
            .when(focus.visible, |b| b.child(ring(outline, t.radius("chip"), px(1.0))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_always_wears_the_same_color() {
        assert_eq!(kind_of(""), KindColor::Blue);
        // 'a' is 97, 97 % 6 = 1
        assert_eq!(kind_of("a"), KindColor::Violet);
        assert_eq!(kind_of("harbor"), kind_of("harbor"));
    }
}

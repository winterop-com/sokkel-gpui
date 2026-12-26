//! Line badge (sokkel-design `parts/line-badge`): the code of a transit line in the line's color.

use gpui::{App, ElementId, Hsla, Pixels, Role, SharedString, Window, div, prelude::*};

use super::Hue;
use crate::{ControlSize, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, probe, row, tokens};

#[derive(Clone, IntoElement)]
pub struct LineBadge {
    id: ElementId,
    code: SharedString,
    hue: Option<Hue>,
    color: Option<(Hsla, Option<Hsla>)>,
    name: Option<SharedString>,
    size: ControlSize,
}

impl LineBadge {
    pub fn new(id: impl Into<ElementId>, code: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            code: code.into(),
            hue: None,
            color: None,
            name: None,
            size: ControlSize::default(),
        }
    }

    pub fn hue(mut self, hue: impl Into<Hue>) -> Self {
        self.hue = Some(hue.into());
        self
    }

    /// The line's own color, and the color of the code on it. They are the same in both schemes. Without `ink`, the
    /// code has the default color for text on a fill.
    pub fn color(mut self, color: Hsla, ink: impl Into<Option<Hsla>>) -> Self {
        self.color = Some((color, ink.into()));
        self
    }

    /// The name of the line. A screen reader reads it after the code, and it shows on hover.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// `Lg` is readable across a hall.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl LineBadge {
    /// The code and what the line is called.
    pub(super) fn said(&self) -> SharedString {
        match &self.name {
            Some(name) => format!("{}, {name}", self.code).into(),
            None => self.code.clone(),
        }
    }
}

/// A badge's height, its least width, the room at each side and its text.
fn set(size: ControlSize) -> (f32, f32, f32, TextRole) {
    match size {
        ControlSize::Xs | ControlSize::Sm => (16.0, 28.0, 4.0, TextRole::TwoXs),
        ControlSize::Md => (20.0, 36.0, 6.0, TextRole::Badge),
        ControlSize::Lg => (32.0, 56.0, 8.0, TextRole::Base),
    }
}

/// How wide a badge is drawn at `size`, for a board that lines its badges up.
pub(super) fn badge_width(badge: &LineBadge, size: ControlSize, t: &Tokens, window: &Window) -> Pixels {
    let (_, least, pad, role) = set(size);
    let mut spec = t.role(role);
    spec.weight = t.weight(Weight::Semibold);
    (spec.width(&badge.code, t, window) + t.px(pad * 2.0))
        .ceil()
        .max(t.px(least))
}

impl RenderOnce for LineBadge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (height, least, pad, role) = set(self.size);
        let look = self.hue.map_or("none".to_owned(), |hue| format!("hue-{}", hue.key()));
        let said = self.said();
        let badge = row()
            .id(self.id.clone())
            .role(Role::Label)
            .aria_label(said.clone())
            .relative()
            .flex_none()
            .justify_center()
            .h(t.px(height))
            .min_w(t.px(least))
            .px(t.px(pad))
            .corner(&t, "mini")
            .text_role(&t, role)
            .weight(&t, Weight::Semibold)
            .tabular()
            .whitespace_nowrap()
            .paint(t.paint(&format!("line-badge.{look}.rest.container")))
            .when_some(self.color, |badge, (color, ink)| {
                badge.bg(color).text_color(ink.unwrap_or_else(|| t.color("on-fill")))
            })
            .child(div().child(self.code))
            .child(probe(said));
        match self.name {
            Some(name) => Tooltip::new(name)
                .on(self.id, false, badge, window, cx)
                .into_any_element(),
            None => badge.into_any_element(),
        }
    }
}

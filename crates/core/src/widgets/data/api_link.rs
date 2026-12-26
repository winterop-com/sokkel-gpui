//! API link (sokkel-design `parts/api-link`): the request behind a screen, with its method and path.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::{Lettering, whole};
use super::press;
use crate::{
    CopyButton, Outline, PaintExt, TextExt, TextRole, Weight, focus, icons, open_link, ring, row, tokens, word,
};

#[derive(IntoElement)]
pub struct ApiLink {
    id: ElementId,
    method: SharedString,
    path: SharedString,
    href: Option<SharedString>,
    copy: Option<SharedString>,
    open: bool,
}

impl ApiLink {
    /// A request to `path`. It is a GET, unless [`Self::method`] sets another method.
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            method: "GET".into(),
            path: path.into(),
            href: None,
            copy: None,
            open: false,
        }
    }

    pub fn method(mut self, method: &str) -> Self {
        self.method = method.to_uppercase().into();
        self
    }

    /// Makes the path a link: the API's reference, or the raw response.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }

    /// The text that the copy button copies in place of the method and the path, such as a curl line.
    pub fn copy_value(mut self, value: impl Into<SharedString>) -> Self {
        self.copy = Some(value.into());
        self
    }

    /// Makes the full chip one link, in place of the copy button.
    pub fn open(mut self) -> Self {
        self.open = true;
        self
    }
}

impl RenderOnce for ApiLink {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |look: &str| t.paint(&format!("api-link.{look}"));
        let state = match self.method.as_ref() {
            "DELETE" => "delete",
            "POST" | "PUT" | "PATCH" => "write",
            _ => "rest",
        };
        let verb = div()
            .flex_none()
            .code_role(&t, TextRole::Xs)
            .font_family(t.mono(t.weight(Weight::Medium)))
            .paint(paint(&format!("base.{state}.method")))
            .child(self.method.clone());
        let words = div()
            .id((self.id.clone(), "words"))
            .min_w_0()
            .truncate()
            .code_role(&t, TextRole::Xs)
            .child(self.path.clone());
        let words = whole(
            (self.id.clone(), "path"),
            &self.path,
            Lettering::code(TextRole::Xs, &t),
            1,
            words,
            window,
            cx,
        );
        let words = div().min_w_0().child(words);
        let arrow = icons::ARROW_UP_RIGHT.size(px(12.0));
        let radius = t.radius("chip");
        let chip = row()
            .max_w_full()
            .min_w_0()
            .h(px(24.0))
            .pl(px(8.0))
            .gap(px(6.0))
            .border_1()
            .rounded(radius);
        let own = focus((self.id.clone(), "link"), window, cx);
        let outline = |look: &str| {
            let (color, width) = paint(look).ring.filter(|_| own.visible)?;
            Some(Outline {
                color,
                width,
                offset: px(0.0),
            })
        };
        let opens = |href: SharedString| {
            Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| open_link(&href, window, cx))
        };
        if self.open {
            let href = self.href.unwrap_or_else(|| self.path.clone());
            let name = format!("{} {}, {}", self.method, self.path, word(cx, "apiLink.opens"));
            let hover = paint("open.hover.container");
            let chip = chip
                .relative()
                .pr(px(8.0))
                .paint(paint("open.rest.container"))
                .hover(|el| el.paint(hover))
                .child(verb)
                .child(words)
                .child(arrow.ink(paint("base.rest.arrow").ink.unwrap_or_default()));
            return press(chip, self.id, Role::Link, name, &own, opens(href))
                .when_some(outline("open.focus.container"), |el, outline| {
                    el.child(ring(outline, radius, px(1.0)))
                });
        }
        let copied = self
            .copy
            .unwrap_or_else(|| format!("{} {}", self.method, self.path).into());
        let path = match self.href {
            None => words.into_any_element(),
            Some(href) => {
                let name = format!("{}, {}", self.path, word(cx, "apiLink.opens"));
                let link = row()
                    .relative()
                    .min_w_0()
                    .gap(px(2.0))
                    .hover(|el| el.underline())
                    .child(words)
                    .child(arrow);
                press(link, (self.id.clone(), "link"), Role::Link, name, &own, opens(href))
                    .when_some(outline("base.focus.path"), |el, outline| {
                        el.child(ring(outline, t.length("radius-mini"), px(0.0)))
                    })
                    .into_any_element()
            }
        };
        chip.id(self.id.clone())
            .paint(paint("chip.rest.container"))
            .child(verb)
            .child(path)
            .child(div().flex_none().child(
                CopyButton::new((self.id, "copy"), copied).words(word(cx, "apiLink.copy"), word(cx, "apiLink.copied")),
            ))
    }
}

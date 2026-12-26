//! Phone number (sokkel-design `parts/phone-number`): a number as a value, with a link that calls it.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px, relative};

use crate::{PaintExt, TextExt, focus, icons, open_link, phrase, probe, row, text::rule, tokens, widgets::field::halo};

/// The `tel:` address of a number in the form that people read. It keeps the plus at the start, the digits and the
/// marks of the dialer (`*`, `#`, `,` and `;`).
pub fn tel_href(number: &str) -> String {
    let number = number.trim();
    let plus = if number.starts_with('+') { "+" } else { "" };
    let kept: String = number
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '*' | '#' | ',' | ';'))
        .collect();
    format!("tel:{plus}{kept}")
}

#[derive(IntoElement)]
pub struct PhoneNumber {
    id: ElementId,
    value: SharedString,
    href: Option<SharedString>,
    plain: bool,
}

impl PhoneNumber {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            href: None,
            plain: false,
        }
    }

    /// The address that a press opens, in place of the number's own `tel:` address.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }

    /// Shows no link, for a number that the user cannot call from here.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }
}

impl RenderOnce for PhoneNumber {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let glyph = t.paint("phone-number.base.rest.glyph").ink;
        let icon = icons::PHONE.size(px(14.0));
        let face = row().flex_none().gap(px(6.0)).whitespace_nowrap().child(match glyph {
            Some(ink) => icon.ink(ink),
            None => icon,
        });
        let number = div().tabular().child(self.value.clone());
        if self.plain {
            return face.child(number).into_any_element();
        }
        let href = self.href.unwrap_or_else(|| tel_href(&self.value).into());
        let own = focus(self.id.clone(), window, cx);
        let (rest, hover) = (
            t.paint("phone-number.base.rest.link"),
            t.paint("phone-number.base.hover.link"),
        );
        let ring = t.paint("phone-number.base.focus.link").ring;
        let name = phrase(cx, "phoneNumber.call", &[("phone", (&self.value).into())]);
        let line = |paint: crate::Paint| paint.rule.or(paint.ink).unwrap_or(t.color("foreground"));
        let lines = || div().absolute().inset_0();
        let (under, over) = (line(rest), line(hover));
        let finger = t.length("spacing-finger");
        let press = href.clone();
        face.id(self.id)
            .role(Role::Link)
            .aria_label(name.clone())
            .group("phone-number")
            .relative()
            .rounded(t.radius("mini"))
            .cursor_pointer()
            .track_focus(&own.handle.clone().tab_stop(true))
            .paint(rest)
            .hover(|l| l.paint(hover))
            .on_click(move |_, window, cx| open_link(&press, window, cx))
            .child(
                number
                    .relative()
                    .child(lines().group_hover("phone-number", |n| n.opacity(0.0)).child(rule(
                        self.value.clone(),
                        px(2.0),
                        under,
                        true,
                    )))
                    .child(
                        lines()
                            .opacity(0.0)
                            .group_hover("phone-number", |n| n.opacity(1.0))
                            .child(rule(self.value.clone(), px(2.0), over, false)),
                    ),
            )
            .when(t.phone, |l| {
                // the line keeps its height, the finger finds it above and below
                l.child(
                    div()
                        .id("finger")
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(relative(0.5))
                        .mt(-finger / 2.0)
                        .h(finger)
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            open_link(&href, window, cx);
                        }),
                )
            })
            .when_some(ring.filter(|_| own.visible), |l, (color, width)| {
                l.child(halo(color, width, t.radius("mini")).inset(-width))
            })
            .child(probe(name))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::tel_href;

    #[test]
    fn a_number_is_called_at_its_digits() {
        assert_eq!(tel_href("+47 22 33 44 55"), "tel:+4722334455");
        assert_eq!(tel_href("(555) 010-2000 ext. 12"), "tel:555010200012");
        assert_eq!(tel_href(" 22.33.44,55#1 "), "tel:223344,55#1");
    }
}

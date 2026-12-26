//! Code readout (sokkel-design `parts/code-readout`): a short code that a person reads aloud or types in another place.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::Lettering;
use crate::widgets::frame::own_width;
use crate::{CopyButton, PaintExt, TextExt, TextRole, Weight, col, probe, row, tokens, tracked, word};

/// Between a code's characters, in em.
const SPACED: f32 = 0.1;

#[derive(IntoElement)]
pub struct CodeReadout {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    group: usize,
    expired: bool,
    copy: bool,
    large: bool,
    tile: bool,
}

impl CodeReadout {
    /// `label` tells what the code is for.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            note: None,
            group: 0,
            expired: false,
            copy: true,
            large: false,
            tile: false,
        }
    }

    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// Shows the characters in groups of this size.
    pub fn group(mut self, characters: usize) -> Self {
        self.group = characters;
        self
    }

    /// The code does not work any more.
    pub fn expired(mut self, expired: bool) -> Self {
        self.expired = expired;
        self
    }

    pub fn no_copy(mut self) -> Self {
        self.copy = false;
        self
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Puts the code on a card of its own.
    pub fn tile(mut self) -> Self {
        self.tile = true;
        self
    }
}

/// A code in groups of `size` characters, or as it is written without a size.
fn code_groups(value: &str, size: usize) -> Vec<String> {
    let characters: Vec<char> = value.chars().collect();
    match size {
        0 => vec![value.to_owned()],
        _ => characters.chunks(size).map(|group| group.iter().collect()).collect(),
    }
}

/// The groups, those longer than `fits` characters in pieces of that many: a code is read out whole.
fn that_fit(groups: Vec<String>, fits: usize) -> Vec<String> {
    let pieces = groups.iter().flat_map(|group| code_groups(group, fits.max(1)));
    pieces.collect()
}

/// A code as a screen reader is to say it: one character at a time.
fn spoken(value: &str) -> String {
    let characters = value.chars().filter(|character| !character.is_whitespace());
    characters.map(String::from).collect::<Vec<_>>().join(" ")
}

impl RenderOnce for CodeReadout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("code-readout.base.{state}.{piece}"));
        let role = if self.large {
            TextRole::StatisticHero
        } else {
            TextRole::Statistic
        };
        let words = div()
            .min_w_0()
            .map(|el| {
                if self.tile {
                    el.text_role(&t, TextRole::Label)
                } else {
                    el.text_role(&t, TextRole::Xs).paint(paint("rest", "label"))
                }
            })
            .child(self.label.clone());
        let expired = self.expired.then(|| {
            div()
                .flex_none()
                .text_role(&t, TextRole::Xs)
                .weight(&t, Weight::Medium)
                .paint(paint("rest", "expired"))
                .child(word(cx, "codeReadout.expired"))
        });
        let copy = (self.copy && !self.expired).then(|| {
            let copy = CopyButton::new((self.id.clone(), "copy"), self.value.clone());
            div().flex_none().my(px(-4.0)).child(copy)
        });
        let (room, ruler) = own_width((self.id.clone(), "code"), window, cx);
        let spaced = px(t.role(role).size * SPACED);
        let step = Lettering::code(role, &t).width(&"0".into(), window) + spaced;
        let mut groups = code_groups(&self.value, self.group);
        if let Some(room) = room {
            // no space follows the last character, and layout rounds
            let room = room + spaced + px(1.0);
            groups = that_fit(groups, (room / step).floor() as usize);
        }
        let said = spoken(&self.value);
        let code = row()
            .id("code")
            .role(Role::Label)
            .aria_label(said)
            .min_w_0()
            .flex_wrap()
            .gap_x(px(t.role(role).size * 0.5))
            .code_role(&t, role)
            .tabular()
            .paint(paint(if self.expired { "expired" } else { "rest" }, "code"))
            .when(self.tile, |el| el.mt(px(4.0)))
            .relative()
            .child(ruler)
            .children(groups.into_iter().map(|group| tracked(group, SPACED)));
        let note = self.note.map(|words| {
            let role = if self.tile { TextRole::Help } else { TextRole::Xs };
            div().text_role(&t, role).paint(paint("rest", "note")).child(words)
        });
        let named = self.label;
        col()
            .id(self.id)
            .role(Role::Group)
            .aria_label(named.clone())
            .relative()
            .min_w_0()
            .gap(px(4.0))
            .when(self.tile, |el| {
                el.p(px(16.0))
                    .border_1()
                    .rounded(t.radius("surface"))
                    .paint(paint("rest", "tile"))
            })
            .child(probe(named))
            .child(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap_x(px(8.0))
                            .child(words)
                            .children(expired),
                    )
                    .children(copy),
            )
            .child(code)
            .children(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_grouped_and_spelled() {
        assert_eq!(code_groups("482913", 3), ["482", "913"]);
        assert_eq!(code_groups("K7QF2", 2), ["K7", "QF", "2"]);
        assert_eq!(code_groups("K7QF2", 0), ["K7QF2"]);
        assert_eq!(that_fit(code_groups("K7QF2-99", 0), 5), ["K7QF2", "-99"]);
        assert_eq!(that_fit(code_groups("482913", 3), 5), ["482", "913"]);
        assert_eq!(spoken("K7 QF"), "K 7 Q F");
    }
}

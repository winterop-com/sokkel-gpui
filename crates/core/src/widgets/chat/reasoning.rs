//! Reasoning (sokkel-ui's part of the same name inside `AssistantReply` and `AnswerColumn`): the
//! model's thinking, folded behind one line that counts its words.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};

use super::MarkdownView;
use crate::parts::pressable;
use crate::{Icon, TextExt, TextRole, col, focus_outline, icons, phrase, ring, row, tokens, word};

/// How many words a text holds, its markdown marks left out.
fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

/// Words that breathe while what they say goes on.
pub(super) fn breathing(id: impl Into<ElementId>, words: SharedString) -> impl IntoElement {
    let breath = Animation::new(Duration::from_secs(2)).repeat();
    div()
        .min_w_0()
        .truncate()
        .child(words)
        .with_animation(id, breath, |words, at| words.opacity(0.75 + 0.25 * (at * TAU).cos()))
}

/// The line of something under way, with an icon before it where it has one.
pub(super) fn trace(icon: Option<Icon>, words: impl IntoElement) -> gpui::Div {
    row()
        .min_w_0()
        .gap(px(8.0))
        .children(icon.map(|icon| icon.size(px(16.0))))
        .child(words)
}

/// Open while it is written, folded once the answer begins, and a press opens it again.
#[derive(IntoElement)]
pub(super) struct Reasoning {
    text: SharedString,
    thinking: bool,
    /// The part whose messages say its words.
    part: &'static str,
}

impl Reasoning {
    pub fn new(text: SharedString, thinking: bool, part: &'static str) -> Self {
        Self { text, thinking, part }
    }
}

impl RenderOnce for Reasoning {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = window.use_keyed_state("reasoning", cx, |_, _| false);
        let thinking = self.thinking;
        let open = thinking || *own.read(cx);
        let said = if thinking {
            word(cx, &format!("{}.thinking", self.part))
        } else {
            let count = [("count", word_count(&self.text).into())];
            phrase(cx, &format!("{}.thoughtFor", self.part), &count)
        };
        let (face, focus) = pressable("thinking", said.clone(), window, cx);
        let words: AnyElement = if thinking {
            breathing("breath", said).into_any_element()
        } else {
            div().min_w_0().truncate().child(said).into_any_element()
        };
        let turn = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        let line = face
            .aria_expanded(open)
            .self_start()
            .max_w_full()
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(t.length("radius-md"))
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("muted-foreground"))
            .hover(|line| line.text_color(t.color("foreground")))
            .child(trace(Some(icons::BRAIN), words))
            .child(turn.size(px(16.0)))
            .when(focus.visible, |line| {
                line.child(ring(focus_outline(&t), t.length("radius-md"), px(0.0)))
            })
            .on_click(move |_, _, cx| {
                own.update(cx, |own, cx| {
                    *own = !open;
                    cx.notify();
                })
            });
        let text = open.then(|| {
            div()
                .mt(px(8.0))
                .mb(px(4.0))
                .ml(px(7.0))
                .min_w_0()
                .border_l_1()
                .border_color(t.color("border"))
                .pl(px(16.0))
                .pr(px(4.0))
                .child(
                    MarkdownView::new("thought", self.text)
                        .streaming(thinking, false)
                        .images(false)
                        .ink("muted-foreground"),
                )
        });
        col().w_full().min_w_0().child(line).children(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_counted_without_their_marks() {
        assert_eq!(word_count("The ask: **parse** it - then 12,50 .\n\n* \"why\""), 7);
        assert_eq!(word_count("  "), 0);
    }
}

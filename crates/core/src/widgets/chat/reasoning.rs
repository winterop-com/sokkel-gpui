//! Reasoning (sokkel-ui's part of the same name inside `AssistantReply` and `AnswerColumn`): the
//! model's thinking, folded behind one line that counts its words.

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};

use super::MarkdownView;
use super::trace::{Fold, breathing, trace};
use crate::{icons, phrase, word};

/// How many words a text holds, its markdown marks left out.
fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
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
        let own = window.use_keyed_state("reasoning", cx, |_, _| false);
        let thinking = self.thinking;
        let open = thinking || *own.read(cx);
        let said = if thinking {
            word(cx, &format!("{}.thinking", self.part))
        } else {
            let count = [("count", word_count(&self.text).into())];
            phrase(cx, &format!("{}.thoughtFor", self.part), &count)
        };
        let words: AnyElement = if thinking {
            breathing("breath", said.clone()).into_any_element()
        } else {
            div().min_w_0().truncate().child(said.clone()).into_any_element()
        };
        let text = open.then(|| {
            MarkdownView::new("thought", self.text)
                .streaming(thinking, false)
                .images(false)
                .ink("muted-foreground")
                .into_any_element()
        });
        let mark = icons::BRAIN.size(px(16.0)).into_any_element();
        Fold::new("thinking", said, trace(Some(mark), words), text).on_press(move |_, _, cx| {
            own.update(cx, |own, cx| {
                *own = !open;
                cx.notify();
            })
        })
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

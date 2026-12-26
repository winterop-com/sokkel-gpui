//! The words of a slide, cut into lines at the slide's own size and then drawn at the size of the
//! stage. Thus a line ends at the same word on a thumbnail and on a wall display.

use gpui::{App, Div, Hsla, IndentAdjustment, LineFragment, SharedString, TextAlign, div, font, prelude::*, px};
use sokkel_gpui::{TextExt, TextRole, TextSpec, Tokens, Weight, col, tracked};

/// How a run of a slide's words is set.
#[derive(Clone)]
pub(crate) struct Lines {
    spec: TextSpec,
    ink: Option<Hsla>,
    em: f32,
    tabular: bool,
    balance: bool,
    center: bool,
}

impl Lines {
    /// A step of the type scale at its own line height, in the surroundings' ink without one.
    pub fn new(t: &Tokens, role: TextRole, weight: Weight, ink: Option<Hsla>) -> Self {
        let weight = t.weight(weight);
        Self {
            spec: TextSpec { weight, ..t.role(role) },
            ink,
            em: 0.0,
            tabular: false,
            balance: false,
            center: false,
        }
    }

    /// A line in capitals with the eyebrow's tracking, cut where its room ends.
    pub fn capitals(mut self, t: &Tokens) -> Self {
        self.em = t.role(TextRole::Eyebrow).tracking;
        self
    }

    /// `times` its size, with lines `leading` times as tall as that.
    pub fn times(mut self, times: f32, leading: f32) -> Self {
        self.spec.size *= times;
        self.spec.line_height = self.spec.size * leading;
        self
    }

    pub fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    /// Its lines about as long as each other.
    pub fn balance(mut self) -> Self {
        self.balance = true;
        self
    }

    pub fn center(mut self) -> Self {
        self.center = true;
        self
    }

    pub fn spec(&self) -> TextSpec {
        self.spec
    }

    /// The words within `width` on the canvas, drawn at `scale`.
    pub fn draw(&self, words: &SharedString, width: f32, scale: f32, t: &Tokens, cx: &App) -> Div {
        let spec = TextSpec {
            size: self.spec.size * scale,
            line_height: self.spec.line_height * scale,
            ..self.spec
        };
        let set = col()
            .flex_none()
            .text_spec(t, spec)
            .when_some(self.ink, |el, ink| el.text_color(ink))
            .when(self.tabular, |el| el.tabular())
            .when(self.center, |el| el.items_center().text_align(TextAlign::Center));
        if self.em != 0.0 {
            return set
                .max_w(px(width * scale))
                .child(tracked(words.to_uppercase(), self.em));
        }
        let wrapper = cx
            .text_system()
            .line_wrapper(font(t.sans(self.spec.weight)), px(self.spec.size));
        let mut wrapper = wrapper;
        let lines = broken(words, width, self.balance, |line, width| {
            wrapper
                .wrap_line(&[LineFragment::text(line)], px(width), IndentAdjustment::NoIndent)
                .map(|end| end.ix)
                .collect()
        });
        set.children(lines.into_iter().map(|line| div().whitespace_nowrap().child(line)))
    }
}

/// `words` in lines of at most `width`, where `ends` says at which bytes a paragraph breaks; balanced,
/// within the least width that takes no more lines.
fn broken(words: &str, width: f32, balance: bool, mut ends: impl FnMut(&str, f32) -> Vec<usize>) -> Vec<SharedString> {
    let mut lines = Vec::new();
    for paragraph in words.split('\n') {
        let mut kept = ends(paragraph, width);
        if balance && !kept.is_empty() {
            let (mut low, mut high) = (width / (kept.len() + 1) as f32, width);
            for _ in 0..10 {
                let middle = (low + high) / 2.0;
                let tried = ends(paragraph, middle);
                if tried.len() <= kept.len() {
                    (high, kept) = (middle, tried);
                } else {
                    low = middle;
                }
            }
        }
        let mut start = 0;
        for end in kept.into_iter().chain([paragraph.len()]) {
            lines.push(paragraph[start..end].trim().to_owned().into());
            start = end;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter 1 wide, breaking after a space.
    fn ends(line: &str, width: f32) -> Vec<usize> {
        let (mut at, mut start, mut out) = (0, 0, Vec::new());
        for word in line.split_inclusive(' ') {
            if (at + word.trim_end().len() - start) as f32 > width && at > start {
                out.push(at);
                start = at;
            }
            at += word.len();
        }
        out
    }

    #[test]
    fn balanced_lines_are_as_many_and_as_even_as_can_be() {
        let words = "one cron line on one host ran it all";
        assert_eq!(
            broken(words, 30.0, false, ends),
            ["one cron line on one host ran", "it all"]
        );
        assert_eq!(
            broken(words, 30.0, true, ends),
            ["one cron line on", "one host ran it all"]
        );
        assert_eq!(broken("short", 30.0, true, ends), ["short"]);
        assert_eq!(broken("two\nlines", 30.0, true, ends), ["two", "lines"]);
    }
}
